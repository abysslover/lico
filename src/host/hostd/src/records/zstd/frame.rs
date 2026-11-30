//! A frame of zstd (RFC 8878, 3.1.1): its header, and the blocks one after the other onto the history that the matches of the later blocks reach back into. The decoder is given bytes and
//! gives bytes; reading the file is the work of the stream in `mod.rs`.

use super::block::{self, Entropy};
use super::xxh64::Xxh64;
use crate::records::Refusal;

/// The largest window of a frame that is decoded (Codex's level 3 gives 2 MiB at most; three files measured at 2 MiB, 65 KiB and 928 KiB); a frame that asks for more is a record that Lico does not decode.
pub(super) const MAX_WINDOW: u64 = 8 << 20;
/// The largest block of a frame (and the least of the window and this is the largest block of a frame with a smaller window).
const MAX_BLOCK: u64 = 128 << 10;
/// The bytes kept beyond the window before the history is cut back to it, so that the cutting is not done for every block.
const SLACK: usize = 1 << 20;

/// The magic number of a frame, and the first of the sixteen of a skippable frame.
pub(super) const MAGIC: u32 = 0xFD2F_B528;
pub(super) const SKIPPABLE: u32 = 0x184D_2A50;

pub(super) struct Header {
    window: u64,
    content: Option<u64>,
    checksum: bool,
}

/// How many bytes follow the first byte of the header of a frame.
pub(super) fn header_rest(descriptor: u8) -> usize {
    let single = descriptor & 0x20 != 0;
    let size = match descriptor >> 6 {
        0 => usize::from(single),
        1 => 2,
        2 => 4,
        _ => 8,
    };
    usize::from(!single) + [0, 1, 2, 4][usize::from(descriptor & 3)] + size
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |value, byte| (value << 8) | u64::from(*byte))
}

impl Header {
    /// The header whose first byte is `descriptor` and whose other bytes are `rest` (`header_rest` of them). A window over the bound and a dictionary are what Lico does not decode; a
    /// reserved bit set is a frame that is not one.
    pub(super) fn parse(descriptor: u8, rest: &[u8]) -> Result<Header, Refusal> {
        if descriptor & 0x08 != 0 || rest.len() != header_rest(descriptor) {
            return Err(Refusal::Unreadable);
        }
        let single = descriptor & 0x20 != 0;
        let (mut window, mut at) = (0u64, 0usize);
        if !single {
            let byte = u64::from(rest[0]);
            let base = 1u64 << (10 + (byte >> 3));
            window = base + base / 8 * (byte & 7);
            at = 1;
        }
        let dictionary = [0, 1, 2, 4][usize::from(descriptor & 3)];
        if number(&rest[at..at + dictionary]) != 0 {
            return Err(Refusal::Compressed);
        }
        at += dictionary;
        let content = match descriptor >> 6 {
            0 if !single => None,
            1 => Some(number(&rest[at..]) + 256),
            _ => Some(number(&rest[at..])),
        };
        if single {
            window = content.unwrap_or(0);
        }
        if window > MAX_WINDOW {
            return Err(Refusal::Compressed);
        }
        Ok(Header { window, content, checksum: descriptor & 4 != 0 })
    }

    pub(super) fn checksum(&self) -> bool {
        self.checksum
    }
}

/// The three kinds of block that a frame holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Raw,
    Run,
    Compressed,
}

/// The header of a block: whether it is the last of the frame, its kind, and its size (for a run, the size it decodes to; its body is one byte).
pub(super) fn block_header(bytes: [u8; 3]) -> Result<(bool, Kind, usize), Refusal> {
    let value = u32::from(bytes[0]) | (u32::from(bytes[1]) << 8) | (u32::from(bytes[2]) << 16);
    let kind = match (value >> 1) & 3 {
        0 => Kind::Raw,
        1 => Kind::Run,
        2 => Kind::Compressed,
        _ => return Err(Refusal::Unreadable),
    };
    Ok((value & 1 != 0, kind, (value >> 3) as usize))
}

/// The state of one frame while it is decoded.
pub(super) struct Decoder {
    window: u64,
    history: Vec<u8>,
    read: usize,
    produced: u64,
    content: Option<u64>,
    sum: Option<Xxh64>,
    last: bool,
    entropy: Entropy,
    literals: Vec<u8>,
}

impl Decoder {
    pub(super) fn new() -> Self {
        Decoder { window: 0, history: Vec::new(), read: 0, produced: 0, content: None, sum: None, last: false, entropy: Entropy::new(), literals: Vec::new() }
    }

    pub(super) fn begin(&mut self, header: &Header) {
        self.window = header.window;
        self.history.clear();
        self.read = 0;
        self.produced = 0;
        self.content = header.content;
        self.sum = header.checksum.then(Xxh64::new);
        self.last = false;
        self.entropy = Entropy::new();
    }

    #[cfg(test)]
    pub(super) fn held(&self) -> usize {
        self.history.capacity() + self.literals.capacity()
    }

    /// The most a block of this frame may hold.
    pub(super) fn block_limit(&self) -> usize {
        self.window.min(MAX_BLOCK) as usize
    }

    /// The decoded bytes that were not taken yet.
    pub(super) fn pending(&self) -> &[u8] {
        &self.history[self.read..]
    }

    pub(super) fn take(&mut self, n: usize) {
        self.read += n;
    }

    /// Whether the last block was decoded.
    pub(super) fn last_done(&self) -> bool {
        self.last
    }

    /// The block of `kind` that `body` holds, decoded onto the history; `size` is what its header says. `Unreadable` for a block that does not add up.
    pub(super) fn block(&mut self, last: bool, kind: Kind, size: usize, body: &[u8]) -> Result<(), Refusal> {
        if self.read == self.history.len() && self.history.len() > self.window as usize + SLACK {
            self.history.drain(..self.history.len() - self.window as usize);
            self.read = self.history.len();
        }
        let start = self.history.len();
        let limit = self.block_limit();
        let done = match kind {
            Kind::Raw => (size <= limit && body.len() == size).then(|| self.history.extend_from_slice(body)),
            Kind::Run => (size <= limit && body.len() == 1).then(|| self.history.resize(start + size, body[0])),
            Kind::Compressed => block::decode(&mut self.entropy, &mut self.literals, body, &mut self.history, self.window, limit),
        };
        if done.is_none() {
            return Err(Refusal::Unreadable);
        }
        let made = &self.history[start..];
        self.produced += made.len() as u64;
        if let Some(sum) = &mut self.sum {
            sum.update(made);
        }
        if self.content.is_some_and(|content| self.produced > content) {
            return Err(Refusal::Unreadable);
        }
        self.last = last;
        Ok(())
    }

    /// At the end of the frame: the size it said it has, and the checksum it ends with when it has one (the low 32 bits of the XXH64 of everything, as the four bytes `written` say).
    pub(super) fn finish(&self, written: Option<[u8; 4]>) -> Result<(), Refusal> {
        let size_wrong = self.content.is_some_and(|content| self.produced != content);
        let sum_wrong = match (&self.sum, written) {
            (Some(sum), Some(bytes)) => sum.digest() as u32 != u32::from_le_bytes(bytes),
            (None, None) => false,
            _ => true,
        };
        if size_wrong || sum_wrong {
            Err(Refusal::Unreadable)
        } else {
            Ok(())
        }
    }
}

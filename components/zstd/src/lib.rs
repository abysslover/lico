//! The reader of the compressed records of Codex (`.jsonl.zst`, `M25-P20`; the owner's answer to the dashboard card `OD-177` is a decoder of our own, with no new dependency): a stream of
//! what the zstd frames of the file hold, in a bounded memory, ahead of the parser that reads a plain record. Codex writes one frame for a record when it compresses it (level 3, no
//! dictionary) and writes a plain file again when the conversation goes on; a reader that is compatible still reads **every** frame to the end of the file and skips a skippable one,
//! because stopping at the first would silently lose history.
//!
//! The format is RFC 8878; `frame.rs` holds the frames and the history, `block.rs` the compressed blocks, `fse.rs` and `huffman.rs` the two codes, `bits.rs` the two bit readers and
//! `xxh64.rs` the checksum. What it holds to, and refuses by name when it cannot:
//! - the window of a frame is at most `MAX_WINDOW` (8 MiB; the largest measured is 2 MiB), and a frame that needs a dictionary or a larger window is `Unsupported` (a record that Lico does not decode);
//! - what a frame declares as its size and its checksum is checked, and a frame that is cut off, a file that is not zstd, bytes after the last frame that are not a frame and a block that does
//!   not add up are `Unreadable`;
//! - the **decoded** bytes are counted as they come, and the byte after the `limit` is `TooLarge`: a plain `take(limit)` would turn a record that is too long into a record that ended, quietly.
//!
//! Nothing is decoded into a file: the memory is the window (and a megabyte beyond it), the tables of a block and the buffers of the parser.

mod bits;
mod block;
mod codes;
mod frame;
mod fse;
mod huffman;
mod xxh64;

#[cfg(feature = "testing")]
pub mod testing;

#[cfg(test)]
#[path = "../../../tests/components/zstd/unit/hand_tests.rs"]
mod hand_tests;
#[cfg(test)]
#[path = "../../../tests/components/zstd/unit/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../../../tests/components/zstd/unit/parts_tests.rs"]
mod parts_tests;

use std::io::{self, BufRead, BufReader, Read};

use frame::{block_header, header_rest, Decoder, Header, Kind, MAGIC, SKIPPABLE};


/// Why a stream of frames is not decoded to its end, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A file that is no zstd, a frame cut off, a size or a checksum that is not right, a block that does not add up, bytes after the last frame that are no frame.
    Unreadable,
    /// A frame that needs a dictionary or a window over the bound: a stream that this decoder does not decode.
    Unsupported,
    /// The decoded bytes are over the limit that was given.
    TooLarge,
}

impl Fault {
    /// The fault in words (the text of the `io::Error` that the stream ends with).
    pub fn words(&self) -> &'static str {
        match self {
            Fault::Unreadable => "the record cannot be read",
            Fault::Unsupported => "a compressed record that Lico does not decode",
            Fault::TooLarge => "the record is too large",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Before a frame: the next bytes are a frame, a skippable frame or the end of the file.
    Between,
    /// Inside a frame.
    Inside,
    /// The end, or a failure.
    Done,
}

/// The decoded bytes of every frame of `source`, one after the other.
pub struct Frames<R: Read> {
    source: BufReader<R>,
    decoder: Decoder,
    body: Vec<u8>,
    stage: Stage,
    frames: u64,
    emitted: u64,
    limit: u64,
    checksum: bool,
    why: Option<Fault>,
}

impl<R: Read> Frames<R> {
    /// A stream of the frames of `source` that stops, by name, at the first byte over `limit` decoded bytes.
    pub fn new(source: R, limit: u64) -> Self {
        Frames {
            source: BufReader::with_capacity(64 << 10, source),
            decoder: Decoder::new(),
            body: Vec::new(),
            stage: Stage::Between,
            frames: 0,
            emitted: 0,
            limit,
            checksum: false,
            why: None,
        }
    }

    /// The bytes held for the window, the blocks and the literals (what the memory of a record that is decoded depends on).
    #[cfg(test)]
    pub(crate) fn held(&self) -> usize {
        self.decoder.held() + self.body.capacity()
    }

    /// Why the stream failed, when the reason is a fault by name (the reader's error is only "invalid data").
    pub fn fault(&self) -> Option<Fault> {
        self.why.clone()
    }

    fn fail(&mut self, fault: Fault) -> io::Error {
        self.stage = Stage::Done;
        let error = io::Error::new(io::ErrorKind::InvalidData, fault.words());
        self.why = Some(fault);
        error
    }

    /// An error of the source: a file that ends where it should not is a record that is cut off; any other is kept as it is, and the stream stays failed.
    fn lost(&mut self, error: io::Error) -> io::Error {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            return self.fail(Fault::Unreadable);
        }
        self.stage = Stage::Done;
        self.why = Some(Fault::Unreadable);
        error
    }

    fn exactly(&mut self, buf: &mut [u8]) -> io::Result<()> {
        match self.source.read_exact(buf) {
            Ok(()) => Ok(()),
            Err(error) => Err(self.lost(error)),
        }
    }

    /// Past the `length` bytes of a skippable frame, which hold nothing of the record.
    fn skip(&mut self, length: u64) -> io::Result<()> {
        match io::copy(&mut self.source.by_ref().take(length), &mut io::sink()) {
            Ok(skipped) if skipped == length => Ok(()),
            Ok(_) => Err(self.fail(Fault::Unreadable)),
            Err(error) => Err(self.lost(error)),
        }
    }

    /// The next frame: its header is read and the decoder begun, a skippable frame is passed, and the end of the file ends the stream.
    fn begin(&mut self) -> io::Result<()> {
        let empty = match self.source.fill_buf() {
            Ok(bytes) => bytes.is_empty(),
            Err(error) => return Err(self.lost(error)),
        };
        if empty {
            if self.frames == 0 {
                return Err(self.fail(Fault::Unreadable)); // a file with no frame at all is not a compressed record
            }
            self.stage = Stage::Done;
            return Ok(());
        }
        let mut magic = [0u8; 4];
        self.exactly(&mut magic)?;
        let magic = u32::from_le_bytes(magic);
        if magic & 0xFFFF_FFF0 == SKIPPABLE {
            let mut length = [0u8; 4];
            self.exactly(&mut length)?;
            return self.skip(u64::from(u32::from_le_bytes(length)));
        }
        if magic != MAGIC {
            return Err(self.fail(Fault::Unreadable));
        }
        let mut descriptor = [0u8; 1];
        self.exactly(&mut descriptor)?;
        let mut rest = vec![0u8; header_rest(descriptor[0])];
        self.exactly(&mut rest)?;
        let header = match Header::parse(descriptor[0], &rest) {
            Ok(header) => header,
            Err(fault) => return Err(self.fail(fault)),
        };
        self.checksum = header.checksum();
        self.decoder.begin(&header);
        self.frames += 1;
        self.stage = Stage::Inside;
        Ok(())
    }

    /// One more block of the frame.
    fn more(&mut self) -> io::Result<()> {
        let mut head = [0u8; 3];
        self.exactly(&mut head)?;
        let (last, kind, size) = match block_header(head) {
            Ok(found) => found,
            Err(fault) => return Err(self.fail(fault)),
        };
        let length = if kind == Kind::Run { 1 } else { size };
        if size > self.decoder.block_limit() {
            return Err(self.fail(Fault::Unreadable));
        }
        let mut body = std::mem::take(&mut self.body);
        body.resize(length, 0);
        let outcome = self.exactly(&mut body);
        let outcome = outcome.and_then(|()| self.decoder.block(last, kind, size, &body).map_err(|fault| self.fail(fault)));
        self.body = body;
        outcome
    }

    /// The end of a frame: the checksum it ends with, when it has one, and what it said of its size.
    fn end(&mut self) -> io::Result<()> {
        let written = if self.checksum {
            let mut bytes = [0u8; 4];
            self.exactly(&mut bytes)?;
            Some(bytes)
        } else {
            None
        };
        match self.decoder.finish(written) {
            Ok(()) => {
                self.stage = Stage::Between;
                Ok(())
            }
            Err(fault) => Err(self.fail(fault)),
        }
    }
}

impl<R: Read> Read for Frames<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            match self.stage {
                Stage::Done if self.why.is_some() => return Err(io::Error::new(io::ErrorKind::InvalidData, "the compressed record failed before")), // never an end that is not one
                Stage::Done => return Ok(0),
                Stage::Between => self.begin()?,
                Stage::Inside => {
                    let pending = self.decoder.pending().len();
                    if pending > 0 {
                        let room = self.limit - self.emitted;
                        let n = pending.min(buf.len()).min(usize::try_from(room.saturating_add(1)).unwrap_or(usize::MAX));
                        if n as u64 > room {
                            return Err(self.fail(Fault::TooLarge));
                        }
                        buf[..n].copy_from_slice(&self.decoder.pending()[..n]);
                        self.decoder.take(n);
                        self.emitted += n as u64;
                        return Ok(n);
                    }
                    if self.decoder.last_done() {
                        self.end()?;
                    } else {
                        self.more()?;
                    }
                }
            }
        }
    }
}

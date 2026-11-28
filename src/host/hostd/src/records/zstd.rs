//! The reader of the compressed records of Codex (`.jsonl.zst`, `M25-P20`, the way the assistant of the project recommended for the dashboard card `OD-177`): a stream of what the zstd
//! frames of the file hold, in a bounded memory, ahead of the parser that reads a plain record. Codex writes one frame for a record when it compresses it (level 3, no dictionary) and
//! writes a plain file again when the conversation goes on; a reader that is compatible still reads **every** frame to the end of the file and skips a skippable one, because stopping
//! at the first would silently lose history.
//!
//! What it holds to, and refuses by name when it cannot:
//! - the window of a frame is at most [`MAX_WINDOW`] (8 MiB; the largest measured is 2 MiB), and a frame that needs a dictionary or a larger window is `Compressed` (a record that Lico does not decode);
//! - what a frame declares as its checksum is checked when it has one, and a frame that is cut off, a file that is not zstd, bytes after the last frame that are not a frame and a damaged block are `Unreadable`;
//! - the **decoded** bytes are counted as they come, and the byte after the `limit` is `TooLarge`: a plain `take(limit)` would turn a record that is too long into a record that ended, quietly.
//!
//! Nothing is decoded into a vector or a file: the memory is the window, the tables of a frame and the buffers of the parser.

use std::io::{self, BufRead, BufReader, Read};

use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};

use super::Refusal;

/// The largest window of a frame that is decoded (Codex's level 3 gives 2 MiB at most; three files measured at 2 MiB, 65 KiB and 928 KiB).
pub(super) const MAX_WINDOW: u64 = 8 << 20;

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
pub(super) struct Frames<R: Read> {
    source: BufReader<R>,
    decoder: FrameDecoder,
    stage: Stage,
    frames: u64,
    emitted: u64,
    limit: u64,
    why: Option<Refusal>,
}

fn refusal_of(error: &FrameDecoderError) -> Refusal {
    match error {
        FrameDecoderError::WindowSizeTooBig { .. } | FrameDecoderError::DictNotProvided { .. } | FrameDecoderError::DictionaryDecodeError(_) => Refusal::Compressed,
        _ => Refusal::Unreadable,
    }
}

impl<R: Read> Frames<R> {
    /// A stream of the frames of `source` that stops, by name, at the first byte over `limit` decoded bytes.
    pub(super) fn new(source: R, limit: u64) -> Self {
        let mut decoder = FrameDecoder::new();
        decoder.set_max_window_size(MAX_WINDOW);
        Frames { source: BufReader::with_capacity(64 << 10, source), decoder, stage: Stage::Between, frames: 0, emitted: 0, limit, why: None }
    }

    /// Why the stream failed, when the reason is a refusal by name (the reader's error is only "invalid data").
    pub(super) fn refusal(&self) -> Option<Refusal> {
        self.why.clone()
    }

    fn fail(&mut self, refusal: Refusal) -> io::Error {
        self.stage = Stage::Done;
        let error = io::Error::new(io::ErrorKind::InvalidData, refusal.words());
        self.why = Some(refusal);
        error
    }

    /// Past the `length` bytes of a skippable frame, which hold nothing of the record.
    fn skip(&mut self, length: u64) -> io::Result<()> {
        let skipped = io::copy(&mut self.source.by_ref().take(length), &mut io::sink())?;
        if skipped == length {
            Ok(())
        } else {
            Err(self.fail(Refusal::Unreadable))
        }
    }

    /// One more block of the frame, or the end of it.
    fn more(&mut self) -> io::Result<()> {
        match self.decoder.decode_blocks(&mut self.source, BlockDecodingStrategy::UptoBlocks(1)) {
            Ok(_) => Ok(()),
            Err(error) => Err(self.fail(refusal_of(&error))),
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
                Stage::Between => {
                    if self.source.fill_buf()?.is_empty() {
                        if self.frames == 0 {
                            return Err(self.fail(Refusal::Unreadable)); // a file with no frame at all is not a compressed record
                        }
                        self.stage = Stage::Done;
                        return Ok(0);
                    }
                    match self.decoder.reset(&mut self.source) {
                        Ok(()) => {
                            self.frames += 1;
                            self.stage = Stage::Inside;
                        }
                        Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame { length, .. })) => self.skip(u64::from(length))?,
                        Err(error) => return Err(self.fail(refusal_of(&error))),
                    }
                }
                Stage::Inside => {
                    if self.decoder.can_collect() == 0 && !self.decoder.is_finished() {
                        self.more()?;
                        continue;
                    }
                    let room = self.limit - self.emitted;
                    let take = usize::try_from(room.saturating_add(1)).unwrap_or(usize::MAX).min(buf.len());
                    let n = match self.decoder.read(&mut buf[..take]) {
                        Ok(n) => n,
                        Err(_) => return Err(self.fail(Refusal::Unreadable)),
                    };
                    if n > 0 {
                        if n as u64 > room {
                            return Err(self.fail(Refusal::TooLarge));
                        }
                        self.emitted += n as u64;
                        return Ok(n);
                    }
                    if !self.decoder.is_finished() {
                        self.more()?;
                        continue;
                    }
                    if let Some(written) = self.decoder.get_checksum_from_data() {
                        if self.decoder.get_calculated_checksum() != Some(written) {
                            return Err(self.fail(Refusal::Unreadable));
                        }
                    }
                    self.stage = Stage::Between;
                }
            }
        }
    }
}

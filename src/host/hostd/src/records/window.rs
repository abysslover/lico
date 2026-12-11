//! A record read in pieces of 32 MiB (`M25-P28e`): the conversations whose record is longer than a search opens are cut by their own bytes, so that every saying of them can be found and a search reads
//! only the piece the index names.
//!
//! Piece `k` of a record is the lines that START in `[k * PIECE_BYTES, (k + 1) * PIECE_BYTES)` of the record (decoded, for a compressed Codex one): a line belongs whole to the piece it starts in, so
//! no saying is cut. The build reads the whole record once as a stream and cuts it (`pieces`); a search reads one piece (`piece`: a seek to the byte before the piece, the line that crosses it is
//! passed over, for a compressed record a decode of the bytes before it), and both go through the same reader of lines, so the sayings of a piece are the same in both. A piece is judged on its own:
//! the version of the program is asked of the first piece of a Codex record (that is where the record names it) and of every message of a Claude one.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Take};

use super::until::Late;
use lico_zstd::Frames;
use super::{claude, codex, Found, Refusal, MAX_RECORD};
use crate::provider_record::next_line_at;
use lico_util::shape::valid_provider_session;

/// The bytes of a piece of a record; a record has at most `MAX_RECORD / PIECE_BYTES` (64) of them.
pub(crate) const PIECE_BYTES: u64 = 32 << 20;

/// Whether a record has no piece number `k` of `size` bytes: a record is at most `MAX_RECORD` long, so it has at most `MAX_RECORD / size` pieces, numbered from 0.
pub(super) fn beyond(k: u64, size: u64) -> bool {
    k >= MAX_RECORD / size
}

/// The stream of a record (the decoded bytes of a compressed one): a file, or the frames of a compressed file.
pub(super) enum Stream {
    File(Take<File>),
    Frames(Frames<Take<File>>),
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::File(file) => file.read(buf),
            Stream::Frames(frames) => frames.read(buf),
        }
    }
}

impl Stream {
    /// Why a compressed record stopped decoding, when it did (a window or a dictionary Lico does not decode, a record that decoded too long).
    fn refusal(&self) -> Option<Refusal> {
        match self {
            Stream::File(_) => None,
            Stream::Frames(frames) => frames.fault().map(Refusal::from),
        }
    }
}

/// The stream of the record of conversation `id`, as far on as the program's reader can bring it without reading (`start` bytes in for a file, none for a compressed record), and how far on that is.
fn open_at(program: &str, home: &std::path::Path, id: &str, start: u64, limit: u64) -> Result<(Stream, u64), Refusal> {
    match program {
        "claude" => claude::open_at(home, id, start),
        "codex" => codex::open_at(home, id, start, limit),
        _ => Err(Refusal::NotFound), // agy keeps its conversation in a store, not in a record that is cut
    }
}

/// The lines of the record that start before `to`, read from a reader that stands at the start of a line at offset `at`.
fn parse_piece(program: &str, reader: &mut impl BufRead, id: &str, cap: usize, at: &mut u64, to: u64, first: bool) -> Result<Found, Refusal> {
    match program {
        "claude" => claude::parse_window(reader, id, cap, at, to),
        _ => codex::parse_window(reader, id, cap, at, to, first),
    }
}

/// A refusal as a stream that stopped says it (the reader of lines only knows that the record could not be read).
fn explained(reader: &BufReader<Late<Stream>>, refusal: Refusal) -> Refusal {
    match (refusal, reader.get_ref().0.refusal()) {
        (Refusal::Unreadable, Some(why)) => why,
        (other, _) => other,
    }
}

/// Piece `k` of `size` bytes of the record of conversation `id` (`PIECE_BYTES` in the host; the tests cut small records into small pieces): the sayings of its lines, the newest `cap` bytes of them (the
/// ones before are counted in `left_out`). `Empty` when the piece holds nothing said (or the record has no such piece). A file is sought to the byte before the piece; a compressed record is decoded up to
/// it and what is decoded is thrown away.
pub(crate) fn piece(program: &str, home: &std::path::Path, id: &str, k: u64, cap: usize, limit: u64, size: u64) -> Result<Found, Refusal> {
    if !valid_provider_session(id) || beyond(k, size) {
        return Err(Refusal::NotFound);
    }
    let (from, to) = (k * size, (k + 1) * size);
    let start = from.saturating_sub(1);
    let (stream, mut at) = open_at(program, home, id, start, limit)?;
    let mut reader = BufReader::with_capacity(64 << 10, Late(stream));
    if at < start {
        match io::copy(&mut reader.by_ref().take(start - at), &mut io::sink()) {
            Ok(n) if n == start - at => at = start,
            Ok(_) => return Err(Refusal::Empty), // the record ends before this piece: it has none
            Err(_) => return Err(explained(&reader, Refusal::Unreadable)),
        }
    }
    if from > 0 {
        next_line_at(&mut reader, &mut Vec::new(), &mut at).map_err(|_| explained(&reader, Refusal::Unreadable))?; // the line that holds the byte before the piece is the piece before's
    }
    let found = parse_piece(program, &mut reader, id, cap, &mut at, to, k == 0).map_err(|e| explained(&reader, e))?;
    if found.said.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(found)
}

/// Every piece of `size` bytes of the record in one pass, given to `each` as it is read (`Empty` for one that holds nothing said). The number of pieces, or the refusal that ended the pass: a record that cannot be read,
/// or one that names a version of its program that was not measured, is refused whole, as a read of it whole is.
pub(crate) fn pieces(program: &str, home: &std::path::Path, id: &str, cap: usize, limit: u64, size: u64, each: &mut dyn FnMut(u64, Result<Found, Refusal>)) -> Result<u64, Refusal> {
    if !valid_provider_session(id) {
        return Err(Refusal::NotFound);
    }
    let (stream, mut at) = open_at(program, home, id, 0, limit)?;
    let mut reader = BufReader::with_capacity(64 << 10, Late(stream));
    let mut k = 0u64;
    loop {
        let found = parse_piece(program, &mut reader, id, cap, &mut at, (k + 1) * size, k == 0).map_err(|e| explained(&reader, e)).and_then(|f| if f.said.is_empty() { Err(Refusal::Empty) } else { Ok(f) });
        match found {
            Err(Refusal::Empty) => each(k, Err(Refusal::Empty)),
            Err(refusal) => return Err(refusal),
            Ok(found) => each(k, Ok(found)),
        }
        k += 1;
        if reader.fill_buf().map_or(true, <[u8]>::is_empty) {
            return Ok(k);
        }
        if beyond(k, size) {
            return Err(Refusal::TooLarge);
        }
    }
}

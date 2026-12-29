//! A record read on from where the last reading of it ended (M33-P52): what the store of what was said is filled from, and kept up to date with while the program writes.
//!
//! The place in a record is a number that only grows: the offset of the next line of a Claude or a Codex record (counted decoded, for a compressed one), the number of the next step of an agy store. A line that
//! its program has not ended yet is not taken, and neither is a saying of agy that is still being written; both are read whole at a later time, or taken as they are when the caller has waited long enough
//! (`page`). A saying is what the Chats list and the opening of a tab take for one (`lico_sayings::Sayings`), and like them this reader asks for no measured version of the program: it finds words, it does
//! not go on with the conversation. The record of a sub-agent of Claude, which those two do not open, is read whole (`turns_of`).
//!
//! A place alone does not say that the record is still the same one: another may have grown past it. So a page also gives a mark, made of what stands just before its end, and whoever goes on from that place
//! brings it along (`After::open`).

use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;

use super::every::is_agent;
use super::until::Late;
use super::window::Stream;
use super::{open_regular, Refusal, Said};
use lico_agy_store::{Limits, Reader};
use lico_claude_record::{next_line_at, Line};
use lico_sayings::{Sayings, Turn};
use lico_text::lines::cut_info;
use lico_text::lines::CUT;
use lico_util::sha256::hex_of;
use lico_zstd::Frames;

/// The steps of an agy store that one page looks at: half of the pages of the file that its reader touches at the most, for a long step has a page of its own.
const STEPS: usize = 10_000;
/// How much of a record of lines before a place its mark is made of, in bytes.
const BEFORE: usize = 256;
/// The longest a compressed record may be, as a file and decoded: 64 GiB. It is not `MAX_RECORD`, for a real conversation is longer than that, and it is decoded as a stream into the memory of a window, so the
/// length costs time only. A small file that decodes to very much ends here, by name. Until then it can be left at any page, for a page reads about as much as was asked for (one line more at the most), and a
/// caller with a deadline (`until`) has it asked at each 64 KiB.
const MAX_DECODED: u64 = 64 << 30;

/// What one page of a record holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    /// Each saying with its place in the record, oldest first.
    pub said: Vec<(u64, Said)>,
    /// What Codex told of the same sayings as events: a record that has no message of its own says them only here.
    pub told: Vec<(u64, Said)>,
    /// Where the next page starts.
    pub next: u64,
    /// Whether there may be more to read now.
    pub more: bool,
    /// Whether the last saying is still being written: it is not on the page, and neither is what an agy store has after it.
    pub unfinished: bool,
    /// Whether the last saying of an agy store was taken as it is though it is not finished.
    pub running: bool,
    /// What `After::open` knows the record by when it is read on from `next`: made of what stands just before that place. 0: there is nothing before it, or the last saying was taken unfinished.
    pub mark: u64,
    /// Whether something on the page is not whole, or is left out, because it is longer than what is read of one line or of one step.
    pub cut: bool,
}

enum Kind {
    Lines { reader: Behind<Late<Stream>>, program: &'static str, agent: bool },
    Steps(Reader),
}

/// The last bytes that were read of a stream, at most `BEFORE` of them.
#[derive(Clone, Copy)]
struct Tail {
    bytes: [u8; BEFORE],
    len: usize,
}

impl Tail {
    fn push(&mut self, read: &[u8]) {
        let read = &read[read.len().saturating_sub(BEFORE)..];
        let kept = self.len.min(BEFORE - read.len());
        self.bytes.copy_within(self.len - kept..self.len, 0);
        self.bytes[kept..kept + read.len()].copy_from_slice(read);
        self.len = kept + read.len();
    }

    fn mark(&self) -> u64 {
        let bytes = &self.bytes[..self.len];
        if bytes.is_empty() { 0 } else { u64::from_str_radix(&hex_of(bytes)[..16], 16).unwrap_or(0).max(1) }
    }
}

/// A buffered stream that remembers the last bytes that were read of it: the reader of lines gives a line without its end, and a very long one cut.
struct Behind<R> {
    inner: BufReader<R>,
    tail: Tail,
}

impl<R: Read> Read for Behind<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut held = self.fill_buf()?;
        let read = held.read(buf)?;
        self.consume(read);
        Ok(read)
    }
}

impl<R: Read> BufRead for Behind<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, read: usize) {
        self.tail.push(&self.inner.buffer()[..read]);
        self.inner.consume(read);
    }
}

impl Behind<Late<Stream>> {
    fn refusal(&self) -> Refusal {
        self.inner.get_ref().0.refusal().unwrap_or(Refusal::Unreadable)
    }
}

/// A record that is open at a place.
pub struct After {
    kind: Kind,
    next: u64,
    mark: u64,
}

impl After {
    /// Opens the record at `path` of `program` at the place `next` (0: its start), where a page with the mark `mark` ended (0: it is not known, and only the place is asked). None: the record has no such place, or
    /// has something else before it, so it is not the one that was read before, and is to be read from its start.
    pub fn open(program: &str, path: &Path, next: u64, mark: u64) -> Result<Option<After>, Refusal> {
        let program = match program {
            "agy" => {
                let mut reader = Reader::whole(path.to_path_buf());
                let there = reader.is_at(step_before(next), mark).map_err(super::agy::refusal)?;
                return Ok(there.then_some(After { kind: Kind::Steps(reader), next, mark }));
            }
            "claude" => "claude",
            "codex" => "codex",
            _ => return Err(Refusal::NotFound),
        };
        let mut file = open_regular(path)?;
        let len = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
        // what stands before the place is read again; a compressed record can only be read from its start, which has a bound of its own (a plain one has none: the new end of a long record is as short as any)
        let packed = path.extension().is_some_and(|e| e == "zst");
        let (stream, before) = if packed {
            if len > MAX_DECODED {
                return Err(Refusal::TooLarge);
            }
            (Stream::Frames(Frames::new(file.take(len), MAX_DECODED)), next)
        } else if next > len {
            return Ok(None);
        } else {
            let before = next.min(BEFORE as u64);
            file.seek(SeekFrom::Start(next - before)).map_err(|_| Refusal::Unreadable)?;
            (Stream::File(file.take(len - (next - before))), before)
        };
        let mut reader = Behind { inner: BufReader::with_capacity(64 << 10, Late(stream)), tail: Tail { bytes: [0; BEFORE], len: 0 } };
        if io::copy(&mut reader.by_ref().take(before), &mut io::sink()).map_err(|_| reader.refusal())? < before {
            return Ok(None);
        }
        let tail = &reader.tail;
        if next > 0 && (tail.bytes[..tail.len].last() != Some(&b'\n') || (mark != 0 && mark != tail.mark())) {
            return Ok(None); // the byte before the place has to be the end of a line
        }
        Ok(Some(After { kind: Kind::Lines { reader, program, agent: program == "claude" && is_agent(path) }, next, mark }))
    }

    /// Whether a store of agy that is kept open while its program writes still has the place where the last page ended, with the same before it. A record of lines is opened anew for that: false.
    pub fn holds(&mut self) -> bool {
        match &mut self.kind {
            Kind::Lines { .. } => false,
            Kind::Steps(reader) => reader.is_at(step_before(self.next), self.mark).unwrap_or(false),
        }
    }

    /// The next page: whole lines until about `bytes` of the record are read, or steps until about as much was said. With `hold` a page ends before a last line without its end, and before the last saying when
    /// agy is still writing it. Without it both are taken as they are, for a program that ended in the middle of one leaves it so for ever; when the record goes on later, the place after such a line is none (`open`), and
    /// `running` says that such a saying is on the page: the record is to be read from its start then. A record of lines is opened anew to ask again for a last line that was held.
    pub fn page(&mut self, bytes: usize, hold: bool) -> Result<Page, Refusal> {
        match &mut self.kind {
            Kind::Lines { reader, program, agent } => {
                let page = lines(reader, program, *agent, self.next, bytes as u64, hold).map_err(|_| reader.refusal())?;
                (self.next, self.mark) = (page.next, page.mark);
                Ok(page)
            }
            Kind::Steps(reader) => {
                let (found, mark) = reader.read_on(step_before(self.next), self.mark, Limits { said: usize::MAX, bytes, rows: STEPS }, hold).map_err(super::agy::refusal)?;
                (self.next, self.mark) = (found.reached.saturating_add(1).max(0) as u64, mark);
                let said = found.said.into_iter().map(|s| (s.idx.max(0) as u64, Said { user: s.user, text: s.text, at: u64::try_from(s.at).ok().filter(|at| *at > 0) })).collect();
                Ok(Page { said, told: Vec::new(), next: self.next, more: found.more, unfinished: found.unfinished, running: found.running, mark, cut: found.cut })
            }
        }
    }
}

/// The last step before a place of an agy store (-1: it is the start).
fn step_before(next: u64) -> i64 {
    i64::try_from(next).unwrap_or(i64::MAX) - 1
}

/// Whether a text has a part that the reader of lines cut, which leaves a mark in its place.
fn has_cut(text: &str) -> bool {
    text.split_inclusive('\n').any(|line| line.contains(CUT) && cut_info(line.trim_end()).is_some())
}

/// What one line of a record says. Claude marks every line of a sub-agent as one beside the conversation (`isSidechain`), which in the record of the conversation is not said in it; in the record of the sub-agent
/// (`agent`) it is all there is.
pub(super) fn turns_of(program: &str, value: &mut Value, agent: bool) -> Vec<Turn> {
    if let Some(line) = value.as_object_mut().filter(|_| agent) {
        line.remove("isSidechain");
    }
    let mut said = Sayings::new(program, usize::MAX);
    said.feed(value);
    said.finish(true)
}

fn lines(reader: &mut Behind<impl Read>, program: &str, agent: bool, from: u64, bytes: u64, hold: bool) -> io::Result<Page> {
    let (mut page, mut line, mut at, mut inside) = (Page { next: from, ..Page::default() }, Vec::new(), from, false);
    let mut before;
    loop {
        before = reader.tail; // (the mark is made of it once, at the end: it costs more than a short line does)
        if at - from >= bytes {
            page.more = true;
            break;
        }
        let start = at;
        match next_line_at(reader, &mut line, &mut at)? {
            Line::End => break,
            Line::Unended if hold => {
                page.unfinished = true;
                break;
            }
            // too long to be kept, and not ended yet: the place stays at its start, where it is asked for again
            Line::Long if reader.tail.bytes[..reader.tail.len].last() != Some(&b'\n') => {
                (at, page.unfinished, page.cut) = (start, hold, page.cut || !hold);
                break;
            }
            Line::Long => {
                page.cut = true;
                continue;
            }
            // the last one, taken as it is: the place is inside it unless it says nothing
            Line::Unended if serde_json::from_slice::<Value>(&line).is_err() => break,
            Line::Unended => (at, inside) = (at + line.len() as u64, true),
            Line::Whole => {}
        }
        let whole = at - start == line.len() as u64 + 1;
        let Ok(mut value) = serde_json::from_slice::<Value>(&line) else { continue };
        let event = value.get("type").and_then(Value::as_str) == Some("event_msg");
        let to = if event { &mut page.told } else { &mut page.said };
        let turns = turns_of(program, &mut value, agent);
        page.cut |= !whole && turns.iter().any(|(_, text, _)| has_cut(text));
        to.extend(turns.into_iter().map(|(user, text, at)| (start, Said { user, text, at })));
    }
    page.next = at;
    page.mark = if inside { 0 } else { before.mark() };
    Ok(page)
}

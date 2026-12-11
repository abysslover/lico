//! The conversations that began outside Lico, read from the programs' own records (`M25-P20`).
//!
//! A conversation that Lico has no record of (the program was run in a terminal of its own, or before Lico existed) is still on the disk in the program's own files: Claude's
//! `projects/*/<id>.jsonl`, Codex's `sessions/YYYY/MM/DD/rollout-*-<id>.jsonl[.zst]`, agy's `conversations/<id>.db`. One adapter for each program turns it into the same thing: what was said,
//! by whom and when, and nothing else (no tool output, no thinking, no image, no text the program made for itself). The parsers are the ones of the Chats list (`lico_sayings::Sayings`), so the
//! list, the opening of a tab, the follower and the hand-over agree on what a saying is.
//!
//! Each adapter is **pinned to what was measured** (`versions.rs`): a record written by any other version of its program, a store of any other layout, a link in place of a file, two files
//! of one id and a file that is too long are refused by name (`Refusal`) and nothing is guessed. Every file is opened once without following a link; a line over `MAX_LINE` is read past
//! and counted; only the newest `cap` bytes of what was said are kept, so a record of a gigabyte is read in a bounded memory. The sayings become the lines and the times of the record that
//! `continuation::build` makes the file of (`to_records`), unchanged from the hand-over of a session of Lico (`M25-P19`).

mod agy;
pub mod check;
mod claude;
mod codex;
#[cfg(test)]
mod tests;
mod until;
#[cfg(test)]
mod until_tests;
pub mod versions;
mod window;
#[cfg(test)]
mod window_tests;
#[cfg(test)]
mod zstd_tests;

use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use lico_text::{clip, sanitize};
use lico_text::leads;
use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};
use lico_util::shape::valid_provider_session;

pub(crate) use until::until;
pub(crate) use window::{piece, pieces, PIECE_BYTES};
#[cfg(test)]
pub(crate) use until::current as until_now;

/// The programs whose records are read here.
pub const PROGRAMS: [&str; 3] = ["claude", "codex", "agy"];

/// A record file longer than this is not read. It is read line by line into a bounded memory, so the size costs time only; the longest conversation measured on this machine is 1.07 GiB
/// (2 of 114 were over 1 GiB), so the bound is 2 GiB: every measured conversation can be continued and a runaway file is still refused.
pub const MAX_RECORD: u64 = 1 << 31;
/// The most lines of one saying that are put in the file; the rest is said in one line.
const MAX_SAID_LINES: usize = 400;
/// The longest line of a saying in the file, in bytes.
const MAX_LINE_BYTES: usize = 4096;
/// The longest folder a record may name.
const MAX_FOLDER: usize = 1024;

/// One thing said: whose, what, and when (seconds; `None` when the record gives no time).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub user: bool,
    pub text: String,
    pub at: Option<u64>,
}

/// A conversation as the program's own record tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub program: &'static str,
    pub id: String,
    /// The versions of the program that wrote the record, in the order they first appear (none for agy: its layout is checked instead).
    pub versions: Vec<String>,
    /// The folder the program worked in, as the record names it (absolute, plain), when it does.
    pub folder: Option<String>,
    /// The title the program gave the conversation, when it did.
    pub title: Option<String>,
    /// What was said, oldest first: the newest part of it within the bound.
    pub said: Vec<Said>,
    /// How much older was not kept because of the bound: sayings for Claude and Codex, steps of the store for agy.
    pub left_out: usize,
    /// Lines of the record that did not parse or were too long (read past and counted).
    pub skipped: u64,
}

/// Why a conversation was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NotFound,
    Ambiguous,
    Unreadable,
    TooLarge,
    /// Another thing is writing it right now, or it changed under the read: try again.
    Busy,
    /// Written by a version of its program that was not measured (`version` is empty when the record names none).
    UnknownVersion { program: &'static str, version: String },
    /// A store of another layout than the measured one (`what` names which part).
    Layout { program: &'static str, what: &'static str },
    /// A compressed record that Lico does not decode: a frame that needs a dictionary or a window over the bound (`lico-zstd`).
    Compressed,
    /// The record holds nothing that was said.
    Empty,
}

/// What the decoder of compressed records names, in the words of this module (the one place the two meet).
impl From<lico_zstd::Fault> for Refusal {
    fn from(fault: lico_zstd::Fault) -> Refusal {
        match fault {
            lico_zstd::Fault::Unreadable => Refusal::Unreadable,
            lico_zstd::Fault::Unsupported => Refusal::Compressed,
            lico_zstd::Fault::TooLarge => Refusal::TooLarge,
        }
    }
}

impl Refusal {
    /// The error name the host answers with (`lico_protocol.v1.ERRORS`).
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::NotFound => "record_not_found",
            Refusal::Ambiguous => "record_ambiguous",
            Refusal::Unreadable => "record_unreadable",
            Refusal::TooLarge => "too_large",
            Refusal::Busy => "busy",
            Refusal::UnknownVersion { .. } | Refusal::Layout { .. } => "unknown_record_version",
            Refusal::Compressed => "record_compressed",
            Refusal::Empty => "no_conversation_yet",
        }
    }

    /// The refusal in words, with the program and the version in them (the host's log and `lico records check` print these; the socket carries the name only).
    pub fn words(&self) -> String {
        match self {
            Refusal::NotFound => "no record of this conversation was found".into(),
            Refusal::Ambiguous => "more than one record has this id".into(),
            Refusal::Unreadable => "the record cannot be read".into(),
            Refusal::TooLarge => "the record is too large".into(),
            Refusal::Busy => "the record is being written; try again".into(),
            Refusal::UnknownVersion { program, version } if version.is_empty() => format!("a {program} record that names no version of its program"),
            Refusal::UnknownVersion { program, version } => format!("{program} {version} was not measured"),
            Refusal::Layout { program, what } => format!("a store of {program} whose {what} is not the measured one"),
            Refusal::Compressed => "a compressed record that Lico does not decode".into(),
            Refusal::Empty => "nothing was said in it".into(),
        }
    }
}

/// A version string as the words of a refusal may carry it: plain characters only, and not long.
pub(crate) fn plain(raw: &str) -> String {
    raw.chars().take(40).map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+') { c } else { '?' }).collect()
}

/// A folder as a record names it: absolute, no control character, not long, no trailing slash.
pub(crate) fn folder_of(raw: &str) -> Option<String> {
    (raw.starts_with('/') && raw.len() <= MAX_FOLDER && !raw.chars().any(char::is_control)).then(|| if raw.len() > 1 { raw.trim_end_matches('/').to_string() } else { raw.to_string() }).filter(|f| !f.is_empty())
}

/// A text a record gives as a title: one line, cleaned, not empty.
pub(crate) fn title_of(raw: Option<&serde_json::Value>) -> Option<String> {
    let text = leads::agent_text(raw?.as_str()?).text;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}

/// A file opened once for reading, never through a link: the handle that was opened is the one that is checked.
pub(crate) fn open_regular(path: &Path) -> Result<std::fs::File, Refusal> {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        return Err(Refusal::NotFound);
    }
    let file = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Refusal::NotFound,
        _ if e.raw_os_error() == Some(40) => Refusal::NotFound, // ELOOP: a link took the place of the file between the two looks
        _ => Refusal::Unreadable,
    })?;
    match file.metadata() {
        Ok(meta) if meta.file_type().is_file() => Ok(file),
        Ok(_) => Err(Refusal::NotFound),
        Err(_) => Err(Refusal::Unreadable),
    }
}

/// Read conversation `id` of `program` from the program's own home (for agy the home that holds `.gemini`): the newest `cap` bytes of what was said.
pub fn read(program: &str, home: &Path, id: &str, cap: usize) -> Result<Found, Refusal> {
    if !valid_provider_session(id) {
        return Err(Refusal::NotFound);
    }
    let found = match program {
        "claude" => claude::read(home, id, cap)?,
        "codex" => codex::read(home, id, cap)?,
        "agy" => agy::read(home, id, cap)?,
        _ => return Err(Refusal::NotFound),
    };
    if found.said.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(found)
}

/// The decoded bytes of a compressed record (`.jsonl.zst`) as a stream, for the Chats list (`M25-P34`): the head of a card, its turns. The stream ends with an error, never with a quiet end, when the
/// record is cut off, is no zstd, needs more than the window allows or is longer than `limit` decoded bytes; a reader that wants only the first part simply stops reading.
pub(crate) fn compressed_stream<R: std::io::Read>(source: R, limit: u64) -> impl std::io::Read {
    lico_zstd::Frames::new(source, limit)
}

/// The frames of the real `zstd` program that the tests of the Chats list read compressed records from (`components/zstd/fixtures/`).
#[cfg(test)]
pub(crate) fn fixture(name: &str) -> &'static [u8] {
    lico_zstd::testing::fixture(name)
}

/// The data as one frame of raw blocks, for the tests of the Chats list that need a record of a size the real program's fixtures do not have.
#[cfg(test)]
pub(crate) fn raw_frame(data: &[u8]) -> Vec<u8> {
    lico_zstd::testing::raw_frame(data)
}

/// What was said in the Codex conversation `id` of `home`, plain or compressed, with a bound `limit` on the bytes of the record (decoded, for a compressed one): the adapter of `read` for the
/// opening of a tab (`M25-P34`), which has to bound the time as well as the memory.
pub(crate) fn read_codex_bounded(home: &Path, id: &str, cap: usize, limit: u64) -> Result<Found, Refusal> {
    if !valid_provider_session(id) {
        return Err(Refusal::NotFound);
    }
    let found = codex::read_bounded(home, id, cap, limit)?;
    if found.said.is_empty() {
        return Err(Refusal::Empty);
    }
    Ok(found)
}

/// The name a new session takes: the title the program gave, else the first thing the person said, else the program and the start of the id.
pub fn name_of(found: &Found) -> String {
    let first = found.said.iter().find(|s| s.user).map(|s| s.text.as_str());
    crate::chats::clean_title(found.title.as_deref().or(first).unwrap_or(""), found.program, &found.id)
}

fn tail_note(left: usize) -> String {
    format!("({left} more line{} of this left out)", if left == 1 { "" } else { "s" })
}

/// A saying as the record of a session holds it: the person's lines marked `>> `, the program's tagged where one would pass for a line of the host.
fn record_of(said: &Said) -> String {
    let total = said.text.lines().count();
    let mut lines: Vec<String> = said
        .text
        .lines()
        .take(MAX_SAID_LINES)
        .enumerate()
        .map(|(k, raw)| {
            if said.user {
                clip(&sanitize(&format!("{}{raw}", if k == 0 { ">> " } else { ">>   " })), MAX_LINE_BYTES)
            } else {
                leads::agent_record(raw, MAX_LINE_BYTES)
            }
        })
        .collect();
    if total > MAX_SAID_LINES {
        let note = tail_note(total - MAX_SAID_LINES);
        lines.push(if said.user { format!(">>   {note}") } else { leads::agent_line(&note) });
    }
    lines.join("\n")
}

/// The sayings as the records and the recorded times that `continuation::build` takes (the number of a record is its place among the sayings).
pub fn to_records(found: &Found) -> (Vec<(i64, Vec<u8>)>, Vec<(i64, u64)>) {
    let (mut records, mut runs) = (Vec::with_capacity(found.said.len()), Vec::new());
    for (k, said) in found.said.iter().enumerate() {
        let seq = k as i64;
        records.push((seq, record_of(said).into_bytes()));
        if let Some(at) = said.at {
            runs.push((seq, at));
        }
    }
    (records, runs)
}

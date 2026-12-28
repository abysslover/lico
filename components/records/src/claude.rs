//! Claude Code's own record of a conversation: `<home>/projects/<project folder>/<id>.jsonl`, one JSON object a line (`M25-P20`). Found, opened and bounded as the older whole-conversation
//! reader does (`lico-claude-record`); what was said is what the Chats list says (`lico_sayings::Sayings`). Every `user` and `assistant` line must name a measured version of the program.

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;

use super::until::Late;
use super::window::Stream;
use super::{folder_of, plain, title_of, versions, Found, Refusal, MAX_RECORD};
use lico_sayings::Sayings;
use lico_claude_record::{locate, next_line_at, Fault, Line};

fn refusal(fault: Fault) -> Refusal {
    match fault {
        Fault::NotFound => Refusal::NotFound,
        Fault::Ambiguous => Refusal::Ambiguous,
        Fault::Format => Refusal::Unreadable,
        Fault::TooLarge => Refusal::TooLarge,
        Fault::Unreadable => Refusal::Unreadable,
    }
}

pub(super) fn read(home: &Path, id: &str, cap: usize) -> Result<Found, Refusal> {
    let file = locate(home, id).map_err(refusal)?;
    let len = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
    if len > MAX_RECORD {
        return Err(Refusal::TooLarge);
    }
    parse(file.take(len), id, cap) // what was there when it was opened: a line the program is writing now is a cut one
}

/// The record from `start` bytes in, as a stream (a file is sought), and how far in that is: `start` bytes, or the whole length when the record is shorter.
pub(super) fn open_at(home: &Path, id: &str, start: u64) -> Result<(Stream, u64), Refusal> {
    let mut file = locate(home, id).map_err(refusal)?;
    let len = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
    if len > MAX_RECORD {
        return Err(Refusal::TooLarge);
    }
    let start = start.min(len);
    file.seek(SeekFrom::Start(start)).map_err(|_| Refusal::Unreadable)?;
    Ok((Stream::File(file.take(len - start)), start))
}

pub(super) fn parse(reader: impl Read, id: &str, cap: usize) -> Result<Found, Refusal> {
    parse_window(&mut BufReader::with_capacity(64 << 10, Late(reader)), id, cap, &mut 0, u64::MAX)
}

/// The sayings of the lines that start before offset `to` of a record: the reader stands at the start of a line, at offset `at`, which moves on as lines are read (`records::window` cuts a record into
/// pieces by it). A whole record is `to` at the end of the world.
pub(super) fn parse_window(reader: &mut impl BufRead, id: &str, cap: usize, at: &mut u64, to: u64) -> Result<Found, Refusal> {
    let (mut said, mut line, mut seen) = (Sayings::new("claude", cap), Vec::new(), Vec::<String>::new());
    let (mut folder, mut ai, mut custom, mut skipped) = (None, None, None, 0u64);
    while *at < to {
        match next_line_at(reader, &mut line, at).map_err(|_| Refusal::Unreadable)? {
            Line::End => break,
            Line::Long => {
                skipped += 1;
                continue;
            }
            Line::Whole | Line::Unended => {}
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(value) = serde_json::from_slice::<Value>(&line) else {
            skipped += 1; // a line that did not parse, or the last one cut off by the program that was writing it
            continue;
        };
        match value.get("type").and_then(Value::as_str) {
            Some(kind @ ("user" | "assistant")) => {
                let version = value.get("version").and_then(Value::as_str).unwrap_or("");
                if !versions::known("claude", version) {
                    return Err(Refusal::UnknownVersion { program: "Claude", version: plain(version) });
                }
                if !versions::claude_shape(&value, kind) {
                    return Err(Refusal::Layout { program: "Claude", what: "message" });
                }
                if !seen.iter().any(|s| s == version) {
                    seen.push(version.to_string());
                }
                if folder.is_none() {
                    folder = value.get("cwd").and_then(Value::as_str).and_then(folder_of);
                }
                said.feed(&value);
            }
            Some("ai-title") => ai = title_of(value.get("aiTitle")).or(ai),
            Some("custom-title") => custom = title_of(value.get("customTitle")).or(custom),
            _ => {}
        }
    }
    let left_out = said.dropped;
    Ok(Found {
        program: "claude",
        id: id.to_string(),
        versions: seen,
        folder,
        title: custom.or(ai),
        said: said.finish(false).into_iter().map(|(user, text, at)| super::Said { user, text, at }).collect(),
        left_out,
        skipped,
    })
}

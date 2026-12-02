//! Claude Code's own record of a conversation: `<home>/projects/<project folder>/<id>.jsonl`, one JSON object a line (`M25-P20`). Found, opened and bounded as the older whole-conversation
//! reader does (`provider_record`); what was said is what the Chats list says (`chats::Sayings`). Every `user` and `assistant` line must name a measured version of the program.

use std::io::{BufReader, Read};
use std::path::Path;

use serde_json::Value;

use super::until::Late;
use super::{folder_of, plain, title_of, versions, Found, Refusal, MAX_RECORD};
use crate::chats::Sayings;
use crate::provider_record::{locate, next_line, Fault, Line};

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

pub(super) fn parse(reader: impl Read, id: &str, cap: usize) -> Result<Found, Refusal> {
    let mut reader = BufReader::with_capacity(64 << 10, Late(reader));
    let (mut said, mut line, mut seen) = (Sayings::new("claude", cap), Vec::new(), Vec::<String>::new());
    let (mut folder, mut ai, mut custom, mut skipped) = (None, None, None, 0u64);
    loop {
        match next_line(&mut reader, &mut line).map_err(|_| Refusal::Unreadable)? {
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
            Some("user" | "assistant") => {
                let version = value.get("version").and_then(Value::as_str).unwrap_or("");
                if !versions::known("claude", version) {
                    return Err(Refusal::UnknownVersion { program: "Claude", version: plain(version) });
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

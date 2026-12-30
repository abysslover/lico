//! The model a Claude Code conversation last ran on, read from the end of its record (`M31-P03`): a conversation that is taken over goes on with it, unless the
//! person chose another. Claude Code writes the model on every line of the assistant (measured with 2.1.358: `message.model`, the full name of the model; a line the
//! program made up itself names `<synthetic>`), and with it the tokens the request carried (`message.usage`), which is how full the conversation was (`M31-P07f`). The record is read backwards in pieces, so a long conversation costs what its last answer is long.

use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const PIECE: u64 = 256 * 1024;
const FURTHEST: u64 = 16 * 1024 * 1024; // no answer of the assistant in the last 16 MiB: none is named, and the program's own default counts

/// A name that can be given to the program as a model: it can never read as an option, and it is short (the rule of a model the person types).
fn valid(name: &str) -> bool {
    name.len() <= 60 && name.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn has(line: &[u8], word: &[u8]) -> bool {
    line.windows(word.len()).any(|part| part == word)
}

/// What the end of a record says: the model of the last answer, and the tokens the conversation held at it (0: not known), or after it was made shorter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Last {
    pub model: Option<String>,
    pub used: u64,
}

/// What one line of a record says: an answer of the conversation itself (not of a sub-agent kept in the same record) that names a real model, or the mark of a compaction.
fn of_line(line: &[u8]) -> Option<Last> {
    if has(line, b"\"compact_boundary\"") {
        let said: Value = serde_json::from_slice(line).ok()?;
        let used = said.pointer("/compactMetadata/postTokens").and_then(Value::as_u64)?;
        return (said["type"] == "system").then_some(Last { model: None, used });
    }
    if !has(line, b"\"assistant\"") || !has(line, b"\"model\"") {
        return None; // most lines, and the long ones (what a tool gave back), are not read as JSON at all
    }
    let said: Value = serde_json::from_slice(line).ok()?;
    if said["type"] != "assistant" || said["isSidechain"] == true {
        return None;
    }
    let model = said["message"]["model"].as_str().filter(|name| valid(name))?.to_string();
    let count = |key: &str| said["message"]["usage"][key].as_u64().unwrap_or(0);
    Some(Last { model: Some(model), used: count("input_tokens") + count("cache_creation_input_tokens") + count("cache_read_input_tokens") })
}

/// The lines of the record `file`, the last first, each given to `take` until it says that it has enough; `None` for a file that is not a plain one and for a read that failed.
pub(super) fn backwards(file: &Path, take: &mut dyn FnMut(&[u8]) -> bool) -> Option<()> {
    let (mut record, len, _) = super::open_regular_nofollow(file)?;
    lines_back(&mut record, len, (PIECE, FURTHEST), take)
}

fn last_newline(bytes: &[u8]) -> Option<usize> {
    let at = bytes.iter().rposition(|&b| b == b'\n');
    #[cfg(test)]
    tests::LOOKED_AT.with(|sum| sum.set(sum.get() + bytes.len() - at.unwrap_or(0)));
    at
}

/// Each byte is searched for a newline once, however long its line is.
fn lines_back(record: &mut (impl Read + Seek), len: u64, (size, furthest): (u64, u64), take: &mut dyn FnMut(&[u8]) -> bool) -> Option<()> {
    let mut end = len;
    let mut carried: Vec<Vec<u8>> = Vec::new(); // the parts of a line whose beginning is further back, the last first; no newline is in them
    while end > 0 && len - end < furthest {
        let start = end.saturating_sub(size);
        let mut piece = vec![0u8; (end - start) as usize];
        record.seek(SeekFrom::Start(start)).ok()?;
        record.read_exact(&mut piece).ok()?;
        while let Some(at) = last_newline(&piece) {
            if take(&whole(piece[at + 1..].to_vec(), &mut carried)) {
                return Some(());
            }
            piece.truncate(at);
        }
        carried.push(piece);
        end = start;
    }
    if end == 0 && len > 0 {
        take(&whole(Vec::new(), &mut carried));
    }
    Some(())
}

/// A line from its beginning and the parts after it, of which none is left.
fn whole(mut line: Vec<u8>, carried: &mut Vec<Vec<u8>>) -> Vec<u8> {
    carried.drain(..).rev().for_each(|part| line.extend(part));
    line
}

/// What the end of the record `file` says, or none: no answer that names a model, a file that is not a plain one, a read that failed.
pub(super) fn last(file: &Path) -> Option<Last> {
    let mut shorter = None; // the conversation was made shorter after its last answer: it holds what the mark says
    let mut found = None;
    backwards(file, &mut |line| {
        match of_line(line) {
            Some(said) if said.model.is_some() => found = Some(Last { used: shorter.unwrap_or(said.used), ..said }),
            Some(said) => shorter = shorter.or(Some(said.used)),
            None => {}
        }
        found.is_some()
    })?;
    found
}

/// When the conversation in an already-opened record was last spoken in, by the person or the agent: the time of the last non-meta, non-sidechain message line.
/// What a program writes for itself when it starts or ends (its costs, its settings, sidechain/meta records) is skipped, even when it changes the file's mtime.
pub(super) fn spoken_in_file(record: &mut std::fs::File, len: u64) -> Option<u64> {
    let mut found = None;
    lines_back(record, len, (PIECE, FURTHEST), &mut |line| {
        if !has(line, b"\"timestamp\"") || !(has(line, b"\"user\"") || has(line, b"\"assistant\"")) {
            return false;
        }
        let said: Value = serde_json::from_slice(line).unwrap_or_default();
        let claude_msg = matches!(said["type"].as_str(), Some("user" | "assistant"))
            && said["isMeta"] != true
            && said["isSidechain"] != true;
        let codex_msg = said["type"] == "response_item" && said["payload"]["type"] == "message";
        found = said["timestamp"].as_str().filter(|_| claude_msg || codex_msg).and_then(lico_util::time::parse_iso8601_ts);
        found.is_some()
    })?;
    found
}

/// When the conversation of the record `file` was last spoken in, by the person or the agent.
pub(super) fn spoken(file: &Path) -> Option<u64> {
    let (mut record, len, _) = super::open_regular_nofollow(file)?;
    spoken_in_file(&mut record, len)
}

/// How much of the beginning of a line is looked at for the name of a model: the programs write it before what was said.
const NEAR: usize = 4096;

/// The model that `line` of a record says answered, when it is none of `known` (M33-P59): for Claude Code an answer of the conversation itself, for Codex the settings of a turn.
pub(super) fn answered(provider: &str, line: &[u8], known: &[String]) -> Option<String> {
    let near = String::from_utf8_lossy(&line[..line.len().min(NEAR)]);
    if provider == "claude" {
        let (_, rest) = near.split_once("\"model\":")?;
        let named = rest.trim_start().strip_prefix('"')?.split('"').next()?;
        if known.iter().any(|one| one == named) { return None; } // (nearly every line: it is not read as JSON)
        return of_line(line)?.model.filter(|model| !known.contains(model));
    }
    if !near.contains("turn_context") { return None; }
    let said: Value = serde_json::from_slice(line).ok()?;
    let model = said["payload"]["model"].as_str().filter(|name| said["type"] == "turn_context" && valid(name))?;
    (!known.iter().any(|one| one == model)).then(|| model.to_string())
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/model__tests.rs"]
mod tests;

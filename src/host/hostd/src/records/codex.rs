//! Codex's own record of a conversation: `<home>/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl` (`M25-P20`), or the same compressed (`.jsonl.zst`, which waits for the owner's decision,
//! `OD-177`, and is refused as `Compressed` until then). Every `session_meta` line must name a measured version of the program (`payload.cli_version`); a conversation that was resumed
//! holds two of them. What was said is what the Chats list says (`chats::Sayings`): the messages of the record, and the events of it only when it holds no message of its own.

use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{folder_of, open_regular, plain, versions, Found, Refusal, MAX_RECORD};
use crate::chats::Sayings;
use crate::provider_record::{next_line, Line};

/// Folders of the sessions tree looked into (`sessions/YYYY/MM/DD/` is three deep).
const MAX_DEPTH: usize = 5;
/// Files looked at in the tree: a machine with this many records is not one person's.
const MAX_FILES: usize = 200_000;

/// How a file of the tree is named for the id: `rollout-<time>-<id>.jsonl`, `<id>.jsonl`, and the same with `.zst`.
fn named(file: &str, id: &str) -> Option<bool> {
    let (stem, packed) = match file.strip_suffix(".jsonl.zst") {
        Some(stem) => (stem, true),
        None => (file.strip_suffix(".jsonl")?, false),
    };
    (stem == id || stem.ends_with(&format!("-{id}"))).then_some(packed)
}

fn search(dir: &Path, depth: usize, left: &mut usize, id: &str, found: &mut Vec<(PathBuf, bool)>) {
    if depth > MAX_DEPTH || !std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir()) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if *left == 0 {
            return;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if meta.file_type().is_dir() {
            search(&path, depth + 1, left, id, found);
        } else if meta.file_type().is_file() {
            *left -= 1;
            if let Some(packed) = path.file_name().and_then(|n| n.to_str()).and_then(|n| named(n, id)) {
                found.push((path, packed));
            }
        }
    }
}

/// The one file of the conversation under `home` (and whether it is compressed): none or more than one is a refusal.
fn locate(home: &Path, id: &str) -> Result<(PathBuf, bool), Refusal> {
    let (mut found, mut left) = (Vec::new(), MAX_FILES);
    search(&home.join("sessions"), 0, &mut left, id, &mut found);
    match found.len() {
        0 => Err(Refusal::NotFound),
        1 => Ok(found.remove(0)),
        _ => Err(Refusal::Ambiguous),
    }
}

pub(super) fn read(home: &Path, id: &str, cap: usize) -> Result<Found, Refusal> {
    let (path, packed) = locate(home, id)?;
    if packed {
        return Err(Refusal::Compressed);
    }
    let file = open_regular(&path)?;
    let len = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
    if len > MAX_RECORD {
        return Err(Refusal::TooLarge);
    }
    parse(file.take(len), id, cap)
}

pub(super) fn parse(reader: impl Read, id: &str, cap: usize) -> Result<Found, Refusal> {
    let mut reader = BufReader::with_capacity(64 << 10, reader);
    let (mut said, mut line, mut seen) = (Sayings::new("codex", cap), Vec::new(), Vec::<String>::new());
    let (mut folder, mut skipped) = (None, 0u64);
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
            skipped += 1;
            continue;
        };
        if value.get("type").and_then(Value::as_str) == Some("session_meta") {
            let version = value.pointer("/payload/cli_version").and_then(Value::as_str).unwrap_or("");
            if !versions::known("codex", version) {
                return Err(Refusal::UnknownVersion { program: "Codex", version: plain(version) });
            }
            if !seen.iter().any(|s| s == version) {
                seen.push(version.to_string());
            }
            if folder.is_none() {
                folder = value.pointer("/payload/cwd").and_then(Value::as_str).and_then(folder_of);
            }
        }
        said.feed(&value);
    }
    if seen.is_empty() {
        return Err(Refusal::UnknownVersion { program: "Codex", version: String::new() }); // a record that names no version is not one that was measured
    }
    let left_out = said.dropped;
    Ok(Found {
        program: "codex",
        id: id.to_string(),
        versions: seen,
        folder,
        title: None,
        said: said.finish(true).into_iter().map(|(user, text, at)| super::Said { user, text, at }).collect(),
        left_out,
        skipped,
    })
}

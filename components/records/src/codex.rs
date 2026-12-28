//! Codex's own record of a conversation: `<home>/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl` (`M25-P20`), or the same compressed (`.jsonl.zst`, which Codex does for a record that has
//! been cold for seven days; `lico-zstd` decodes it as a stream, every frame to the end). When both of one name exist the plain one is the record, as Codex itself chooses. Every
//! `session_meta` line must name a measured version of the program (`payload.cli_version`; compressing adds none and changes none); a conversation that was resumed holds two of them.
//! What was said is what the Chats list says (`lico_sayings::Sayings`): the messages of the record, and the events of it only when it holds no message of its own.

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::until::Late;
use super::window::Stream;
use lico_zstd::Frames;
use super::{folder_of, open_regular, plain, versions, Found, Refusal, MAX_RECORD};
use lico_sayings::Sayings;
use lico_claude_record::{next_line_at, Line};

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

/// The one file of the conversation under `home` (and whether it is compressed): none or more than one is a refusal. A plain file and the compressed one of the same name are one
/// record, and the plain one is it: Codex writes a plain file again when a compressed conversation goes on, and prefers it when it reads.
fn locate(home: &Path, id: &str) -> Result<(PathBuf, bool), Refusal> {
    let (mut found, mut left) = (Vec::new(), MAX_FILES);
    search(&home.join("sessions"), 0, &mut left, id, &mut found);
    let plain: Vec<PathBuf> = found.iter().filter(|(_, packed)| !packed).map(|(path, _)| path.clone()).collect();
    found.retain(|(path, packed)| !*packed || !plain.contains(&path.with_extension("")));
    match found.len() {
        0 => Err(Refusal::NotFound),
        1 => Ok(found.remove(0)),
        _ => Err(Refusal::Ambiguous),
    }
}

pub(super) fn read(home: &Path, id: &str, cap: usize) -> Result<Found, Refusal> {
    read_bounded(home, id, cap, MAX_RECORD)
}

/// Read with a bound `limit` on the bytes of the record: the file as it is, and the decoded bytes of a compressed one. A file that disappears between the look and the opening (Codex
/// swaps a compressed record for a plain one when the conversation goes on) is looked for once more.
pub(super) fn read_bounded(home: &Path, id: &str, cap: usize, limit: u64) -> Result<Found, Refusal> {
    for attempt in 0..2 {
        let (path, packed) = locate(home, id)?;
        let file = match open_regular(&path) {
            Ok(file) => file,
            Err(Refusal::NotFound) if attempt == 0 => continue,
            Err(other) => return Err(other),
        };
        let len = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
        if len > limit {
            return Err(Refusal::TooLarge);
        }
        if !packed {
            return parse(file.take(len), id, cap);
        }
        let mut frames = Frames::new(file.take(len), limit);
        return match (parse(&mut frames, id, cap), frames.fault().map(Refusal::from)) {
            (Err(Refusal::Unreadable), Some(why)) => Err(why), // the stream says why: a window or a dictionary Lico does not decode, a record that decoded too long
            (other, _) => other,
        };
    }
    Err(Refusal::NotFound)
}

/// The record from `start` bytes in, as a stream, and how far in that is: a plain file is sought; a compressed one is decoded from its start, so it is not brought on (the caller reads past what it does not want).
/// A file that disappears between the look and the opening is looked for once more, as `read_bounded` does.
pub(super) fn open_at(home: &Path, id: &str, start: u64, limit: u64) -> Result<(Stream, u64), Refusal> {
    for attempt in 0..2 {
        let (path, packed) = locate(home, id)?;
        let mut file = match open_regular(&path) {
            Ok(file) => file,
            Err(Refusal::NotFound) if attempt == 0 => continue,
            Err(other) => return Err(other),
        };
        let len = file.metadata().map_err(|_| Refusal::Unreadable)?.len();
        if len > limit {
            return Err(Refusal::TooLarge);
        }
        if packed {
            return Ok((Stream::Frames(Frames::new(file.take(len), limit)), 0));
        }
        let start = start.min(len);
        file.seek(SeekFrom::Start(start)).map_err(|_| Refusal::Unreadable)?;
        return Ok((Stream::File(file.take(len - start)), start));
    }
    Err(Refusal::NotFound)
}

pub(super) fn parse(reader: impl Read, id: &str, cap: usize) -> Result<Found, Refusal> {
    parse_window(&mut BufReader::with_capacity(64 << 10, Late(reader)), id, cap, &mut 0, u64::MAX, true)
}

/// The sayings of the lines that start before offset `to` of a record (see `claude::parse_window`). The version of the program is named by the first lines of a record, so a record that names none is
/// refused when the window is `first` (the one that starts the record) and not otherwise.
pub(super) fn parse_window(reader: &mut impl BufRead, id: &str, cap: usize, at: &mut u64, to: u64, first: bool) -> Result<Found, Refusal> {
    let (mut said, mut line, mut seen) = (Sayings::new("codex", cap), Vec::new(), Vec::<String>::new());
    let (mut folder, mut skipped) = (None, 0u64);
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
        } else if !versions::codex_shape(&value) {
            return Err(Refusal::Layout { program: "Codex", what: "message" });
        }
        said.feed(&value);
    }
    if first && seen.is_empty() {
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

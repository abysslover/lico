//! The memory note of a pinned Bot (`M25-P28c`, step 2): the one thing a Bot writes.
//!
//! The owner's words of 2026-12-01 (OD-174, answered again): a pinned Bot only READS the folder and the sessions of the folder it is pinned in, and it WRITES only its own space, at its own address
//! (`lico://bot/<id>/memory`): a summary of the long-term memory of the project that it keeps for itself. This file is that space and nothing else: one plain text, kept in the state folder of Lico
//! (never in the owner's folder, never in the repository), replaced WHOLE by each write, with the version before it kept once. It names no other module of the host (a leaf) and holds no session:
//! who may write it (only the session of the Bot itself) is decided by the tool that calls it (`ipc/bots_ops.rs`).
//!
//! The rules, each pinned by a test: an address of twelve lowercase hexadecimal digits and nothing else makes a file name (so no path can be made from a request); a note is at most `MAX_BYTES` (64 KiB),
//! and past `CONDENSE_BYTES` (48 KiB) the answer to a write asks the Bot to condense it; the text is UTF-8 with no control character other than newline and tab (a CR LF is made a newline) and is not only
//! blank; the folder is made owner-only (0700) and a note and its predecessor owner-only (0600); a write goes to a temporary file that is synced and then renamed over the note, after the note was linked as the
//! version before (a hard link: the note is never missing, and a crash leaves either the old note or the new one); a write of the text the note already has changes nothing, so that the version before stays the
//! one that was really before; a note that is not a plain file (a link), longer than the bound, or not text is not read.

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

/// The longest note the host keeps, in bytes.
pub const MAX_BYTES: usize = 64 * 1024;
/// Past this many bytes the Bot is asked to condense the note (the host still keeps it, up to `MAX_BYTES`).
pub const CONDENSE_BYTES: usize = 48 * 1024;
/// The folder of the notes inside the state folder.
const DIR: &str = "bot_memory";

/// The writes, one at a time: the note, the version before it and the temporary file are changed together.
static LOCK: Mutex<()> = Mutex::new(());

/// What a note is without its words: its size in bytes and when it was written (seconds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meta {
    pub bytes: usize,
    pub at: u64,
}

/// A note as it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub meta: Meta,
}

/// What a write did: what the note is now, and whether the text was new (a write of the very text the note has changes nothing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    pub meta: Meta,
    pub changed: bool,
}

/// The id of an address: twelve lowercase hexadecimal digits (the same rule as the record of the Bots, which this file does not name).
fn id_ok(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn file(state: &Path, id: &str, previous: bool) -> Option<PathBuf> {
    id_ok(id).then(|| state.join(DIR).join(format!("{id}{}", if previous { ".before.txt" } else { ".txt" })))
}

/// What the file is, if it is a plain file (a link, a folder or nothing is none).
fn plain(path: &Path) -> Option<std::fs::Metadata> {
    std::fs::symlink_metadata(path).ok().filter(|m| m.file_type().is_file())
}

fn meta_of(m: &std::fs::Metadata) -> Meta {
    Meta { bytes: usize::try_from(m.len()).unwrap_or(usize::MAX), at: m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()) }
}

/// What the note of a Bot is now, or none when it has no note (or a file that is no plain file).
pub fn meta(state: &Path, id: &str) -> Option<Meta> {
    plain(&file(state, id, false)?).map(|m| meta_of(&m))
}

/// The note of a Bot (`previous`: the version before it): `Ok(None)` when there is none, `Err` for an address that is no address (`bad_request`) and for a file that is longer than the bound, is not text or
/// cannot be read (`settings_failed`: it is never served in part).
pub fn read(state: &Path, id: &str, previous: bool) -> Result<Option<Note>, &'static str> {
    let path = file(state, id, previous).ok_or("bad_request")?;
    let Some(found) = plain(&path) else { return Ok(None) };
    let meta = meta_of(&found);
    if meta.bytes > MAX_BYTES {
        return Err("settings_failed");
    }
    let text = std::fs::read(&path).ok().and_then(|bytes| String::from_utf8(bytes).ok()).ok_or("settings_failed")?;
    Ok(Some(Note { text, meta }))
}

/// The text a write keeps, or the reason it is refused: `empty` (nothing but blanks), `too_long` (over `MAX_BYTES` bytes, counted in bytes: a Hangul syllable is three) and `bad_text` (a control character
/// other than newline and tab; a CR LF is made a newline first).
pub fn check(text: &str) -> Result<String, &'static str> {
    let text = text.replace("\r\n", "\n");
    if text.trim().is_empty() {
        return Err("empty");
    }
    if text.len() > MAX_BYTES {
        return Err("too_long");
    }
    if text.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err("bad_text");
    }
    Ok(text)
}

/// Write the note of a Bot whole, keeping the version before it once. `Err` is a code of the protocol: `bad_request` (an address that is none), `empty`, `too_long`, `bad_text` (see `check`) or
/// `settings_failed` (the state folder could not be written: the note as it was is still there).
pub fn write(state: &Path, id: &str, text: &str) -> Result<Saved, &'static str> {
    let text = check(text)?;
    let (current, before) = (file(state, id, false).ok_or("bad_request")?, file(state, id, true).ok_or("bad_request")?);
    let _one = LOCK.lock().unwrap();
    let dir = current.parent().ok_or("settings_failed")?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|_| "settings_failed")?;
    if let Some(found) = plain(&current).filter(|m| m.len() == text.len() as u64) {
        if std::fs::read(&current).is_ok_and(|old| old == text.as_bytes()) {
            return Ok(Saved { meta: meta_of(&found), changed: false });
        }
    }
    let temporary = dir.join(format!("{id}.tmp"));
    let mut out = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary).map_err(|_| "settings_failed")?;
    out.write_all(text.as_bytes()).and_then(|()| out.sync_all()).map_err(|_| "settings_failed")?;
    drop(out);
    match std::fs::remove_file(&before) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("settings_failed"),
    }
    match std::fs::hard_link(&current, &before) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {} // the first note: nothing before it
        Err(_) => return Err("settings_failed"),
    }
    std::fs::rename(&temporary, &current).map_err(|_| "settings_failed")?;
    let meta = meta(state, id).ok_or("settings_failed")?;
    Ok(Saved { meta, changed: true })
}

/// How long ago, in words a program reads at once: `just now`, `3 minutes ago`, `5 hours ago`, `2 days ago` (a time in the future, which a clock set back gives, is `just now`).
pub fn ago(at: u64, now: u64) -> String {
    let secs = now.saturating_sub(at);
    let (n, unit) = match secs {
        0..=59 => return "just now".to_string(),
        60..=3_599 => (secs / 60, "minute"),
        3_600..=86_399 => (secs / 3_600, "hour"),
        _ => (secs / 86_400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// What a start note says of the note of its Bot (`M25-P28c-2`): that there is none yet, or its size and how long ago it was written.
pub fn words(meta: Option<Meta>, now: u64) -> String {
    match meta {
        None => "there is no note yet".to_string(),
        Some(m) => format!("the note is {} bytes, written {}", m.bytes, ago(m.at, now)),
    }
}

#[cfg(test)]
#[path = "bot_memory_tests.rs"]
mod tests;

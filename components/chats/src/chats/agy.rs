//! The conversations of `agy` (M23-P04b): the file `agy` keeps of the prompts typed in it, `~/.gemini/antigravity-cli/history.jsonl`, one JSON object per prompt with `display` (the text),
//! `timestamp` (milliseconds), `workspace` (the folder it ran in) and, for most lines, `conversationId`. The host reads it as it reads the records of the other providers: read-only, a
//! regular file of the person's own with no group or other permission bit, bounded, and a line that is not what it should be is skipped. A conversation is the lines of one id; the only
//! text of it that is kept is the first prompt's line, as its title.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use lico_os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{clean_title, norm_path, ChatItem};
use lico_core::wire::derive_auto_title;
use lico_util::shape::valid_provider_session;

/// The most bytes of the file that are read: the end of it (the newest prompts) when it is longer.
pub(super) const MAX_FILE: u64 = 8 * 1024 * 1024;
/// The longest line that is looked at, in bytes; a longer one is skipped.
pub(super) const MAX_LINE: usize = 16 * 1024;
/// How many conversations are listed: the newest.
pub(super) const MOST: usize = 200;
/// The longest folder kept, in bytes.
const MAX_FOLDER: usize = 1024;

const O_NOFOLLOW: i32 = 0o400_000;
const O_CLOEXEC: i32 = 0o2_000_000;

/// One conversation as the file tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Conversation {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) cwd: Option<String>,
    pub(super) updated: u64,
}

/// Where `agy` keeps its prompts, under the person's home.
pub(super) fn history_path(home: &Path) -> PathBuf {
    home.join(".gemini").join("antigravity-cli").join("history.jsonl")
}

/// The person's home from the environment of the host, when it is an absolute path.
pub(super) fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Whether a file may be read: a regular file of `me`'s own (a user id) with no group or other permission bit.
fn readable(meta: &std::fs::Metadata, me: u32) -> bool {
    meta.file_type().is_file() && meta.uid() == me && meta.permissions().mode() & 0o077 == 0
}

/// The file's text: the end of it when it is longer than `MAX_FILE` (a line cut at the start of what is read is no JSON object, so `load` skips it like any damaged line). Nothing when the
/// file is a link, a folder, someone else's or has a group or other permission bit.
fn read(path: &Path) -> Option<String> {
    let mut file = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_CLOEXEC).open(path).ok()?;
    let meta = file.metadata().ok()?;
    let me = if cfg!(windows) {
        if !lico_os::path_is_mine(path) { return None; }
        1000
    } else {
        std::fs::metadata("/proc/self").ok()?.uid()
    };
    if !readable(&meta, me) {
        return None;
    }
    let cut = meta.len() > MAX_FILE;
    if cut {
        file.seek(SeekFrom::Start(meta.len() - MAX_FILE)).ok()?;
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The time of a prompt in seconds: the file counts milliseconds, and a number that is plainly seconds is taken as it is.
fn seconds(timestamp: u64) -> u64 {
    if timestamp >= 100_000_000_000 {
        timestamp / 1000
    } else {
        timestamp
    }
}

/// A folder as a conversation keeps it: an absolute path without control characters, not longer than `MAX_FOLDER`, without a trailing slash.
fn folder(raw: &str) -> Option<String> {
    (lico_os::rooted(raw) && raw.len() <= MAX_FOLDER && !raw.chars().any(char::is_control)).then(|| norm_path(raw).to_string())
}

/// The conversations in `home`'s history of `agy`, newest first, at most `MOST`; empty when there is no file that may be read.
pub(super) fn load(home: &Path) -> Vec<Conversation> {
    let Some(text) = read(&history_path(home)) else { return Vec::new() };
    let mut found: HashMap<String, Conversation> = HashMap::new();
    for line in text.lines().filter(|l| !l.trim().is_empty() && l.len() <= MAX_LINE) {
        let Ok(Value::Object(entry)) = serde_json::from_str::<Value>(line) else { continue };
        let (Some(display), Some(timestamp), Some(id)) = (entry.get("display").and_then(Value::as_str), entry.get("timestamp").and_then(Value::as_u64), entry.get("conversationId").and_then(Value::as_str)) else { continue };
        if !valid_provider_session(id) {
            continue;
        }
        let slash = entry.get("type").and_then(Value::as_str) == Some("slash_command");
        let time = seconds(timestamp);
        let place = entry.get("workspace").and_then(Value::as_str).and_then(folder);
        let conversation = found.entry(id.to_string()).or_insert_with(|| Conversation { id: id.to_string(), title: String::new(), cwd: None, updated: 0 });
        if conversation.title.is_empty() && !slash {
            conversation.title = derive_auto_title(display).unwrap_or_default();
        }
        if time >= conversation.updated {
            conversation.updated = time;
            conversation.cwd = place.or_else(|| conversation.cwd.take()); // a last line with no usable folder keeps the folder an earlier one had
        }
    }
    let mut list: Vec<Conversation> = found.into_values().collect();
    list.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.id.cmp(&b.id)));
    list.truncate(MOST);
    list
}

/// A conversation as an item of the list: the provider `agy`, no account, no open session, the folder it ran in.
pub(super) fn item(c: Conversation) -> ChatItem {
    let title = clean_title(&c.title, "agy", &c.id);
    ChatItem { provider: "agy".into(), provider_session: c.id, account: None, account_label: None, ssh_host: None, cwd: c.cwd, global: false, title, updated_at: c.updated, open_session: None, open_state: None, file: None, turns: None, recorded: true, live: None, subagents: 0, deleted: false }
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/agy__tests.rs"]
mod tests;

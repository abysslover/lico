//! What the tests of this component, and of whoever reads a past conversation through it, build their records from: a line of each program's record as the program writes it, a record put in
//! a home, the folder that goes with a test, and the deadline of this thread. Small invented lines only; never a file of the owner's. Not in the production build (the feature `testing`).

use lico_os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::Found;

/// The deadline now kept for this thread (what a read here would be bound by), for the tests of whoever sets one.
pub fn until_now() -> Option<std::time::Instant> {
    crate::until::current()
}

/// The id of the conversation that the tests write.
pub const ID: &str = "0f3a9c52-1111-4222-8333-444455556666";

/// A line of Claude Code's record: `kind` is `user` or `assistant`, `content` is a string or the blocks of the message.
pub fn claude(kind: &str, version: &str, at: &str, content: Value) -> String {
    json!({"type": kind, "version": version, "timestamp": at, "cwd": "/work/proj", "message": {"role": kind, "content": content}}).to_string()
}

/// The first line of a Codex rollout, which names the version of the program.
pub fn meta(version: &str) -> String {
    json!({"timestamp": "2026-11-01T10:00:00Z", "type": "session_meta", "payload": {"id": ID, "cli_version": version, "cwd": "/work/proj", "originator": "codex-tui"}}).to_string()
}

/// A message of a Codex rollout: `role` is `user` or `assistant`, `kind` is `input_text` or `output_text`.
pub fn message(role: &str, kind: &str, text: &str, at: &str) -> String {
    json!({"timestamp": at, "type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}}).to_string()
}

/// An event of a Codex rollout (`user_message`, `agent_message`, `task_complete`, ...).
pub fn event(kind: &str, text: &str, at: &str) -> String {
    json!({"timestamp": at, "type": "event_msg", "payload": {"type": kind, "message": text}}).to_string()
}

/// A plain rule for a title: the first line that shows something and is of the person, with one blank between its words.
pub fn title(text: &str) -> Option<String> {
    text.lines().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).find(|line| !line.is_empty() && !lico_sayings::injected::not_a_title_line(line))
}

/// What a conversation says, as whose and what.
pub fn said(found: &Found) -> Vec<(bool, &str)> {
    found.said.iter().map(|s| (s.user, s.text.as_str())).collect()
}

/// A file with a private mode, under `dir`, made with the folders above it.
pub fn put(dir: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path
}

/// A folder under the temporary directory that goes with the test, removed when it is dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("lico-records-{tag}-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

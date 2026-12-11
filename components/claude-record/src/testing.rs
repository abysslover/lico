//! What a test of a reader of Claude's record needs and the tests of the host's transfer reuse: the lines of a record as the program writes them, and a record put in a home.
//! Never in the production build (the feature `testing`).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::READ_VERSIONS;

/// The id of a session in the tests.
pub const ID: &str = "0a1b2c3d-1111-4222-8333-444455556666";

pub fn user(text: &str, at: &str) -> Value {
    json!({"type": "user", "version": READ_VERSIONS[0], "timestamp": at, "sessionId": ID, "message": {"role": "user", "content": text}})
}

pub fn assistant(blocks: Value, at: &str) -> Value {
    json!({"type": "assistant", "version": READ_VERSIONS[0], "timestamp": at, "sessionId": ID, "message": {"role": "assistant", "content": blocks}})
}

pub fn results(blocks: Value, at: &str) -> Value {
    json!({"type": "user", "version": READ_VERSIONS[0], "timestamp": at, "sessionId": ID, "message": {"role": "user", "content": blocks}})
}

pub fn bytes(lines: &[Value]) -> Vec<u8> {
    lines.iter().map(|l| l.to_string() + "\n").collect::<String>().into_bytes()
}

pub const T1: &str = "2026-10-27T04:12:03.123Z";
pub const T2: &str = "2026-10-27T04:12:09.000Z";
pub const T3: &str = "2026-10-27T05:40:11.500Z";

/// A record file of the session `id` in the project folder `project` of `home`, one line for each value.
pub fn put(home: &Path, project: &str, id: &str, lines: &[Value]) -> PathBuf {
    let dir = home.join("projects").join(project);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{id}.jsonl"));
    std::fs::write(&path, bytes(lines)).unwrap();
    path
}

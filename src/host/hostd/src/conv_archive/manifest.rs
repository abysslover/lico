//! The manifest of the archive of conversations (`M25-P29`): an append-only file, one JSON object a line, that says what the archive holds. It holds names, sizes, times and hashes, never a word of
//! a conversation. The state of a path is its **last** line; a last line that was cut by a crash is not a line (it is skipped, and the file it spoke of is looked at again, never trusted).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde_json::{json, Value};

pub const NAME: &str = "manifest.jsonl";
/// The most a manifest is read as: a line cut at the start of what is read is no JSON object and is skipped like any torn line.
const MAX_READ: u64 = 512 << 20;

/// What the archive holds of one path of one agent.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub agent: String,
    /// `<label>/<path below the program's folder>`, always with `/`.
    pub path: String,
    /// The size of the archived file when the line was written, and the time of the source it was made from.
    pub size: u64,
    pub mtime_ns: i64,
    /// The hash of the first and of the last 64 KiB of the archived file (or all of it when it is shorter): how a longer source is known to be the same file grown.
    pub head: String,
    pub tail: String,
    /// The hash of the bytes this event wrote (`from` to `size`); for a whole copy that is the hash of the file.
    pub sha256: String,
    pub from: u64,
    /// `copied`, `appended`, `replaced`, `kept_prev`, `gone`.
    pub event: String,
    pub at: i64,
    pub dev: u64,
    pub ino: u64,
}

impl Entry {
    pub fn to_line(&self) -> String {
        json!({"agent": self.agent, "path": self.path, "size": self.size, "mtime_ns": self.mtime_ns, "head": self.head, "tail": self.tail, "sha256": self.sha256, "from": self.from,
               "event": self.event, "at": self.at, "dev": self.dev, "ino": self.ino})
        .to_string()
    }

    fn from_value(v: &Value) -> Option<Entry> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let num = |k: &str| v.get(k).and_then(Value::as_u64);
        Some(Entry {
            agent: text("agent")?,
            path: text("path")?,
            size: num("size")?,
            mtime_ns: v.get("mtime_ns").and_then(Value::as_i64)?,
            head: text("head")?,
            tail: text("tail")?,
            sha256: text("sha256")?,
            from: num("from")?,
            event: text("event")?,
            at: v.get("at").and_then(Value::as_i64)?,
            dev: num("dev")?,
            ino: num("ino")?,
        })
    }
}

/// The last line of every path: `(agent, path)` to its entry. A line that is not a whole entry is skipped. Nothing (an empty map) when there is no manifest yet.
pub fn load(dir: &Path) -> HashMap<(String, String), Entry> {
    let mut map = HashMap::new();
    let Ok(file) = std::fs::File::open(dir.join(NAME)) else { return map };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut text = Vec::new();
    let mut file = file;
    if len > MAX_READ {
        use std::io::Seek;
        if file.seek(std::io::SeekFrom::Start(len - MAX_READ)).is_err() {
            return map;
        }
    }
    if file.take(MAX_READ).read_to_end(&mut text).is_err() {
        return map;
    }
    for line in String::from_utf8_lossy(&text).lines() {
        if let Some(entry) = serde_json::from_str::<Value>(line).ok().as_ref().and_then(Entry::from_value) {
            map.insert((entry.agent.clone(), entry.path.clone()), entry);
        }
    }
    map
}

/// Whether the file exists and its last byte is not a newline.
fn ends_torn(path: &Path) -> bool {
    use std::io::{Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return false };
    let mut last = [0u8; 1];
    len > 0 && file.seek(SeekFrom::End(-1)).is_ok() && file.read_exact(&mut last).is_ok() && last[0] != b'\n'
}

/// Writes the lines (`0600`), flushed and synced before it returns: a line never promises a file that is not whole.
pub fn append(dir: &Path, entries: &[Entry]) -> std::io::Result<()> {
    let path = dir.join(NAME);
    let mut text = String::new();
    if ends_torn(&path) {
        text.push('\n'); // a line cut by a crash: the next one starts on its own line and does not join it
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&path)?;
    for entry in entries {
        text.push_str(&entry.to_line());
        text.push('\n');
    }
    file.write_all(text.as_bytes())?;
    file.flush()?;
    file.sync_all()
}

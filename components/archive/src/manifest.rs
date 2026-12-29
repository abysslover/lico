//! The manifest of the archive of conversations (`M25-P29`): an append-only file, one JSON object a line, that says what the archive holds. It holds names, sizes, times and hashes, never a word of
//! a conversation. The state of a path is its **last** line, and none after a line that says it was `moved`; a last line that was cut by a crash is not a line (it is skipped, and the file it spoke of is looked at again, never trusted).

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Read, Write};
use lico_os::unix::fs::OpenOptionsExt;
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
    /// `copied`, `appended`, `replaced`, `kept_prev`, `gone`, `seen` (it is there as it was: back after it was gone, or beside a store that was put in place), `moved` (nothing is at this path any more: the line before says under which name the copy stays).
    pub event: String,
    pub at: i64,
    /// Of the write-ahead log of an agy store: the store beside it was put in place after the program had removed this log, so the two are not of one time (`apply`). Not in the line itself: the order of the lines tells it.
    pub parted: bool,
    pub dev: u64,
    pub ino: u64,
}

impl Entry {
    pub fn to_line(&self) -> String {
        json!({"agent": self.agent, "path": self.path, "size": self.size, "mtime_ns": self.mtime_ns, "head": self.head, "tail": self.tail, "sha256": self.sha256, "from": self.from,
               "event": self.event, "at": self.at, "dev": self.dev, "ino": self.ino})
        .to_string()
    }

    pub fn from_line(line: &str) -> Option<Entry> {
        Entry::from_value(&serde_json::from_str(line).ok()?)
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
            parted: false,
            dev: num("dev")?,
            ino: num("ino")?,
        })
    }
}

/// What the archive holds, by agent and path.
#[derive(Debug, Default)]
pub struct State {
    held: HashMap<(String, String), Entry>,
    /// The logs whose store was put in place by a pass that says nothing of them, with `ends` as it was then: an earlier version did not say whether such a log was still there.
    unsaid: HashMap<(String, String), usize>,
    /// The passes that said that something is gone, which each does at its end, and the time of the last of them.
    ends: usize,
    end_at: i64,
}

impl std::ops::Deref for State {
    type Target = HashMap<(String, String), Entry>;

    fn deref(&self) -> &Self::Target {
        &self.held
    }
}

impl std::ops::DerefMut for State {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.held
    }
}

/// The path of the write-ahead log that belongs to an agy store.
pub fn log_of(agent: &str, path: &str) -> Option<String> {
    (agent == "agy" && path.ends_with(".db")).then(|| format!("{path}-wal"))
}

/// Whether the line says that bytes were put at the path: the two that do not say that the source went away or came back.
fn puts(entry: &Entry) -> bool {
    !matches!(entry.event.as_str(), "gone" | "seen")
}

/// Whether this line, which says that a log is gone, tells that its store was put in place without it. It does when it is of the pass that did that: earlier versions wrote the store first. A log that was
/// itself put in that second is not: it was there then. And it does when it is of a later pass and no line tells that the log was there in between (`unsaid`): the pass that put the store in place was ended
/// before it could say that the log is gone. That can be wrong, for a store that changed while its log did not looks the same; nothing is lost by it, because a log is only set aside.
fn gone_before_its_store(state: &State, log: &Entry, before: &Entry, unsaid: Option<usize>) -> bool {
    let store = log.path.strip_suffix("-wal").filter(|path| log_of(&log.agent, path).is_some()).and_then(|path| state.get(&(log.agent.clone(), path.to_string())));
    let with_it = |store: &Entry| before.at != log.at && puts(store) && store.at == log.at;
    let after_it = |store: &Entry| store.event != "gone" && unsaid.is_some_and(|ends| state.ends <= ends + 1); // (the one more is the pass of this line)
    log.event == "gone" && store.is_some_and(|store| with_it(store) || after_it(store))
}

/// Takes one line into the state, one that was read and one that was just written alike. Which of two came first is told by their order, never by which time is the later: a clock can be set back.
pub fn apply(state: &mut State, mut entry: Entry) {
    let key = (entry.agent.clone(), entry.path.clone());
    let unsaid = state.unsaid.remove(&key);
    if entry.event == "moved" {
        state.remove(&key);
        return;
    }
    if entry.event == "gone" && (state.ends == 0 || state.end_at != entry.at) {
        (state.ends, state.end_at) = (state.ends + 1, entry.at);
    }
    if puts(&entry) {
        entry.parted = false;
        if let Some(path) = log_of(&entry.agent, &entry.path) {
            let of_log = (entry.agent.clone(), path);
            if let Some(log) = state.held.get_mut(&of_log) {
                log.parted |= log.event == "gone";
                if log.event != "gone" && log.at != entry.at {
                    state.unsaid.insert(of_log, state.ends);
                }
            }
        }
    } else {
        entry.parted = state.get(&key).is_some_and(|before| before.parted || gone_before_its_store(state, &entry, before, unsaid));
    }
    state.insert(key, entry);
}

/// The last line of every path: `(agent, path)` to its entry (`apply`). A line that is not a whole entry is skipped. Nothing (an empty map) when there is no manifest yet.
pub fn load(dir: &Path) -> State {
    let mut map = State::default();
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
        if let Some(entry) = Entry::from_line(line) {
            apply(&mut map, entry);
        }
    }
    map
}

/// The paths that end in `.part` of which any line of the whole manifest speaks, as `<agent>/<path>`: such a file is a copy and no leftover. An error when it cannot be read: then nothing is known.
pub fn parts(dir: &Path) -> std::io::Result<HashSet<String>> {
    let file = match std::fs::File::open(dir.join(NAME)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashSet::new()),
        file => file?,
    };
    let mut named = HashSet::new();
    for line in std::io::BufReader::new(file).split(b'\n') {
        if let Some(entry) = serde_json::from_slice::<Value>(&line?).ok().as_ref().and_then(Entry::from_value).filter(|entry| entry.path.ends_with(".part")) {
            named.insert(format!("{}/{}", entry.agent, entry.path));
        }
    }
    Ok(named)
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

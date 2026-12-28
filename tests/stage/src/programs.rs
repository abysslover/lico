//! The stand-ins of Claude, Codex and agy as the programs of a host, and what they were given.

use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::{build, lines, repo, wait_until, Conn, Folder};

/// The stand-in this crate builds.
pub(crate) fn stand_in() -> PathBuf {
    static ONCE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    // beside the test program: `<target>/<profile>/deps/all-…` and `<target>/<profile>/lico-stand-in`
    ONCE.get_or_init(|| std::env::current_exe().unwrap().ancestors().skip(1).map(|p| p.join("lico-stand-in")).find(|p| p.exists()).expect("lico-stand-in is built with the tests")).clone()
}

/// Which programs a host is given.
pub struct Programs {
    args: Vec<OsString>,
}

impl Programs {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Programs {
        Programs { args: Vec::new() }
    }

    /// The stand-in of `kind` with its log in `<folder>/<kind>_received.txt`, and `more` arguments of its own.
    pub fn with(mut self, folder: &Folder, kind: &str, more: &[&str]) -> Programs {
        let mut give = |arg: OsString| {
            self.args.push(format!("--{kind}-arg").into());
            self.args.push(arg);
        };
        give(kind.into());
        give("--received".into());
        give(received(folder, kind).into());
        let fixture = match kind {
            "claude" => "claude_stream/turn_with_permission.json",
            "codex" => "codex_app_server/turn_with_approval.json",
            _ => "agy_acp/turn_with_permission.json",
        };
        give("--fixture".into());
        give(repo().join("tests/fixtures").join(fixture).into());
        more.iter().for_each(|arg| give(arg.into()));
        self.args.push(format!("--{kind}").into());
        self.args.push(stand_in().into());
        self
    }

    pub fn args(self, folder: &Folder) -> Vec<OsString> {
        let mut args = self.args;
        args.extend(["--cred-bin".into(), build().join("lico-cred").into(), "--cred-dir".into(), folder.join("credentials").into()]);
        args
    }
}

/// The arguments of a host whose Claude is the stand-in.
pub fn claude_args(folder: &Folder) -> Vec<OsString> {
    Programs::new().with(folder, "claude", &[]).args(folder)
}

/// The file in which the stand-in of `kind` writes what it was given.
pub fn received(folder: &Folder, kind: &str) -> PathBuf {
    folder.join(&format!("{kind}_received.txt"))
}

/// Its finished lines: a long one is half there for a moment and is no line yet.
fn finished(folder: &Folder, kind: &str) -> Vec<String> {
    let data = std::fs::read(received(folder, kind)).unwrap_or_default();
    let mut all: Vec<_> = data.split(|b| *b == b'\n').map(|line| String::from_utf8_lossy(line).into_owned()).collect();
    all.pop();
    all
}

/// Every message the stand-in of `kind` was sent.
pub fn sent(folder: &Folder, kind: &str) -> Vec<Value> {
    finished(folder, kind).iter().filter(|line| line.trim_start().starts_with('{')).map(|line| serde_json::from_str(line).expect("the host writes JSON")).collect()
}

/// The texts of the user messages Claude was sent.
pub fn said_by_the_person(folder: &Folder) -> Vec<String> {
    let text = |m: &Value| m["message"]["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect();
    sent(folder, "claude").iter().filter(|m| m["type"] == "user").map(text).collect()
}

/// A new session of `kind`: its id and its generation. `more` holds further fields of the request.
#[track_caller]
pub fn new_session(conn: &mut Conn, kind: &str, more: Value) -> (String, i64) {
    let mut request = json!({"op": "session.create", "kind": kind});
    for (name, value) in more.as_object().into_iter().flatten() {
        request[name] = value.clone();
    }
    let made = conn.ok(request);
    (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap())
}

/// Waits until the record of the session has `line`, and returns the record.
#[track_caller]
pub fn texts_of(log: &Path, session: &str, line: &str) -> Vec<String> {
    wait_until(|| lines(log, session).iter().any(|l| l == line));
    lines(log, session)
}

/// The arguments of every start of the program of `kind`, in their order.
pub fn argv(folder: &Folder, kind: &str) -> Vec<Vec<String>> {
    finished(folder, kind).iter().filter_map(|line| line.strip_prefix("ARGV ")).map(|list| serde_json::from_str(list).unwrap()).collect()
}

/// The folders the program of `kind` was started in.
pub fn folders_of(folder: &Folder, kind: &str) -> Vec<String> {
    finished(folder, kind).iter().filter_map(|line| line.strip_prefix("CWD ")).map(str::to_string).collect()
}

/// The parameters of every call of `method` the program of `kind` was sent (Codex and agy speak JSON-RPC).
pub fn calls(folder: &Folder, kind: &str, method: &str) -> Vec<Value> {
    sent(folder, kind).into_iter().filter(|m| m["method"] == method).map(|mut m| m["params"].take()).collect()
}

/// What the host answered to the requests of Claude, in their order.
pub fn decided(folder: &Folder) -> Vec<Value> {
    sent(folder, "claude").into_iter().filter(|m| m["type"] == "control_response").map(|mut m| m["response"]["response"].take()).collect()
}

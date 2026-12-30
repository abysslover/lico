//! What a program says it offers when no live session of it can say so (`M25-P14e`).
//!
//! A live session asks its own program and keeps the answer in `offered` (Claude's `initialize`, Codex's `model/list`). A session that is not connected has no program to ask: a Codex
//! session that was closed, a Claude session that is resumed later; and the help text of Claude names three aliases and no Haiku. So the host asks the program for itself, once: it starts
//! it in a private empty home with nothing of the person's (no account, no settings, no environment but the path and the language), asks the one question and stops it. The answer is
//! kept for six hours, and what a live session says later replaces it. A program that does not answer (missing, slow, a refusal) is remembered as a failure for twenty seconds, so a
//! window that is opened again does not start the program at every click.
//!
//! What comes back is cleaned and capped by `offered` like any other text, and at most one megabyte of it is read. A caller holds no session lock: it may wait a few seconds.

use serde_json::{json, Value};
use lico_os::Bare as _;
use std::io::{BufRead, BufReader, Read, Write};
use lico_os::unix::fs::DirBuilderExt;
use lico_os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use lico_offered::{self as offered, Model};

/// How long a kept answer is believed: a program is replaced now and then, and a new model is then offered.
const FRESH: Duration = Duration::from_secs(6 * 3600);
/// How long a failure is remembered.
const RETRY: Duration = Duration::from_secs(20);
/// How long the host waits for the program (it answers in under a second; the window waits five for the host, and the help text of Claude is given three).
const WAIT: Duration = Duration::from_secs(3);
const READ_LIMIT: u64 = 1 << 20;
const TICKET: &str = "lico-probe-1";

extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

enum Kept {
    Said(Instant, Vec<Model>),
    Failed(Instant),
}

impl Kept {
    /// Is the answer still believed at this age: six hours for what a program said, twenty seconds for a failure.
    fn believed(&self, age: Duration) -> bool {
        age < match self {
            Kept::Said(..) => FRESH,
            Kept::Failed(_) => RETRY,
        }
    }
}

/// The last answer of each provider, and for each the one place where a question is asked at a time (a second caller waits, then finds the answer kept).
pub struct Cache {
    kept: Mutex<Vec<(&'static str, Kept)>>,
    asking: [Mutex<()>; PROGRAMS.len()],
}

pub static CACHE: Cache = Cache::new();

const PROGRAMS: [&str; 2] = ["claude", "codex"];

fn key(provider: &str) -> Option<&'static str> {
    PROGRAMS.into_iter().find(|k| *k == provider)
}

impl Cache {
    pub const fn new() -> Cache {
        Cache { kept: Mutex::new(Vec::new()), asking: [Mutex::new(()), Mutex::new(())] }
    }

    fn put(&self, key: &'static str, kept: Kept) {
        let mut all = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|(k, _)| *k != key);
        all.push((key, kept));
    }

    /// What a live session of the provider said: kept for the sessions that cannot say it.
    pub fn remember(&self, provider: &str, models: &[Model]) {
        if let (Some(key), false) = (key(provider), models.is_empty()) {
            self.put(key, Kept::Said(Instant::now(), models.to_vec()));
        }
    }

    /// The kept answer: its models; an empty list while a failure is remembered; None when nothing is kept or it is too old.
    fn lookup(&self, key: &str) -> Option<Vec<Model>> {
        let all = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let kept = &all.iter().find(|(k, _)| *k == key)?.1;
        match kept {
            Kept::Said(at, models) if kept.believed(at.elapsed()) => Some(models.clone()),
            Kept::Failed(at) if kept.believed(at.elapsed()) => Some(Vec::new()),
            _ => None,
        }
    }

    /// The models of the provider: the kept ones, or what `ask` says (called at most once at a time); empty when the program has not said.
    pub fn models(&self, provider: &str, ask: impl FnOnce() -> Vec<Model>) -> Vec<Model> {
        let Some(key) = key(provider) else { return Vec::new() };
        if let Some(known) = self.lookup(key) {
            return known;
        }
        let place = PROGRAMS.iter().position(|k| *k == key).unwrap_or(0);
        let _alone = self.asking[place].lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = self.lookup(key) {
            return known; // another caller asked while this one waited
        }
        let found = ask();
        self.put(key, if found.is_empty() { Kept::Failed(Instant::now()) } else { Kept::Said(Instant::now(), found.clone()) });
        found
    }
}

/// The models of the provider for a session that has none of its own (`program` and `args` are the host's configured command for it).
pub fn models(provider: &str, program: &Path, args: &[String]) -> Vec<Model> {
    CACHE.models(provider, || ask(provider, program, &program_args(args), WAIT))
}

/// The arguments the host is set up with, less `--lico-mcp`: the marker of a double that is given the tool connection, which no program is asked to take.
fn program_args(args: &[String]) -> Vec<String> {
    args.iter().filter(|a| *a != "--lico-mcp").cloned().collect()
}

fn ask(provider: &str, program: &Path, args: &[String], wait: Duration) -> Vec<Model> {
    let base = lico_os::real_path(std::env::temp_dir()).unwrap_or_else(|_| std::env::temp_dir());
    let home = base.join(format!("lico-offered-{}", lico_util::random::random_hex(8)));
    let found = in_home(&home, provider, program, args, wait);
    let _ = std::fs::remove_dir_all(&home);
    found
}

fn in_home(home: &Path, provider: &str, program: &Path, args: &[String], wait: Duration) -> Vec<Model> {
    if std::fs::DirBuilder::new().mode(0o700).recursive(true).create(home.join(".codex")).is_err() {
        return Vec::new();
    }
    let mut command = Command::new(lico_os::resolve_program(program));
    command.args(args);
    if provider == "claude" {
        command.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--permission-mode", "default", "--setting-sources", "user"]);
    }
    command.current_dir(home).env_bare().env_home(home).env("CODEX_HOME", home.join(".codex"));
    for name in ["PATH", "LANG"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    // its own process group, so that the stop reaches a wrapper's helpers too; it is not a provider of a session (it lives for less than the wait), and it ends by itself when the host dies (its input closes)
    let Ok(mut child) = command.process_group(0).spawn() else { return Vec::new() };
    let found = converse(provider, &mut child, wait);
    unsafe { kill(-(child.id() as i32), 9) }; // its own group: a wrapper's helpers go with it
    let _ = child.wait();
    found
}

/// The JSON lines the program prints, from a thread that reads at most `READ_LIMIT` bytes; the receiver is dropped when the talk is over.
fn lines(child: &mut Child) -> Option<mpsc::Receiver<Value>> {
    let stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout.take(READ_LIMIT)).lines().map_while(Result::ok) {
            if let Ok(value) = serde_json::from_str::<Value>(&line) {
                if tx.send(value).is_err() {
                    return;
                }
            }
        }
    });
    Some(rx)
}

/// The first message that `wanted` accepts, within `end`; None when the program is silent or has gone.
fn reply(rx: &mpsc::Receiver<Value>, end: Instant, wanted: impl Fn(&Value) -> bool) -> Option<Value> {
    loop {
        let message = rx.recv_timeout(end.checked_duration_since(Instant::now())?).ok()?;
        if wanted(&message) {
            return Some(message);
        }
    }
}

fn converse(provider: &str, child: &mut Child, wait: Duration) -> Vec<Model> {
    let (Some(mut stdin), Some(rx)) = (child.stdin.take(), lines(child)) else { return Vec::new() };
    let mut say = |message: Value| writeln!(stdin, "{message}").and_then(|_| stdin.flush()).is_ok();
    let end = Instant::now() + wait;
    if provider == "claude" {
        let sent = say(json!({"type": "control_request", "request_id": TICKET, "request": {"subtype": "initialize"}}));
        let answer = sent.then(|| reply(&rx, end, |m| m["type"] == "control_response" && m["response"]["request_id"] == TICKET)).flatten();
        return answer.filter(|a| a["response"]["subtype"] == "success").map(|a| offered::from_claude_init(&a["response"]["response"])).unwrap_or_default();
    }
    let init = json!({"clientInfo": {"name": "lico", "title": "Lico", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {}});
    if !say(json!({"id": 1, "method": "initialize", "params": init})) || reply(&rx, end, |m| m["id"] == 1 && m.get("method").is_none()).is_none() {
        return Vec::new();
    }
    let sent = say(json!({"method": "initialized"})) && say(json!({"id": 2, "method": "model/list", "params": {"limit": offered::MAX_MODELS}}));
    let answer = sent.then(|| reply(&rx, end, |m| m["id"] == 2 && m.get("method").is_none())).flatten();
    answer.filter(|a| a.get("error").is_none()).map(|a| offered::from_codex(a.get("result").unwrap_or(&Value::Null))).unwrap_or_default()
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/offered_probe/tests.rs"]
mod tests;

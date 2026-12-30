//! Small helpers shared between the `stage_fast` and `stage_talks` integration test targets.

use lico_stage::{build, Folder, Host};
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

fn fnv_raw(path: &Path) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in std::fs::read(path).unwrap() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn fnv(path: &Path) -> String {
    format!("{:016x}", fnv_raw(path))
}

fn older_hash() -> String {
    static ONCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let h = fnv_raw(&build().join("lico"));
        format!("{:016x}", (h ^ 0).wrapping_mul(0x0000_0100_0000_01b3))
    })
    .clone()
}

pub fn older_build(folder: &Folder) -> PathBuf {
    let dir = folder.folder("older");
    let out = dir.join("lico");
    lico_testkit::copied(&build().join("lico"), &out);
    lico_testkit::copied(&build().join("lico-synth-agent"), &dir.join("lico-synth-agent"));
    std::fs::OpenOptions::new().append(true).open(&out).unwrap().write_all(&[0]).unwrap();
    out
}

/// Same as `older_build`, returning its FNV-1a hash derived once from the built `lico` binary plus the appended zero byte.
pub fn older_build_with_hash(folder: &Folder) -> (PathBuf, String) {
    (older_build(folder), older_hash())
}

pub fn try_status_within(socket: &Path, timeout: Duration) -> Option<Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.write_all(b"{\"op\":\"status\"}\n").ok()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).ok()?;
    let v: Value = serde_json::from_str(&line).ok()?;
    (v["ok"] == 1).then_some(v)
}

pub fn try_status(socket: &Path) -> Option<Value> {
    try_status_within(socket, Duration::from_secs(10))
}

/// The program as a script runs it: nothing of this machine's environment, no host and no display that it could find, and nobody at a terminal.
pub fn alone(args: &[&str]) -> Command {
    let mut command = Command::new(build().join("lico"));
    command.env_clear().env("PATH", "/usr/bin:/bin").env("LANG", "C.UTF-8").env("HOME", "/CANARY-no-home");
    // the fault a run is told to have is one of the command too
    command.envs(std::env::var_os("LICO_FAULT").map(|named| ("LICO_FAULT", named)));
    command.args(args).stdin(Stdio::null());
    command
}

/// How a command ended, what it printed, and what it said on the side.
#[track_caller]
pub fn ended(command: &mut Command) -> (i32, String, String) {
    let done = lico_stage::proc::run(command, Duration::from_secs(30));
    (done.status.code().unwrap(), String::from_utf8(done.stdout).unwrap(), String::from_utf8(done.stderr).unwrap())
}

/// What a `lico` CLI command against `host` in `at` printed as JSON.
#[track_caller]
pub fn board_ok(host: &Host, at: &Path, args: &[&str]) -> Value {
    let mut command = alone(&["--socket", host.socket.to_str().unwrap()]);
    command.args(args).current_dir(at);
    let (end, printed, said) = ended(&mut command);
    assert_eq!(end, 0, "{args:?}: {printed}{said}");
    serde_json::from_str(&printed).unwrap()
}

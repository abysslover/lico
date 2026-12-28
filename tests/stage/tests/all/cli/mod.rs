//! The commands of `lico` at a terminal and in a script, and how a test runs one.

mod terminal_cli;

use lico_stage::{build, host, http, Folder, Host, Start};
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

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

/// The command against a host, in the folder `at`.
pub fn command(host: &Host, at: &Path, args: &[&str]) -> Command {
    let mut command = alone(&["--socket", host.socket.to_str().unwrap()]);
    command.args(args).current_dir(at);
    command
}

#[track_caller]
pub fn ran(host: &Host, at: &Path, args: &[&str]) -> (i32, String, String) {
    ended(&mut command(host, at, args))
}

/// What a command that is taken printed.
#[track_caller]
pub fn ok(host: &Host, at: &Path, args: &[&str]) -> Value {
    let (end, printed, said) = ran(host, at, args);
    assert_eq!(end, 0, "{args:?}: {printed}{said}");
    serde_json::from_str(&printed).unwrap()
}

/// The word a command is refused with by the host.
#[track_caller]
pub fn refused(host: &Host, at: &Path, args: &[&str]) -> String {
    let (end, printed, said) = ran(host, at, args);
    assert_eq!(end, 2, "{args:?}: {printed}{said}");
    serde_json::from_str::<Value>(&printed).unwrap()["error"].as_str().unwrap().into()
}

/// A host whose HTTP door is open, and the token of it.
pub fn with_a_door(folder: &Folder) -> (Host, String) {
    with_a_door_and(folder, Start { retain: 1000, ..Start::default() })
}

#[track_caller]
pub fn with_a_door_and(folder: &Folder, start: Start) -> (Host, String) {
    let token = folder.join("http.token");
    let host = host(folder, start.args(["--http-port", "auto", "--http-token-file"]).arg(&token));
    let token = std::fs::read_to_string(token).unwrap().trim().to_string();
    (host, token)
}

/// Each of the requests is one the host lists as taken over the socket alone, and its HTTP door refuses it.
#[track_caller]
pub fn only_over_the_socket(host: &Host, token: &str, requests: impl IntoIterator<Item = Value>) {
    let takes = host.conn().ok(json!({"op": "capabilities"}));
    let has = |list: &str, op: &str| takes[list].as_array().unwrap().iter().any(|o| o == op);
    for request in requests {
        let op = request["op"].as_str().unwrap().to_string();
        assert!(has("ops", &op) && has("socket_only_ops", &op), "{op}");
        let (status, answer) = http::api(host.http_port.unwrap(), token, "POST", "/v1", Some(request));
        assert!(status == 400 && answer["ok"] != 1 && answer["error"] == "bad_request", "{op}: {status} {answer}");
    }
}

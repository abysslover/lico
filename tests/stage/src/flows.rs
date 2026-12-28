//! What many tests of sessions begin with: the three stand-ins in one host, a session that has had a turn, a project folder.

use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{host, lines, new_session, wait_until, wait_upto, Conn, Folder, Host, Programs, Start};

/// The programs of a host with the stand-ins of Claude, Codex and agy; `reads` is what they do with a file they are told to read (`yes` or `no`).
pub fn three_programs(folder: &Folder, reads: &str) -> Vec<std::ffi::OsString> {
    let more = ["--reads", reads];
    ["claude", "codex", "agy"].into_iter().fold(Programs::new(), |programs, kind| programs.with(folder, kind, &more)).args(folder)
}

/// A host with the three.
#[track_caller]
pub fn host_of_three(folder: &Folder, reads: &str) -> Host {
    host(folder, Start::default().args(three_programs(folder, reads)))
}

/// A folder `work/NAME` of `at` that is a project: it has a `.git`.
#[track_caller]
pub fn project(at: &Path, name: &str) -> PathBuf {
    let work = at.join("work").join(name);
    std::fs::create_dir_all(work.join(".git")).unwrap_or_else(|cause| panic!("{}: {cause}", work.display()));
    work
}

/// The person says `text` to a session.
#[track_caller]
pub fn says(conn: &mut Conn, session: &str, generation: i64, text: &str) {
    let name: String = text.chars().take(40).map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    conn.ok(json!({"op": "input", "session": session, "generation": generation, "request_id": format!("r-{name}"), "text": text}));
}

/// A session of `kind` in `folder` that has had one turn (`fix the build`).
#[track_caller]
pub fn session_with_a_turn(conn: &mut Conn, log: &Path, folder: &Path, kind: &str, name: &str) -> (String, i64) {
    let (session, generation) = new_session(conn, kind, json!({"cwd": folder, "name": name}));
    says(conn, &session, generation, "fix the build");
    wait_until(|| lines(log, &session).iter().any(|line| line.contains("echo: fix the build")));
    (session, generation)
}

/// The turn a session is in is over: it is idle and its record has grown past `seq`.
#[track_caller]
pub fn idle_after(conn: &mut Conn, session: &str, seq: i64) {
    wait_until(|| {
        let now = conn.session(session);
        now["activity"] == "idle" && now["seq"].as_i64() > Some(seq)
    });
}

/// The lines a host wrote into the record of a new session once it had seen whether the program read what it goes on from (`[continued …`).
#[track_caller]
pub fn verdict(log: &Path, session: &str) -> Vec<String> {
    wait_upto(Duration::from_secs(20), || Some(lines(log, session).into_iter().filter(|line| line.starts_with("[continued ")).collect::<Vec<_>>()).filter(|all| !all.is_empty()))
}

/// Purges every session of a host, so that the next step of a test begins with an empty one.
pub fn end_all(conn: &mut Conn) {
    for session in conn.call(json!({"op": "status"}))["sessions"].as_array().unwrap() {
        conn.call(json!({"op": "session.purge", "session": session["session"], "generation": session["generation"]}));
    }
}

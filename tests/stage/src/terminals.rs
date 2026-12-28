//! Terminals of a host that a client opens over the socket, with a program the test writes.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::{Conn, Folder};

/// A program of the shell with the name `name` in the folder of the test.
pub fn script(folder: &Folder, name: &str, body: &str) -> PathBuf {
    let path = folder.join(name);
    lico_testkit::stand_in(&path, &format!("#!/bin/sh\n{body}\n"));
    path
}

/// The id of a new terminal in which `program` runs.
#[track_caller]
pub fn terminal(conn: &mut Conn, program: &Path, cwd: &Path) -> String {
    conn.ok(json!({"op": "terminal.open", "shell": program, "cwd": cwd}))["tab"].as_str().unwrap().to_string()
}

/// The rows of its screen, each with the blanks a program wrote.
#[track_caller]
pub fn rows(conn: &mut Conn, tab: &str) -> Vec<String> {
    let run = |run: &Value| run[0].as_str().unwrap().to_string();
    conn.ok(json!({"op": "terminal.watch", "tab": tab, "seq": 0}))["lines"].as_array().unwrap().iter().map(|row| row.as_array().unwrap().iter().map(run).collect()).collect()
}

/// What a command prints for a person at a terminal who types `text`.
#[track_caller]
pub fn typed(mut command: std::process::Command, text: &str) -> std::process::Output {
    use std::io::Write;
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::process::Stdio;
    let (mut person, mut terminal) = (0, 0);
    // SAFETY: both descriptors are new and each gets one owner.
    let (person, terminal) = unsafe {
        let made = libc::openpty(&mut person, &mut terminal, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        assert_eq!(made, 0, "{}", std::io::Error::last_os_error());
        (OwnedFd::from_raw_fd(person), OwnedFd::from_raw_fd(terminal))
    };
    let child = command.stdin(terminal).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    drop(command); // it holds the terminal too
    let mut person = std::fs::File::from(person);
    person.write_all(text.as_bytes()).unwrap();
    crate::proc::finished(child, crate::COMMAND)
}

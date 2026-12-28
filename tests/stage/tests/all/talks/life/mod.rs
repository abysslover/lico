//! The life of a session: its start and its end, what a crash leaves, and a conversation handed to another session.

mod conversation;
mod follow;
mod held;
mod lifecycle;
mod outlived;
mod recovery;
mod refused;
mod workspace_restore;

use lico_stage::Proc;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// How long the host may take to notice another program or what it writes: it looks at the open files of every process, which takes longer on a busy machine.
pub const NOTICED: Duration = Duration::from_secs(30);

#[track_caller]
pub fn noticed(mut check: impl FnMut() -> bool) {
    lico_stage::wait_upto(NOTICED, || check().then_some(()));
}

/// Another program with a conversation on its command line, as Claude in a terminal has it. It waits until it is killed.
#[track_caller]
pub fn names_it(id: &str) -> Proc {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "read x", "--resume", id]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    Proc::start(command)
}

/// Another program (`sleep`) that keeps a file open, as Codex and agy in a terminal keep the record of their conversation.
#[track_caller]
pub fn keeps_open(file: &Path) -> Proc {
    let mut command = Command::new("sleep");
    command.arg("120").stdin(std::fs::File::open(file).unwrap()).stdout(Stdio::null()).stderr(Stdio::null());
    Proc::start(command)
}

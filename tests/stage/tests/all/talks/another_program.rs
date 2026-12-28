//! A program of the person that Lico did not start: a script named `claude` that only waits. The host finds it in the list of processes as it finds the real one.

use lico_stage::{proc, Folder, Proc};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

/// It and what it started end with this value, and it ends with the test process too.
pub struct FakeClaude(Proc);

impl FakeClaude {
    pub fn pid(&self) -> u32 {
        self.0 .0.id()
    }

    pub fn kill(&mut self) {
        if self.0.runs() {
            proc::signal(-self.0.pid(), libc::SIGKILL);
        }
        self.0.kill();
    }
}

impl Drop for FakeClaude {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Starts it in `cwd` with `args`.
#[track_caller]
pub fn fake_claude(folder: &Folder, cwd: &Path, args: &[&str]) -> FakeClaude {
    fake_claude_with(folder, cwd, args, |_| {})
}

/// The same; `more` changes the command before it starts.
#[track_caller]
pub fn fake_claude_with(folder: &Folder, cwd: &Path, args: &[&str], more: impl FnOnce(&mut Command)) -> FakeClaude {
    let program = folder.folder("fakebin").join("claude");
    if !program.exists() {
        lico_testkit::stand_in(&program, "#!/bin/sh\ni=0\nwhile [ $i -lt 600 ]; do sleep 1; i=$((i+1)); done\n");
    }
    let mut command = Command::new(&program);
    command.args(args).current_dir(cwd);
    more(&mut command);
    // a group of its own, so that the `sleep` of the script ends with it
    command.process_group(0);
    FakeClaude(Proc::start(command))
}

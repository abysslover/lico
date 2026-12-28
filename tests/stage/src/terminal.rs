//! A terminal a test holds: what a program writes when a person starts it there.

use std::fs::File;
use std::io::Read;
use std::os::fd::{FromRawFd, OwnedFd};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use crate::proc::Proc;

/// A program that was started on a terminal of its own. It is killed when the value is dropped.
pub struct OnTerminal {
    pub proc: Proc,
    here: File,
}

impl OnTerminal {
    #[track_caller]
    pub fn start(mut command: Command) -> OnTerminal {
        let (mut here, mut there) = (0, 0);
        // SAFETY: both numbers are written by the call, and each is owned once from here on.
        let (here, there) = unsafe {
            let made = libc::openpty(&mut here, &mut there, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            assert_eq!(made, 0, "no terminal: {}", std::io::Error::last_os_error());
            libc::fcntl(here, libc::F_SETFD, libc::FD_CLOEXEC);
            (File::from_raw_fd(here), OwnedFd::from_raw_fd(there))
        };
        command.stdin(Stdio::from(there.try_clone().unwrap())).stdout(Stdio::from(there.try_clone().unwrap())).stderr(Stdio::from(there));
        OnTerminal { proc: Proc::start(command), here }
    }

    /// What it writes next.
    #[track_caller]
    pub fn reads(&mut self) -> String {
        let mut bytes = [0; 65536];
        let count = self.here.read(&mut bytes).expect("the terminal is open");
        String::from_utf8_lossy(&bytes[..count]).into_owned()
    }
}

/// Runs a program on a terminal until it ends, and returns how it ended and what it wrote (at most what a terminal holds).
#[track_caller]
pub fn on_a_terminal(command: Command) -> (ExitStatus, String) {
    let said = format!("{command:?}");
    let mut run = OnTerminal::start(command);
    let ended = run.proc.ends_within(Duration::from_secs(30)).unwrap_or_else(|| panic!("{said} did not end"));
    let text = run.reads();
    (ended, text)
}

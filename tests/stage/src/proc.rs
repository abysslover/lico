//! Processes of a test: they end with it, also when it fails or is killed.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

/// A process that is killed when its value is dropped.
pub struct Proc(pub Child);

impl Proc {
    #[track_caller]
    pub fn start(command: Command) -> Proc {
        Proc(spawn(command))
    }

    pub fn pid(&self) -> i32 {
        self.0.id() as i32
    }

    pub fn runs(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }

    pub fn kill(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }

    /// Its end, when it comes within `upto`.
    pub fn ends_within(&mut self, upto: Duration) -> Option<ExitStatus> {
        let end = Instant::now() + upto;
        loop {
            if let Ok(Some(status)) = self.0.try_wait() {
                return Some(status);
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        self.kill();
    }
}

pub fn signal(pid: i32, which: i32) {
    // SAFETY: a plain system call.
    unsafe { libc::kill(pid, which) };
}

/// Whether a process is gone; one that only waits to be collected is.
pub fn ended(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat.rsplit(") ").next().is_some_and(|rest| rest.starts_with(['Z', 'X'])),
        Err(_) => true,
    }
}

/// A process and all that came from it, itself first.
pub fn tree(pid: i32) -> Vec<i32> {
    let mut parents = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(child) = entry.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
        if let Some(parent) = stat.rsplit(") ").next().and_then(|rest| rest.split(' ').nth(1)).and_then(|p| p.parse::<i32>().ok()) {
            parents.push((child, parent));
        }
    }
    let mut all = vec![pid];
    let mut at = 0;
    while at < all.len() {
        let parent = all[at];
        all.extend(parents.iter().filter(|(_, of)| *of == parent).map(|(child, _)| *child));
        at += 1;
    }
    all
}

/// The environment of a process.
pub fn environ(pid: i32) -> std::collections::BTreeMap<String, String> {
    let data = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    data.split(|b| *b == 0).filter_map(|item| String::from_utf8_lossy(item).split_once('=').map(|(name, value)| (name.to_string(), value.to_string()))).collect()
}

/// Whether a program is on this machine.
pub fn has(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|folder| Path::new(&folder).join(program).is_file()))
}

/// Starts a program that goes when the test process goes, also when that one is killed.
#[track_caller]
pub fn spawn(mut command: Command) -> Child {
    use std::sync::{mpsc, Mutex, OnceLock};
    type Job = (Command, mpsc::Sender<std::io::Result<Child>>);
    // the signal of `PR_SET_PDEATHSIG` comes when the *thread* that started the child ends, so one thread that lasts starts them all
    static STARTER: OnceLock<Mutex<mpsc::Sender<Job>>> = OnceLock::new();
    let starter = STARTER.get_or_init(|| {
        let (give, take) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for (mut command, back) in take {
                let _ = back.send(command.spawn());
            }
        });
        Mutex::new(give)
    });
    // SAFETY: the call is allowed between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    let said = format!("{command:?}");
    let (back, got) = mpsc::channel();
    starter.lock().unwrap_or_else(|p| p.into_inner()).send((command, back)).unwrap();
    got.recv().unwrap().unwrap_or_else(|cause| panic!("{said}: {cause}"))
}

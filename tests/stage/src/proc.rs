//! Processes of a test: they end with it, also when it fails or is killed.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc;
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

/// The end of a command and what it wrote, both within `upto`: one that hangs is killed and the test ends here. Pipes the caller did not ask for stay empty.
#[track_caller]
pub fn finished(child: Child, upto: Duration) -> Output {
    let mut child = Proc(child);
    let end = Instant::now() + upto;
    let (out, err) = (reader(child.0.stdout.take()), reader(child.0.stderr.take()));
    let left = || end.saturating_duration_since(Instant::now());
    let Some(status) = child.ends_within(upto) else {
        child.kill();
        let said = [out, err].map(|pipe| String::from_utf8_lossy(&pipe.recv_timeout(Duration::from_millis(200)).unwrap_or_default()).into_owned());
        panic!("the command did not end in {upto:?}; it wrote {said:?}");
    };
    // whoever it started may hold its pipes open
    let [stdout, stderr] = [out, err].map(|pipe| pipe.recv_timeout(left().max(Duration::from_millis(200))).unwrap_or_else(|_| panic!("the command ended and its output stayed open for {upto:?}")));
    Output { status, stdout, stderr }
}

/// The same for a command that is yet to be started. Its input is what the caller set.
#[track_caller]
pub fn run(command: &mut Command, upto: Duration) -> Output {
    finished(command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap_or_else(|cause| panic!("{command:?}: {cause}")), upto)
}

fn reader(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut all);
        }
        let _ = tell.send(all);
    });
    told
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

/// The processes that were started with this in their environment; one that has ended has none.
pub fn with_env(name: &str, value: &str) -> Vec<i32> {
    let line = format!("{name}={value}");
    let pids = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|entry| entry.file_name().to_str()?.parse::<i32>().ok());
    pids.filter(|pid| std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|env| env.split(|b| *b == 0).any(|one| one == line.as_bytes()))).collect()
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

//! The built program as a host in the folder of a test.

use serde_json::Value;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use crate::{build, Conn, Folder};

/// What a host is started with. The defaults are the ones of a test of sessions: no synthetic session, no history.
pub struct Start {
    pub sessions: u32,
    pub producing: u32,
    pub rate: u32,
    pub history: u32,
    pub retain: u32,
    /// `false`: the host is not told `retain` and takes its own default.
    pub says_retain: bool,
    pub args: Vec<OsString>,
    /// `None` takes the variable away.
    pub env: Vec<(String, Option<OsString>)>,
}

impl Default for Start {
    fn default() -> Start {
        Start { sessions: 0, producing: 0, rate: 100, history: 0, retain: 100_000, says_retain: true, args: Vec::new(), env: Vec::new() }
    }
}

impl Start {
    pub fn arg(mut self, arg: impl Into<OsString>) -> Start {
        self.args.push(arg.into());
        self
    }

    pub fn args<A: Into<OsString>>(mut self, args: impl IntoIterator<Item = A>) -> Start {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn env(mut self, name: &str, value: impl Into<OsString>) -> Start {
        self.env.push((name.into(), Some(value.into())));
        self
    }
}

pub struct Host {
    pub socket: PathBuf,
    pub log: PathBuf,
    pub errors: PathBuf,
    pub pid: i32,
    /// The synthetic sessions it began with.
    pub sessions: Vec<String>,
    /// The loopback port it took, when it was asked for one.
    pub http_port: Option<u16>,
    child: Child,
}

/// Half of 16 GiB is free: a host under test never takes the memory of the machine the tests run on for its own (a low one is said in the window).
fn memory_file(directory: &Path) -> PathBuf {
    let path = directory.join("meminfo");
    std::fs::write(&path, format!("MemTotal:       {} kB\nMemAvailable:   {} kB\n", 16 << 20, 8 << 20)).unwrap();
    path
}

/// Starts the host. Its umask is the one most people have, whatever the one of the shell is: under 077 a folder it made too open would come out private all the same, and no test of its mode could fail.
#[track_caller]
pub fn host(folder: &Folder, start: Start) -> Host {
    let directory = folder.path();
    let (socket, log, errors) = (directory.join("host.sock"), directory.join("log"), directory.join("host.err"));
    let mut command = Command::new(build().join("lico-host"));
    command.arg("--socket").arg(&socket);
    for (name, value) in [("--sessions", start.sessions), ("--producing", start.producing), ("--rate", start.rate), ("--history", start.history)] {
        command.arg(name).arg(value.to_string());
    }
    if start.says_retain {
        command.arg("--retain").arg(start.retain.to_string());
    }
    command.arg("--log-dir").arg(&log).arg("--agent").arg(build().join("lico-synth-agent")).args(&start.args);
    // the real homes of the three programs are never seen
    command.env("HOME", directory.join("home")).env("LICO_MEMINFO", memory_file(directory)).env("LICO_NOTIFY_BIN", "").env_remove("CLAUDE_CONFIG_DIR").env_remove("CODEX_HOME");
    for (name, value) in &start.env {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let said = std::fs::OpenOptions::new().create(true).append(true).open(&errors).unwrap();
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(said);
    // SAFETY: both calls are allowed between fork and exec. The host goes with the test process, also when that one is killed.
    unsafe {
        command.pre_exec(|| {
            libc::umask(0o022);
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    let mut child = on_the_starter(command);
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let ready: Value = serde_json::from_str(&line).unwrap_or_else(|_| {
        let _ = child.wait();
        panic!("the host did not start: {line:?}\n{}", std::fs::read_to_string(&errors).unwrap_or_default())
    });
    Host {
        socket,
        log,
        errors,
        pid: ready["pid"].as_i64().unwrap() as i32,
        sessions: ready["sessions"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect(),
        http_port: ready["http_port"].as_u64().map(|p| p as u16),
        child,
    }
}

/// The signal of `PR_SET_PDEATHSIG` comes when the **thread** that started the child ends, so one thread that lasts starts them all.
fn on_the_starter(command: Command) -> Child {
    use std::sync::{mpsc, Mutex, OnceLock};
    type Job = (Command, mpsc::Sender<std::io::Result<Child>>);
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
    let (back, got) = mpsc::channel();
    starter.lock().unwrap_or_else(|p| p.into_inner()).send((command, back)).unwrap();
    got.recv().unwrap().expect("the host starts")
}

impl Host {
    #[track_caller]
    pub fn conn(&self) -> Conn {
        Conn::new(&self.socket)
    }

    /// The program as a command against this host.
    pub fn cli(&self, args: &[&str]) -> Output {
        Command::new(build().join("lico")).arg("--socket").arg(&self.socket).args(args).stdin(Stdio::null()).output().expect("lico runs")
    }

    pub fn errors(&self) -> String {
        String::from_utf8_lossy(&std::fs::read(&self.errors).unwrap_or_default()).into_owned()
    }

    /// Ends it as a crash does: no goodbye.
    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Whether it still runs.
    pub fn runs(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop();
    }
}

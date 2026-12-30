//! The schedule of the archive of conversations (`M25-P29`): the host starts one pass a minute after it starts and another every half hour, each as a **child process** (`lico archive --once`), one at
//! a time, so that the host never holds the copying in its own memory and a pass that dies takes nothing with it. The child runs inside a memory-capped systemd user scope when one can be made (the
//! way `pri-io` runs a big file job: the page cache one job can pin is bounded, the cache of the whole host is not filled), and at the lowest CPU and disk priority. Nothing is scheduled while no
//! folder is set (`lico archive --set-dir PATH`); the setting is read again at every turn, so setting it needs no restart.
//!
//! The program may be replaced while the host runs (an install puts a new file in its place), and the system then names the file the host was started from `... (deleted)`. The pass is made by the program
//! that is in that place now (M33-P52: until then no pass ran from an install until the host was renewed, and nobody was told). A pass that does not work is said in the log of the host.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The host settles first: the first pass starts this long after the host does.
const START_DELAY: Duration = Duration::from_secs(60);
/// A pass that could not be started (the program is being replaced just then) is tried again after this.
const AGAIN: Duration = Duration::from_secs(300);
/// A scope that is not made in this time is not made.
const SCOPE_PROBE: Duration = Duration::from_secs(15);
const MEMORY_HIGH: &str = "1G";
const MEMORY_MAX: &str = "3G";

/// Starts the thread that runs the passes. It never ends and never panics the host: whatever goes wrong with a pass is the pass's own to report.
pub fn start() {
    let _ = std::thread::Builder::new().name("conv-archive".to_string()).spawn(|| {
        std::thread::sleep(START_DELAY);
        let mut told = None;
        loop {
            let done = if folder_is_set() { run_one_pass() } else { Ok(()) };
            std::thread::sleep(if done.is_ok() { Duration::from_secs(super::DEFAULT_EVERY_SECS) } else { AGAIN });
            let trouble = done.err();
            if trouble != told {
                match &trouble {
                    Some(why) => eprintln!("lico-host: the copy of the conversations (lico archive) was not made: {why}"),
                    None => eprintln!("lico-host: the copy of the conversations (lico archive) is made again"),
                }
                told = trouble;
            }
        }
    });
}

fn folder_is_set() -> bool {
    super::config_file().map(|path| super::read_settings(&path)).and_then(|settings| settings.dir).is_some()
}

/// Whether a user scope can be made here (no systemd user manager, a failing bus and a missing program all say no).
fn scope_works() -> bool {
    let Ok(mut child) = Command::new("systemd-run").args(["--user", "--scope", "--quiet", "true"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if start.elapsed() < SCOPE_PROBE => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// The command of one pass: this executable's `archive --once`, in a capped scope when there can be one.
pub fn pass_command(exe: &Path, scoped: bool) -> Command {
    let mut command = if scoped {
        let mut c = Command::new("systemd-run");
        c.args(["--user", "--scope", "--quiet", "-p", &format!("MemoryHigh={MEMORY_HIGH}"), "-p", &format!("MemoryMax={MEMORY_MAX}"), "--"]).arg(exe);
        c
    } else {
        Command::new(exe)
    };
    command.args(["archive", "--once"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

/// The program that is where this one was started from. Linux names a file that was replaced or removed since with ` (deleted)` at the end.
pub fn in_its_place(exe: PathBuf) -> PathBuf {
    match exe.to_str().and_then(|name| name.strip_suffix(" (deleted)")) {
        Some(name) if !exe.exists() => PathBuf::from(name),
        _ => exe,
    }
}

/// Runs a pass to its end. Returns `Ok(already_running)` or an error word without a path.
fn run_one_pass_status() -> Result<bool, String> {
    let exe = in_its_place(std::env::current_exe().map_err(|why| format!("this program has no name ({:?})", why.kind()))?);
    if !exe.is_file() {
        return Err("the program is not where the host was started from".into());
    }
    let status = pass_command(&exe, scope_works()).status().map_err(|why| format!("it could not be started ({:?})", why.kind()))?;
    match status.code() {
        Some(0) => Ok(false),
        Some(3) => Ok(true), // another pass goes on
        Some(code) => Err(format!("it ended with {code}")),
        None => Err("it was stopped".into()),
    }
}

fn run_one_pass() -> Result<(), String> {
    run_one_pass_status().map(|_| ())
}

/// Starts a single background archive pass immediately when an archive folder is configured.
pub fn trigger_once_async() -> &'static str {
    if !folder_is_set() {
        return "not_configured";
    }
    let spawned = std::thread::Builder::new().name("conv-archive-once".into()).spawn(|| {
        if let Err(why) = run_one_pass() {
            eprintln!("lico-host: on-demand archive pass did not finish: {why}");
        }
    });
    if spawned.is_ok() { "triggered" } else { "failed" }
}

/// Runs a single archive pass synchronously when an archive folder is configured.
pub fn run_once_sync() -> &'static str {
    if !folder_is_set() {
        return "not_configured";
    }
    match run_one_pass_status() {
        Ok(false) => "completed",
        Ok(true) => "already_running",
        Err(why) => {
            eprintln!("lico-host: synchronous archive pass did not finish: {why}");
            "failed"
        }
    }
}

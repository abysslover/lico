//! The schedule of the archive of conversations (`M25-P29`): the host starts one pass a minute after it starts and another every half hour, each as a **child process** (`lico archive --once`), one at
//! a time, so that the host never holds the copying in its own memory and a pass that dies takes nothing with it. The child runs inside a memory-capped systemd user scope when one can be made (the
//! way `pri-io` runs a big file job: the page cache one job can pin is bounded, the cache of the whole host is not filled), and at the lowest CPU and disk priority. Nothing is scheduled while no
//! folder is set (`lico archive --set-dir PATH`); the setting is read again at every turn, so setting it needs no restart.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The host settles first: the first pass starts this long after the host does.
const START_DELAY: Duration = Duration::from_secs(60);
/// A scope that is not made in this time is not made.
const SCOPE_PROBE: Duration = Duration::from_secs(15);
const MEMORY_HIGH: &str = "1G";
const MEMORY_MAX: &str = "3G";

/// Starts the thread that runs the passes. It never ends and never panics the host: whatever goes wrong with a pass is the pass's own to report.
pub fn start() {
    let _ = std::thread::Builder::new().name("conv-archive".to_string()).spawn(|| {
        std::thread::sleep(START_DELAY);
        loop {
            if folder_is_set() {
                run_one_pass();
            }
            std::thread::sleep(Duration::from_secs(super::DEFAULT_EVERY_SECS));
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
pub fn pass_command(exe: &std::path::Path, scoped: bool) -> Command {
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

fn run_one_pass() {
    let Ok(exe) = std::env::current_exe() else { return };
    if let Ok(mut child) = pass_command(&exe, scope_works()).spawn() {
        let _ = child.wait();
    }
}

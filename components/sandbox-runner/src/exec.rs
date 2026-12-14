//! Hardened subprocess runner for generic positional sandbox CLI commands (`SBX-02`, `SBX-04`).

use crate::{valid_id, valid_net, valid_rel_path, Error, Profile};
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

pub const MAX_STDOUT_BYTES: usize = 128 * 1024;
pub const MAX_STDERR_BYTES: usize = 64 * 1024;
pub const MAX_CONCURRENT_RUNS: usize = 4;

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const TRANSFER_TIMEOUT_SECS: u64 = 180;
const ENV_KEEP: &[&str] = &["PATH", "HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "TERM", "SSH_AUTH_SOCK", "SSH_AGENT_PID", "XDG_RUNTIME_DIR"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

static ACTIVE_RUNS: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_PGIDS: OnceLock<Mutex<Vec<i32>>> = OnceLock::new();

fn pgid_list() -> &'static Mutex<Vec<i32>> {
    ACTIVE_PGIDS.get_or_init(|| Mutex::new(Vec::new()))
}

struct RunPermit;

impl RunPermit {
    fn acquire() -> Result<Self, Error> {
        let mut cur = ACTIVE_RUNS.load(Ordering::SeqCst);
        loop {
            if cur >= MAX_CONCURRENT_RUNS {
                return Err(Error::Busy);
            }
            match ACTIVE_RUNS.compare_exchange_weak(cur, cur + 1, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return Ok(RunPermit),
                Err(actual) => cur = actual,
            }
        }
    }
}

impl Drop for RunPermit {
    fn drop(&mut self) {
        ACTIVE_RUNS.fetch_sub(1, Ordering::SeqCst);
    }
}

struct PgidGuard(i32);

impl PgidGuard {
    fn register(pid: u32) -> Self {
        let pgid = pid as i32;
        if let Ok(mut list) = pgid_list().lock() {
            list.push(pgid);
        }
        Self(pgid)
    }
}

impl Drop for PgidGuard {
    fn drop(&mut self) {
        if let Ok(mut list) = pgid_list().lock() {
            list.retain(|&p| p != self.0);
        }
    }
}

extern "C" {
    fn prctl(option: i32, arg2: u64, arg3: u64, arg4: u64, arg5: u64) -> i32;
    fn setsid() -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}

const PR_SET_PDEATHSIG: i32 = 1;
const SIGKILL: i32 = 9;

fn kill_group(pgid: i32) {
    if pgid > 1 {
        unsafe {
            kill(-pgid, SIGKILL);
        }
    }
}

/// Terminates all active sandbox subprocess groups (called on host shutdown).
pub fn stop_all() {
    let pgids = pgid_list().lock().map(|g| g.clone()).unwrap_or_default();
    for pgid in pgids {
        kill_group(pgid);
    }
}

fn read_capped<R: Read + Send + 'static>(mut reader: R, cap: usize) -> thread::JoinHandle<(String, bool)> {
    thread::spawn(move || {
        let mut out = Vec::new();
        let mut truncated = false;
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if out.len() < cap {
                        let room = cap - out.len();
                        let take = room.min(n);
                        out.extend_from_slice(&buf[..take]);
                        if take < n {
                            truncated = true;
                        }
                    } else {
                        truncated = true;
                    }
                }
            }
        }
        (String::from_utf8_lossy(&out).into_owned(), truncated)
    })
}

fn run_command(runner: &Path, args: &[String], timeout: Duration) -> Result<RunOutput, Error> {
    if !runner.is_absolute() {
        return Err(Error::RunnerInvalid);
    }
    let mut cmd = Command::new(runner);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).env_clear();
    for key in ENV_KEEP {
        if let Some(val) = std::env::var_os(key) {
            cmd.env(key, val);
        }
    }
    unsafe {
        cmd.pre_exec(|| {
            if setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            prctl(PR_SET_PDEATHSIG, SIGKILL as u64, 0, 0, 0);
            Ok(())
        });
    }
    let mut child: Child = cmd.spawn().map_err(|_| Error::SpawnFailed)?;
    let pgid = child.id() as i32;
    let _guard = PgidGuard::register(child.id());
    let out_reader = read_capped(child.stdout.take().ok_or(Error::SpawnFailed)?, MAX_STDOUT_BYTES);
    let err_reader = read_capped(child.stderr.take().ok_or(Error::SpawnFailed)?, MAX_STDERR_BYTES);

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_group(pgid);
                    let _ = child.wait();
                    let _ = out_reader.join();
                    let _ = err_reader.join();
                    return Err(Error::Timeout);
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                kill_group(pgid);
                let _ = child.wait();
                return Err(Error::SpawnFailed);
            }
        }
    };
    let (stdout, out_trunc) = out_reader.join().unwrap_or_default();
    let (stderr, err_trunc) = err_reader.join().unwrap_or_default();
    Ok(RunOutput {
        exit_code: status.code().unwrap_or(-1),
        stdout,
        stderr,
        truncated: out_trunc || err_trunc,
    })
}

pub fn list(profile: &Profile) -> Result<RunOutput, Error> {
    run_command(&profile.runner, &["list".to_string()], Duration::from_secs(DEFAULT_TIMEOUT_SECS))
}

pub fn new_job(profile: &Profile, job_id: &str, net: &str, ssd: bool) -> Result<RunOutput, Error> {
    if !valid_id(job_id) || !valid_net(net) {
        return Err(Error::BadRequest);
    }
    let mut args = vec!["new".to_string(), job_id.to_string(), "--net".to_string(), net.to_string()];
    if ssd {
        args.push("--ssd".to_string());
    }
    run_command(&profile.runner, &args, Duration::from_secs(DEFAULT_TIMEOUT_SECS))
}

/// Uploads local `src` into the sandbox job's inbox using the runner's `push` verb.
pub fn push(profile: &Profile, job_id: &str, src: &Path) -> Result<RunOutput, Error> {
    if !valid_id(job_id) || !src.is_absolute() {
        return Err(Error::BadRequest);
    }
    let src_str = src.to_str().ok_or(Error::BadRequest)?;
    if src_str.contains('\0') {
        return Err(Error::BadRequest);
    }
    let args = vec!["push".to_string(), job_id.to_string(), src_str.to_string()];
    run_command(&profile.runner, &args, Duration::from_secs(TRANSFER_TIMEOUT_SECS))
}

/// Executes a bounded `run` inside the sandbox job (max `MAX_CONCURRENT_RUNS` concurrent calls).
pub fn run_job(profile: &Profile, job_id: &str, net: &str, timeout_secs: u64, thinking: bool, prompt: &str) -> Result<RunOutput, Error> {
    if !valid_id(job_id) || !valid_net(net) || prompt.trim().is_empty() || prompt.contains('\0') {
        return Err(Error::BadRequest);
    }
    let _permit = RunPermit::acquire()?;
    let clamped = timeout_secs.clamp(1, 180);
    let mut args = vec![
        "run".to_string(),
        job_id.to_string(),
        "--net".to_string(),
        net.to_string(),
        "--timeout".to_string(),
        clamped.to_string(),
    ];
    if thinking {
        args.push("--thinking".to_string());
    }
    args.push(prompt.to_string());
    run_command(&profile.runner, &args, Duration::from_secs(clamped + 15))
}

pub fn inspect(profile: &Profile, job_id: &str) -> Result<RunOutput, Error> {
    if !valid_id(job_id) {
        return Err(Error::BadRequest);
    }
    let args = vec!["inspect".to_string(), job_id.to_string()];
    run_command(&profile.runner, &args, Duration::from_secs(DEFAULT_TIMEOUT_SECS))
}

pub fn pull(profile: &Profile, job_id: &str, dest: &Path, file: Option<&str>, force: bool) -> Result<RunOutput, Error> {
    if !valid_id(job_id) || !dest.is_absolute() {
        return Err(Error::BadRequest);
    }
    if let Some(rel) = file {
        if !valid_rel_path(rel) {
            return Err(Error::BadRequest);
        }
    }
    let dest_str = dest.to_str().ok_or(Error::BadRequest)?;
    if dest_str.contains('\0') {
        return Err(Error::BadRequest);
    }
    let mut args = vec!["pull".to_string(), job_id.to_string(), dest_str.to_string()];
    if let Some(rel) = file {
        args.push("--file".to_string());
        args.push(rel.to_string());
    }
    if force {
        args.push("--force".to_string());
    }
    run_command(&profile.runner, &args, Duration::from_secs(TRANSFER_TIMEOUT_SECS))
}

pub fn clean(profile: &Profile, job_id: &str, all: bool) -> Result<RunOutput, Error> {
    if !valid_id(job_id) {
        return Err(Error::BadRequest);
    }
    let mut args = vec!["clean".to_string(), job_id.to_string()];
    if all {
        args.push("--all".to_string());
    }
    run_command(&profile.runner, &args, Duration::from_secs(DEFAULT_TIMEOUT_SECS))
}

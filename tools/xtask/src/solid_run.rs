//! One run of the tests of a component in the cage (`cage.rs`), for the measure of `solid.rs`: what the program is given of the person's environment, and what its
//! end says.

use crate::solid_kept::End;
use crate::{cage, runner};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The memory one test program may write to, in bytes (address space that is only set aside is not counted: each thread sets 64 MiB aside).
pub const MEMORY: u64 = 4 << 30;
/// What a build in the cage keeps of the environment of the person.
const KEPT_ENV: [&str; 6] = ["PATH", "LANG", "LC_ALL", "LC_CTYPE", "TERM", "RUSTUP_TOOLCHAIN"];

pub type Env = BTreeMap<String, String>;

pub fn own_env() -> Env {
    std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?))).collect()
}

/// The environment of a build and a run in the cage. Of the person's own it keeps only what names no place of theirs: the home, the folder of sockets and the temporary
/// folder are folders of the scratch folder, and no display, no message bus and no key is named, so that a changed source that falls back to "the real one" finds none.
/// Each test program is a session of its own (a signal to "my group" ends that program, not the build) under a limit of memory (a change may make a loop that asks for
/// memory without end).
#[derive(Debug, Clone)]
pub struct Caged {
    env: Env,
    /// The program that is the cage when it is called with the word `cage`.
    cage: PathBuf,
    /// Short base folder for per-run `scratch` (`HOME`, `TMPDIR`, `XDG_RUNTIME_DIR`) so Unix sockets stay within 108 bytes.
    job_tmp: PathBuf,
}

fn there(name: &str, path: &str) -> bool {
    std::env::split_paths(path).any(|folder| fs::metadata(folder.join(name)).is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0))
}

impl Caged {
    /// `own` is the environment of the person. The compiler is asked here once, not at every run.
    pub fn new(root: &Path, own: &Env, memory: u64, cage: &Path) -> Result<Caged, String> {
        let of = |name: &str| own.get(name).cloned().unwrap_or_default();
        let mut env: Env = KEPT_ENV.iter().filter_map(|name| Some((name.to_string(), own.get(*name)?.clone()))).collect();
        let place = |name: &str, folder: &str| own.get(name).cloned().unwrap_or_else(|| format!("{}/{folder}", of("HOME")));
        let private = root.join("private").join("cargo-home");
        env.insert("CARGO_HOME".into(), if private.exists() { private.display().to_string() } else { place("CARGO_HOME", ".cargo") });
        env.insert("RUSTUP_HOME".into(), place("RUSTUP_HOME", ".rustup"));
        env.insert("CARGO_NET_OFFLINE".into(), "true".into());
        let rustc = |args: &[&str]| {
            let asked = Command::new("rustc").args(args).stdin(Stdio::null()).env_clear().envs(&env).output();
            asked.ok().filter(|said| said.status.success()).map(|said| String::from_utf8_lossy(&said.stdout).trim().to_string()).unwrap_or_default()
        };
        let host = rustc(&["-vV"]).lines().find_map(|line| line.strip_prefix("host:")).map(|host| host.trim().to_string()).unwrap_or_default();
        if host.is_empty() || !there("prlimit", &of("PATH")) || !there("setsid", &of("PATH")) {
            return Err("the measure needs `rustc`, `prlimit` and `setsid`: without them a test program has no limit of memory and no session of its own".to_string());
        }
        let linker = runner::lld_rustflags("", Path::new(&rustc(&["--print", "sysroot"])), &host);
        env.insert(format!("CARGO_TARGET_{}_RUNNER", host.to_uppercase().replace('-', "_")), format!("setsid -w prlimit --data={memory}"));
        env.extend(linker.map(|flags| ("RUSTFLAGS".to_string(), flags)));
        let job_tmp = runner::resolve_job_tmp_from(
            root,
            own.get("LICO_JOB_TMP").map(std::ffi::OsStr::new),
            own.get("TMPDIR").map(std::ffi::OsStr::new),
        );
        Ok(Caged { env, cage: cage.to_path_buf(), job_tmp })
    }

    pub fn env(&self, scratch: &Path) -> Env {
        let mut env = self.env.clone();
        for (name, folder) in [("HOME", "home"), ("TMPDIR", "tmp"), ("XDG_RUNTIME_DIR", "run")] {
            env.insert(name.to_string(), scratch.join(folder).display().to_string());
        }
        env
    }
}

/// A run of `cargo test` for the package in a copy of the tree. `place` holds the build under `target`, and a `scratch` that is emptied before each run.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    pub tree: &'a Path,
    pub place: &'a Path,
    pub package: &'a str,
    /// In seconds.
    pub limit: f64,
    /// What selects a part of the tests; nothing for all of them.
    pub only: &'a [&'a str],
}

/// How a run ended. Of tests that passed, and of tests that did not end, `said` is all that `cargo test` printed: it names the tests that ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Ran {
    pub end: End,
    pub said: String,
    pub seconds: f64,
}

fn tail(out: &str) -> String {
    let from = out.char_indices().rev().nth(599).map_or(0, |(at, _)| at);
    out[from..].to_string()
}

/// How a run of `cargo test` ended that ended with `code` and printed `out`, and what is said of it. Noticed is only what cargo says of a test: a test that failed, or a
/// test program that died. Any other end is unknown, and never taken for noticed.
pub fn end_of(code: i32, out: &str) -> (End, String) {
    if code == 0 {
        return (End::Survived, String::new());
    }
    let failed: Vec<&str> = out.lines().filter(|line| line.starts_with("test ") && line.trim_end().ends_with("FAILED")).filter_map(|line| line.split_whitespace().nth(1)).collect();
    // (not at the start of a line: a test that dies leaves its own line open)
    let died = ["error: test failed, to rerun pass", "error: doctest failed, to rerun pass"].iter().any(|words| out.contains(words));
    if !failed.is_empty() {
        (End::Noticed, failed[..failed.len().min(3)].join(", "))
    } else if died {
        (End::Noticed, "a test program died".to_string())
    } else {
        (if out.contains("could not compile") { End::NoBuild } else { End::Unknown }, tail(out))
    }
}

/// Takes `folder` away with all it holds, also what a test left without the right to read it or to write in it (a folder a test locked to see a refusal). No link is
/// followed, and what cannot be taken away is said, never passed over: the next run must begin with nothing of this one.
pub fn empty(folder: &Path) -> Result<(), String> {
    fn open(at: &Path) -> std::io::Result<()> {
        fs::set_permissions(at, fs::Permissions::from_mode(0o700))?;
        for found in fs::read_dir(at)? {
            let found = found?;
            if found.file_type()?.is_dir() {
                open(&found.path())?;
            }
        }
        Ok(())
    }
    if fs::symlink_metadata(folder).is_err() {
        return Ok(());
    }
    open(folder).and_then(|_| fs::remove_dir_all(folder)).map_err(|e| format!("{} could not be taken away: {e}", folder.display()))
}

/// {a test program as cargo names it: the tests it said the end of} in what `cargo test` printed. A test that is not among them, in a program that began, did not end.
pub fn reported(out: &str) -> BTreeMap<String, BTreeSet<String>> {
    let (mut got, mut at) = (BTreeMap::<String, BTreeSet<String>>::new(), None);
    for line in out.lines() {
        let begun = line.trim_start();
        let program = (begun.len() < line.len()).then(|| begun.strip_prefix("Running ").or_else(|| begun.strip_prefix("Doc-tests "))).flatten().filter(|rest| !rest.is_empty());
        if let Some(rest) = program {
            let name = match rest.find(" (") { Some(end) if end > 0 && rest.ends_with(')') => &rest[..end], _ => rest };
            got.entry(name.to_string()).or_default();
            at = Some(name.to_string());
        } else if let (Some(program), Some(rest)) = (&at, line.strip_prefix("test ")) {
            let ended = rest.match_indices(" ... ").find(|(end, _)| *end > 0 && rest[end + 5..].starts_with(|c: char| c.is_alphanumeric() || c == '_'));
            if let (Some((end, _)), Some(tests)) = (ended, got.get_mut(program)) {
                tests.insert(rest[..end].to_string());
            }
        }
    }
    got
}

/// The seconds the tests themselves took, as each `test result:` line says them; `fallback` when no line does.
pub fn test_seconds(out: &str, fallback: f64) -> f64 {
    let said = |line: &str| line.strip_prefix("test result: ")?.rsplit_once("finished in ")?.1.trim_end().strip_suffix('s')?.parse::<f64>().ok();
    let found: Vec<f64> = out.lines().filter_map(said).collect();
    if found.is_empty() { fallback } else { found.iter().sum() }
}

/// What `cargo` is called with for a run.
pub fn arguments(run: &Run) -> Vec<String> {
    let mut args = vec!["test", "--offline"];
    if runner::has_gate_profile(run.tree) {
        args.extend(["--profile", "gate", "--config", "profile.gate.package.lico-core.opt-level=0"]);
    }
    args.extend(["-p", run.package]);
    args.extend(run.only);
    let target = run.place.join("target").display().to_string();
    args.extend(["--target-dir", &target]);
    args.into_iter().map(str::to_string).collect()
}

/// The component's own tests, built and run in the cage: nothing is written outside `place` and its short scratch folder, and no signal leaves it.
pub fn cargo_test(caged: &Caged, run: &Run) -> Result<Ran, String> {
    let target = run.place.join("target");
    let scratch_holder = runner::JobTmpDir::create(&caged.job_tmp)?;
    let scratch = scratch_holder.path().join("scratch");
    let tmp_dir = scratch.join("tmp");
    if tmp_dir.as_os_str().len() > runner::LONGEST {
        return Err(format!("{} is too long for the path of a socket: name a shorter folder as job_tmp in private/gate.toml", tmp_dir.display()));
    }
    for folder in [target.clone(), scratch.join("home"), tmp_dir, scratch.join("run")] {
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let said = |e: std::io::Error| format!("the cage: {e}");
    let (mut from, to) = std::io::pipe().map_err(said)?;
    let mut program = Command::new(&caged.cage);
    program.arg("cage").arg("--write").arg(&target).arg("--write").arg(&scratch).arg("--limit").arg(run.limit.to_string()).arg("--").arg("cargo").args(arguments(run));
    program.current_dir(run.tree).env_clear().envs(caged.env(&scratch)).process_group(0).stdin(Stdio::null()).stderr(to.try_clone().map_err(said)?).stdout(to);
    let began = Instant::now();
    let mut child = program.spawn().map_err(said)?;
    drop(program);
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = from.read_to_end(&mut out);
        let _ = tell.send(out);
    });
    let out = told.recv_timeout(Duration::from_secs_f64(run.limit + 120.0));
    if out.is_err() {
        let _ = child.kill(); // what the cage started ends with it
    }
    let (ended, seconds) = (child.wait().map_err(said)?, began.elapsed().as_secs_f64());
    let Ok(out) = out else { return Ok(Ran { end: End::Unknown, said: "the cage did not end".to_string(), seconds }) };
    let out = crate::solid_surface::decode_text_lossy(&out).into_owned();
    Ok(match ended.code() {
        Some(cage::NO_END) => Ran { end: End::NoEnd, said: out, seconds },
        code => match end_of(code.unwrap_or(-1), &out) {
            (End::Survived, _) => Ran { end: End::Survived, said: out, seconds },
            (end, said) => Ran { end, said, seconds },
        },
    })
}

#[cfg(test)]
#[path = "../../../tests/tools/xtask/unit/solid_run_tests.rs"]
mod tests;

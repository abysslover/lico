//! A job with everything it starts (`cargo xtask keep`, used by the gate). The keeper is the reaper of all that comes from the job, so a host that went into a session of its own stays below it:
//! its memory is counted, it is named when it outlives the job, and it is ended. The keeper also ends all of it when whoever asked for the job goes, however that one went (Ctrl+C, `timeout`,
//! a kill): it reads its standard input, whose other end only the caller holds.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const LOOK: Duration = Duration::from_millis(50);
/// How long what a job started may take to end after it.
const GRACE: Duration = Duration::from_secs(5);
const REPORT: &str = "ended.json";

extern "C" {
    fn prctl(option: i32, a2: u64, a3: u64, a4: u64, a5: u64) -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ended {
    /// None: a signal ended it.
    pub code: Option<i32>,
    pub wall_s: f64,
    /// The most memory the job and all that came from it held together: resident sets, a shared page counted for each that has it.
    pub peak_mib: f64,
    /// Which programs held it, the biggest first.
    pub held: Vec<(String, f64)>,
    /// What still ran after the job, and the displays whose files it left.
    pub left: Vec<String>,
    /// It was over its time and was stopped.
    pub stopped: bool,
}

impl Ended {
    pub fn passed(&self) -> bool {
        self.code == Some(0) && !self.stopped
    }
}

/// Runs `command` below a keeper of the program `xtask`; what it writes goes to `log`, its `TMPDIR` is `folder`.
pub fn run(xtask: &Path, command: &Command, limit: Duration, folder: &Path, log: &Path) -> Result<Ended, String> {
    use std::os::unix::process::CommandExt;
    let said = std::fs::File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let mut keeper = Command::new(xtask);
    keeper.arg("keep").arg(limit.as_millis().to_string()).arg(folder).arg("--").arg(command.get_program()).args(command.get_args());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => keeper.env(name, value),
            None => keeper.env_remove(name),
        };
    }
    if let Some(at) = command.get_current_dir() {
        keeper.current_dir(at);
    }
    keeper.env("TMPDIR", folder).stdin(Stdio::piped()).stdout(said.try_clone().map_err(|e| e.to_string())?).stderr(said);
    keeper.process_group(0); // Ctrl+C reaches the caller alone, and the keeper then ends the job
    let mut keeper = keeper.spawn().map_err(|e| format!("{}: {e}", xtask.display()))?;
    let held_open = keeper.stdin.take();
    let end = keeper.wait().map_err(|e| e.to_string())?;
    drop(held_open);
    let report = std::fs::read_to_string(folder.join(REPORT)).map_err(|_| format!("the keeper of {} said nothing ({end})", command.get_program().to_string_lossy()))?;
    let _ = std::fs::remove_file(folder.join(REPORT));
    read(&serde_json::from_str(&report).map_err(|e| e.to_string())?)
}

fn read(v: &Value) -> Result<Ended, String> {
    if let Some(why) = v["error"].as_str() {
        return Err(why.to_string());
    }
    let words = |v: &Value| v.as_array().into_iter().flatten().filter_map(|w| w.as_str().map(str::to_string)).collect();
    let held = v["held"].as_array().into_iter().flatten().filter_map(|h| Some((h[0].as_str()?.to_string(), h[1].as_f64()?))).collect();
    let number = |name: &str| v[name].as_f64().ok_or_else(|| format!("the keeper's report has no {name}"));
    Ok(Ended { code: v["code"].as_i64().map(|c| c as i32), wall_s: number("wall_s")?, peak_mib: number("peak_mib")?, held, left: words(&v["left"]), stopped: v["stopped"] == true })
}

struct Seen {
    parent: u32,
    zombie: bool,
    bytes: u64,
    name: String,
}

/// Every process below `root`, without `root`.
fn below(root: u32) -> BTreeMap<u32, Seen> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(stat) = std::fs::read(entry.path().join("stat")) else { continue };
        let stat = String::from_utf8_lossy(&stat);
        let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else { continue };
        let fields: Vec<&str> = stat[close + 1..].split_whitespace().collect();
        let number = |at: usize| fields.get(at).and_then(|f| f.parse::<u64>().ok()).unwrap_or(0);
        all.insert(pid, Seen { parent: number(1) as u32, zombie: matches!(fields.first(), Some(&"Z" | &"X")), bytes: number(21), name: stat[open + 1..close].to_string() });
    }
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (pid, seen) in &all {
        children.entry(seen.parent).or_default().push(*pid);
    }
    let mut found = BTreeMap::new();
    let mut next = vec![root];
    while let Some(pid) = next.pop() {
        for child in children.remove(&pid).unwrap_or_default() {
            if let Some(seen) = all.remove(&child) {
                found.insert(child, seen);
                next.push(child);
            }
        }
    }
    found
}

/// Collects the ended orphans, as the first process of the machine would: a test asks whether they are gone.
fn collect(found: &BTreeMap<u32, Seen>, own: u32, job: u32) {
    for (pid, _) in found.iter().filter(|(pid, seen)| seen.zombie && seen.parent == own && **pid != job) {
        // SAFETY: a plain system call; no status is asked for, and 1 (WNOHANG) does not wait.
        unsafe { waitpid(*pid as i32, std::ptr::null_mut(), 1) };
    }
}

fn running(own: u32) -> Vec<u32> {
    below(own).into_iter().filter(|(_, seen)| !seen.zombie).map(|(pid, _)| pid).collect()
}

/// Ends everything below the keeper: again and again, for what is being ended may start something.
fn clear(own: u32) {
    let end = Instant::now() + GRACE;
    loop {
        let left = running(own);
        if left.is_empty() || Instant::now() > end {
            return;
        }
        for pid in left {
            // SAFETY: a plain system call; the process is one of our own tree, read a moment ago.
            unsafe { kill(pid as i32, 9) };
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn words_of(pid: u32) -> String {
    let line = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let line = line.split(|b| *b == 0).map(|word| String::from_utf8_lossy(word).into_owned()).collect::<Vec<_>>().join(" ");
    format!("the process {pid}: {}", line.trim().chars().take(200).collect::<String>())
}

/// Which file this is: its number on the disk and when it was made. The disk gives the number of a removed file to the next one, and the next server takes the same name.
type Birth = (u64, Option<std::time::SystemTime>);

fn birth(file: &Path) -> Option<Birth> {
    let meta = std::fs::symlink_metadata(file).ok()?;
    Some((std::os::unix::fs::MetadataExt::ino(&meta), meta.created().ok()))
}

/// The files of an X server while it runs, its socket and its lock.
fn files_of_display(server: u32) -> BTreeMap<PathBuf, Birth> {
    let open = std::fs::read_dir(format!("/proc/{server}/fd")).into_iter().flatten().flatten().filter_map(|fd| std::fs::read_link(fd.path()).ok());
    let open: BTreeSet<String> = open.filter_map(|to| Some(to.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?.to_string())).collect();
    let sockets = std::fs::read_to_string("/proc/net/unix").unwrap_or_default();
    let mut found = BTreeMap::new();
    for line in sockets.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (Some(inode), Some(number)) = (words.get(6), words.get(7).and_then(|at| at.strip_prefix("/tmp/.X11-unix/X"))) else { continue };
        if !open.contains(*inode) {
            continue;
        }
        for file in [PathBuf::from(format!("/tmp/.X11-unix/X{number}")), PathBuf::from(format!("/tmp/.X{number}-lock"))] {
            let of_it = file.starts_with("/tmp/.X11-unix") || std::fs::read_to_string(&file).is_ok_and(|text| text.trim() == server.to_string()); // the lock may be an old one
            if let (true, Some(birth)) = (of_it, birth(&file)) {
                found.insert(file, birth);
            }
        }
    }
    found
}

/// The files that X servers of the job left; they are removed, for each takes a number that no other server gets.
fn displays(servers: &BTreeMap<u32, BTreeMap<PathBuf, Birth>>) -> Vec<String> {
    let mut left = Vec::new();
    let sockets = std::fs::read_to_string("/proc/net/unix").unwrap_or_default();
    let listens = |file: &Path| sockets.lines().any(|line| line.split_whitespace().nth(7).is_some_and(|at| Path::new(at) == file));
    for (file, born) in servers.values().flatten() {
        if birth(file).as_ref() == Some(born) && !listens(file) {
            let _ = std::fs::remove_file(file);
            left.push(format!("the file of a display that was killed: {}", file.display()));
        }
    }
    left
}

/// The program of the keeper: `keep MILLISECONDS FOLDER -- PROGRAM ARGUMENT...`.
pub fn keep(args: &[String]) -> ExitCode {
    let (Some(limit), Some(folder), Some("--"), Some(program)) = (args.first().and_then(|l| l.parse().ok()), args.get(1).map(PathBuf::from), args.get(2).map(String::as_str), args.get(3)) else {
        eprintln!("usage: xtask keep MILLISECONDS FOLDER -- PROGRAM ARGUMENT...");
        return ExitCode::from(2);
    };
    // SAFETY: a plain system call: 36 is PR_SET_CHILD_SUBREAPER, whose orphans come to this process.
    let reaper = unsafe { prctl(36, 1, 0, 0, 0) } == 0;
    let started = Command::new(program).args(&args[4..]).stdin(Stdio::null()).spawn();
    let report = match started {
        _ if !reaper => json!({"error": "the keeper could not take the orphans of the job"}),
        Err(cause) => json!({"error": format!("{program}: {cause}")}),
        Ok(job) => match watch(job, Duration::from_millis(limit)) {
            Some(report) => report,
            None => {
                crate::runner::remove_job_tmp(&folder);
                return ExitCode::from(2);
            }
        },
    };
    match std::fs::write(folder.join(REPORT), report.to_string()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            eprintln!("{}: {cause}", folder.display());
            ExitCode::FAILURE
        }
    }
}

/// None: the caller went, and everything was ended.
fn watch(mut job: Child, limit: Duration) -> Option<Value> {
    let (own, began, page) = (std::process::id(), Instant::now(), crate::runner::page_size());
    let gone = Arc::new(AtomicBool::new(false));
    let told = gone.clone();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        told.store(true, Ordering::SeqCst);
    });
    let (mut peak, mut held, mut servers, mut stopped) = (0, BTreeMap::new(), BTreeMap::new(), false);
    let end = loop {
        let found = below(own);
        collect(&found, own, job.id());
        for (pid, _) in found.iter().filter(|(_, seen)| seen.name == "Xvfb" && !seen.zombie) {
            let files: &mut BTreeMap<PathBuf, Birth> = servers.entry(*pid).or_default();
            if files.is_empty() {
                *files = files_of_display(*pid);
            }
        }
        let total: u64 = found.values().map(|seen| seen.bytes * page).sum();
        if total > peak {
            peak = total;
            held.clear();
            for seen in found.values() {
                *held.entry(seen.name.clone()).or_insert(0) += seen.bytes * page;
            }
        }
        if gone.load(Ordering::SeqCst) {
            clear(own);
            displays(&servers);
            return None;
        }
        if let Ok(Some(end)) = job.try_wait() {
            break end;
        }
        if began.elapsed() > limit {
            stopped = true;
            clear(own);
            break job.wait().ok()?;
        }
        std::thread::sleep(LOOK);
    };
    let wall_s = began.elapsed().as_secs_f64();
    let last = Instant::now() + GRACE;
    while !stopped && !running(own).is_empty() && Instant::now() < last && !gone.load(Ordering::SeqCst) {
        std::thread::sleep(LOOK);
    }
    let mut left: Vec<String> = running(own).into_iter().map(words_of).collect();
    clear(own);
    left.extend(displays(&servers));
    if gone.load(Ordering::SeqCst) {
        return None;
    }
    let mib = |bytes: u64| (bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0;
    let mut held: Vec<(String, u64)> = held.into_iter().collect();
    held.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    let held: Vec<Value> = held.into_iter().take(5).map(|(name, bytes)| json!([name, mib(bytes)])).collect();
    Some(json!({"code": end.code(), "wall_s": wall_s, "peak_mib": mib(peak), "held": held, "left": left, "stopped": stopped}))
}

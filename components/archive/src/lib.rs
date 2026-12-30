//! `lico-archive`, the component of the command `lico archive` (`M25-P29`; a component since `M28-P06b`): Lico keeps its own copy of every conversation of Claude, Codex and agy, made by one steady process, so that what a program removes by its own policy, without
//! asking, is not lost. A byte-exact copy of the programs' own files into a folder the person names (owner-only, outside every repository), never deleting what it has kept, never writing to
//! a source. The rules and the reasons are in `doc/plans/202611/20261128/..._M25-P29_...plan.md`; `pass.rs` is where they are kept.
//!
//! `lico archive [--once | --every SECONDS] [--dry-run] [--dir PATH] [--rate MIB] [--min-free GIB] [--quiet SECONDS]`, `lico archive --status`, `lico archive --set-dir PATH`.

mod copies;
mod copy;
mod making;
mod manifest;
mod pass;
mod schedule;
pub use copies::{copies, Copy};
pub use lico_util::sha256;
mod sources;
#[cfg(test)]
#[path = "../../../tests/components/archive/unit/tests.rs"]
mod tests;

use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use pass::{pass, Config, Report};
/// Starts the thread of the host that runs one pass a minute after the host starts and one every half hour (`schedule.rs`).
pub use schedule::{run_once_sync, start as start_schedule, trigger_once_async};

const DEFAULT_RATE_MIB: u64 = 48;
const DEFAULT_MIN_FREE_GIB: u64 = 20;
const DEFAULT_QUIET_SECS: i64 = 60;
const DEFAULT_EVERY_SECS: u64 = 1800;
const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;

const USAGE: &str = "usage: lico archive [--once | --every SECONDS] [--dry-run] [--dir PATH] [--rate MIB] [--min-free GIB] [--quiet SECONDS]\n       lico archive --status\n       lico archive --set-dir PATH\n";

/// What the person set, kept in Lico's own config file (`<config home>/lico/archive.json`, owner-only): the folder of the archive and, optionally, the speed and the free space left.
#[derive(Debug, Default, PartialEq)]
struct Settings {
    dir: Option<PathBuf>,
    rate_mib: Option<u64>,
    min_free_gib: Option<u64>,
}

fn config_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")).filter(|p| p.is_absolute()))?;
    Some(base.join("lico").join("archive.json"))
}

fn read_settings(path: &Path) -> Settings {
    let Some(v) = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { return Settings::default() };
    Settings {
        dir: v.get("dir").and_then(|d| d.as_str()).map(PathBuf::from).filter(|p| p.is_absolute()),
        rate_mib: v.get("rate_mib").and_then(|n| n.as_u64()),
        min_free_gib: v.get("min_free_gib").and_then(|n| n.as_u64()),
    }
}

fn write_settings(path: &Path, s: &Settings) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
    }
    let mut v = serde_json::Map::new();
    if let Some(d) = &s.dir {
        v.insert("dir".to_string(), serde_json::json!(d.to_string_lossy()));
    }
    if let Some(n) = s.rate_mib {
        v.insert("rate_mib".to_string(), serde_json::json!(n));
    }
    if let Some(n) = s.min_free_gib {
        v.insert("min_free_gib".to_string(), serde_json::json!(n));
    }
    let tmp = path.with_extension("json.tmp");
    let mut file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&tmp)?;
    file.write_all(serde_json::Value::Object(v).to_string().as_bytes())?;
    file.sync_all()?;
    std::fs::rename(tmp, path)
}

extern "C" {
    fn nice(inc: i32) -> i32;
    fn syscall(number: i64, ...) -> i64;
}

/// A pass is the least of what the machine does: the lowest CPU priority and, where the system call is known (x86-64), the idle class of the disk.
fn lower_priority() {
    unsafe { nice(19) };
    #[cfg(target_arch = "x86_64")]
    unsafe {
        syscall(251, 1i64, 0i64, 3i64 << 13) // ioprio_set(IOPRIO_WHO_PROCESS, this process, IOPRIO_CLASS_IDLE)
    };
}

const LAST_PASS: &str = "last_pass.txt";

/// What the last pass said, kept beside the manifest (`--status` shows it): the schedule runs the pass without a screen, and this is where a person finds what it did.
fn write_last_pass(dir: &Path, at: i64, lines: &[String]) {
    use std::io::Write;
    let mut text = format!("at {}\n", day_text(at));
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(dir.join(LAST_PASS)) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// `1.5 GiB`, `300.0 MiB`, `12 B` (a tenth of a unit).
fn bytes_text(n: u64) -> String {
    if n >= GIB {
        format!("{:.1} GiB", n as f64 / GIB as f64)
    } else if n >= MIB {
        format!("{:.1} MiB", n as f64 / MIB as f64)
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

fn day_text(at: i64) -> String {
    let c = lico_util::time::civil(at, lico_util::time::utc_offset(at));
    format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute)
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The report of a pass as lines for the person: one for each program, then what was left out and why a pass stopped. Counts and sizes only, never a name from a conversation.
fn report_lines(report: &Report, dry_run: bool) -> Vec<String> {
    let mut lines = Vec::new();
    let (did, to) = if dry_run { ("would copy", "dry run") } else { ("copied", "pass") };
    for (agent, t) in &report.per_agent {
        lines.push(format!(
            "{agent}: {} files ({}): {did} {}, append {}, replace {} ({}), unchanged {}, recent {}, gone {}, changed meanwhile {}, failed {}",
            t.seen, bytes_text(t.seen_bytes), t.copied, t.appended, t.replaced, bytes_text(t.bytes), t.unchanged, t.recent, t.gone, t.changed_during, t.failed
        ));
    }
    let s = &report.skipped;
    let parts: Vec<String> = [("links", s.links), ("not regular", s.other), ("odd names", s.odd_names), ("seen twice", s.duplicates), ("too deep", s.too_deep), ("unreadable", s.unreadable), ("not mine", s.foreign), ("too big", s.too_big)]
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(k, n)| format!("{k} {n}"))
        .collect();
    if !parts.is_empty() {
        lines.push(format!("left out: {}", parts.join(", ")));
    }
    if s.over_limit {
        lines.push("left out: the walk stopped at its limit of entries".to_string());
    }
    if report.stopped_for_space {
        lines.push("stopped: the free space on the archive's disk would fall under the floor".to_string());
    }
    if report.locked {
        lines.push("another pass is running: nothing was done".to_string());
    }
    for e in &report.errors {
        lines.push(format!("error: {e}"));
    }
    lines.push(format!("{to} done"));
    lines
}

/// What the status says of the one kind of conversation the archive cannot hold (M30): a Local LLM chat over ssh is kept in the home of the computer where its work is done, so no file of this
/// computer is its record and no pass finds one.
const NOT_COPIED: &str = "not copied: a Local LLM chat over ssh (it is kept on its own computer)";

/// Whether a path of the manifest is the record of a Local LLM chat: Lico's own, `<home>/registry/local/<session>.jsonl`, and not an old copy kept beside a newer one. Such a record leaves this
/// computer when its chat is deleted, and since `0.10.0` when its chat is one over ssh (the record moves to that computer); the copy the archive made before stays, as every copy does.
fn chat_record(agent: &str, path: &str) -> bool {
    agent == "lico" && path.contains("/registry/local/") && path.ends_with(".jsonl")
}

/// What the manifest says, per program: how many paths, how big, the oldest and newest time, how many are gone from the source, how many old copies are kept beside newer ones.
fn status_lines(dir: &Path) -> Vec<String> {
    let state = manifest::load(dir);
    if state.is_empty() {
        return vec!["the archive holds nothing yet".to_string()];
    }
    #[derive(Default)]
    struct Row {
        files: usize,
        bytes: u64,
        gone: usize,
        prev: usize,
        oldest: Option<i64>,
        newest: i64,
    }
    let mut rows: std::collections::BTreeMap<String, Row> = std::collections::BTreeMap::new();
    for ((agent, path), e) in state.iter() {
        let row = rows.entry(agent.clone()).or_default();
        if path.contains(".prev-") {
            row.prev += 1;
        } else {
            row.files += 1;
            row.gone += usize::from(e.event == "gone");
        }
        row.bytes += e.size;
        row.oldest = Some(row.oldest.map_or(e.at, |o| o.min(e.at)));
        row.newest = row.newest.max(e.at);
    }
    let mut lines: Vec<String> = rows
        .iter()
        .map(|(agent, r)| format!("{agent}: {} files, {}, {} gone from the source, {} old copies kept, first kept {}, last change {}", r.files, bytes_text(r.bytes), r.gone, r.prev, day_text(r.oldest.unwrap_or(0)), day_text(r.newest)))
        .collect();
    let left = state.iter().filter(|((agent, path), e)| chat_record(agent, path) && e.event == "gone").count();
    if left > 0 {
        lines.push(format!("lico: Local LLM chats no longer on this computer: {left} (deleted, or kept on their own computer); the copies made before stay here"));
    }
    lines.push(NOT_COPIED.to_string());
    if let Some(said) = std::fs::read_to_string(dir.join(LAST_PASS)).ok().filter(|t| t.len() < 16 * 1024) {
        lines.extend(said.lines().map(|l| format!("last pass: {l}")));
    }
    lines.push(format!("folder: {}", dir.display()));
    lines
}

struct Args {
    status: bool,
    set_dir: Option<PathBuf>,
    dir: Option<PathBuf>,
    every: Option<u64>,
    dry_run: bool,
    rate: Option<u64>,
    min_free: Option<u64>,
    quiet: Option<i64>,
}

fn parse(args: &[String]) -> Result<Args, ()> {
    let mut a = Args { status: false, set_dir: None, dir: None, every: None, dry_run: false, rate: None, min_free: None, quiet: None };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(());
        match flag.as_str() {
            "--once" => a.every = None,
            "--dry-run" => a.dry_run = true,
            "--status" => a.status = true,
            "--set-dir" => a.set_dir = Some(PathBuf::from(value()?)),
            "--dir" => a.dir = Some(PathBuf::from(value()?)),
            "--every" => a.every = Some(value()?.parse().map_err(|_| ())?),
            "--rate" => a.rate = Some(value()?.parse().map_err(|_| ())?),
            "--min-free" => a.min_free = Some(value()?.parse().map_err(|_| ())?),
            "--quiet" => a.quiet = Some(value()?.parse().map_err(|_| ())?),
            _ => return Err(()),
        }
    }
    Ok(a)
}

/// The command. Exit code: 0 done (also when a pass stopped for space), 1 usage, 2 a failure (no folder set, the folder cannot be made), 3 another pass holds the lock.
pub fn run(args: &[String]) -> i32 {
    let Ok(a) = parse(args) else {
        eprint!("{USAGE}");
        return 1;
    };
    let Some(config) = config_file() else {
        eprintln!("lico archive: no home folder");
        return 2;
    };
    let mut settings = read_settings(&config);
    if let Some(dir) = &a.set_dir {
        if !dir.is_absolute() {
            eprintln!("lico archive: the folder must be an absolute path");
            return 1;
        }
        if let Err(e) = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir) {
            eprintln!("lico archive: the folder cannot be made: {e}");
            return 2;
        }
        settings.dir = Some(dir.clone());
        return match write_settings(&config, &settings) {
            Ok(()) => {
                println!("the archive is kept in {}", dir.display());
                0
            }
            Err(e) => {
                eprintln!("lico archive: the setting cannot be written: {e}");
                2
            }
        };
    }
    let Some(dir) = a.dir.clone().or(settings.dir.clone()) else {
        eprintln!("lico archive: no folder is set; name one with: lico archive --set-dir PATH");
        return 2;
    };
    if a.status {
        for line in status_lines(&dir) {
            println!("{line}");
        }
        return 0;
    }
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute()) else {
        eprintln!("lico archive: no home folder");
        return 2;
    };
    let roots = sources::roots(&home);
    lower_priority();
    loop {
        let cfg = Config {
            dir: dir.clone(),
            quiet_secs: a.quiet.unwrap_or(DEFAULT_QUIET_SECS),
            rate: a.rate.or(settings.rate_mib).unwrap_or(DEFAULT_RATE_MIB) * MIB,
            min_free: a.min_free.or(settings.min_free_gib).unwrap_or(DEFAULT_MIN_FREE_GIB) * GIB,
            now: now_secs(),
            dry_run: a.dry_run,
            free: copy::free_bytes,
            limits: sources::Limits::default(),
        };
        let code = match pass(&cfg, &roots) {
            Ok(report) => {
                let lines = report_lines(&report, a.dry_run);
                for line in &lines {
                    println!("{line}");
                }
                if !a.dry_run && !report.locked {
                    write_last_pass(&dir, cfg.now, &lines);
                }
                if report.locked { 3 } else { 0 }
            }
            Err(e) => {
                eprintln!("lico archive: {e}");
                2
            }
        };
        match a.every {
            Some(secs) if !a.dry_run => std::thread::sleep(std::time::Duration::from_secs(secs.max(60))),
            _ => return code,
        }
    }
}

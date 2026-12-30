//! Is another program writing this chat right now? (`M11-P02`, `M31-P02`, `M31-P02d`, `M31-P02e`) A chat that a Claude Code, Codex or agy process in another terminal is writing must not be resumed from
//! Lico: a running external process is never adopted and nothing is injected into it (SES-07). The provider programs hold no transcript file open, so a chat is live by one of:
//! - `process_has_session`: a same-user `claude`, `codex` or `agy` process that is not one of this host's own agents (the parent chain does not reach this host) names the session id
//!   on its command line, or Claude Code's own record of a process that runs here names it (`held.rs`): a record of the chat's own home, or the record that a Claude process
//!   in the chat's folder keeps in the home its environment names (`M31-P02a`; that is the one thing read of another process's environment, and only of such a process);
//! - `process_in_folder`: such a process runs in the chat's folder and is not known to hold another conversation (by its own record; an agy process by the conversation its
//!   command line names, `started_on`; the shared server of agy, `agy ... serve`, is no conversation of a terminal and is left out). A chat written within the last 180
//!   seconds (`LICO_LIVE_WRITE_SECS` changes it, for the tests) is refused for any such process; an older one only when the process started no later than the chat's last
//!   write (a closed chat older than the process is free);
//! - `recent_write`: the chat was written within those 180 seconds and a writer cannot be ruled out: the process list or the records of its home could not be read whole, its
//!   folder is not known, a process of its provider has a folder or a command line that cannot be read, a record that is counted on another machine or in another namespace
//!   names it, its transcript (for agy the file of the home that lists it, `kept_here`) is not kept on a disk of this machine, or it is of a program whose processes are not looked at. Until `M31-P02` the write alone was enough, so a
//!   chat ended a moment ago could not be continued for three minutes; what cannot be read still never frees a chat.
//!
//! A chat that is open in a tab of Lico is Lico's own and is never "elsewhere"; a remote chat is not looked at. The process list is read from `/proc` (comm first, the rest
//! only for the three program names) and kept for two seconds, and the check is made only for the items of a returned page and for the chat a creation would continue.

#![cfg_attr(windows, allow(dead_code))]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::held::{self, At, Record};
use super::{agy, norm_path, ChatItem};

pub(super) const RECENT_WRITE: &str = "recent_write";
pub(super) const PROCESS_HAS_SESSION: &str = "process_has_session";
pub(super) const PROCESS_IN_FOLDER: &str = "process_in_folder";
/// The programs whose processes are looked at.
const LOOKED_AT: [&str; 3] = ["claude", "codex", "agy"];

#[cfg(not(windows))]
extern "C" {
    fn geteuid() -> u32;
    fn sysconf(name: i32) -> i64;
}

fn write_window_secs() -> i64 {
    static SECS: OnceLock<i64> = OnceLock::new();
    *SECS.get_or_init(|| std::env::var("LICO_LIVE_WRITE_SECS").ok().and_then(|v| v.parse().ok()).filter(|n| *n >= 0).unwrap_or(180))
}

/// One provider process as `/proc` shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Proc {
    pub provider: String,
    pub pid: u32,
    pub cwd: Option<String>,
    pub args: Vec<String>,
    pub start: Option<i64>, // unix seconds
    pub ticks: u64,         // the same start as its stat line has it: with `pid` it tells this process from a later one of the same number
}

/// The provider processes of this machine, and whether the list could be read at all.
#[derive(Default)]
struct Procs {
    list: Vec<Proc>,
    whole: bool,
}

/// What was read about the programs of this machine for the chat that is judged.
pub(super) struct View<'a> {
    pub procs: &'a [Proc],
    pub records: &'a [Record], // Claude Code's own records of the chat's home (`held.rs`)
    pub sure: bool,            // the process list and the records were read whole, and the transcript is kept on a disk of this machine
}

#[cfg(not(windows))]
fn read_small(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut buf = Vec::new();
    std::fs::File::open(path).ok()?.take(8192).read_to_end(&mut buf).ok()?;
    Some(buf)
}

#[cfg(not(windows))]
fn boot_time() -> Option<i64> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    text.lines().find_map(|l| l.strip_prefix("btime ")).and_then(|v| v.trim().parse().ok())
}

/// `(parent, start time in clock ticks since boot, ending)` out of a `/proc/<pid>/stat` line (the name in parentheses may hold spaces: the fields count from the last `)`). A process
/// that has ended and only waits to be collected is none. One that is `ending` (the kernel's `PF_EXITING`) has already lost its folder and its command line and gives back its memory,
/// which takes a tenth of a second for a large one (M33-P10).
#[cfg_attr(windows, allow(dead_code))]
fn stat_line(text: &str) -> Option<(u32, u64, bool)> {
    const PF_EXITING: u64 = 4;
    let fields: Vec<&str> = text[text.rfind(')')? + 1..].split_whitespace().collect();
    if matches!(*fields.first()?, "Z" | "X") {
        return None;
    }
    Some((fields.get(1)?.parse().ok()?, fields.get(19)?.parse().ok()?, fields.get(6)?.parse::<u64>().ok()? & PF_EXITING != 0))
}

fn stat_read(pid: u32) -> Option<(u32, u64, bool)> {
    #[cfg(windows)]
    {
        let _ = pid;
        return None;
    }
    #[cfg(not(windows))]
    stat_line(&String::from_utf8_lossy(&read_small(Path::new(&format!("/proc/{pid}/stat")))?))
}

/// The parent and the start of a process that still runs: one that has ended or is ending writes nothing.
fn stat_of(pid: u32) -> Option<(u32, u64)> {
    stat_read(pid).filter(|(_, _, ending)| !ending).map(|(parent, ticks, _)| (parent, ticks))
}

/// Whether the parent chain of `pid` reaches `host`: such a process is one of this host's own agents.
fn is_ours(pid: u32, host: u32) -> bool {
    let mut at = pid;
    for _ in 0..64 {
        if at == host {
            return true;
        }
        match stat_read(at) {
            Some((parent, ..)) if parent > 1 && parent != at => at = parent,
            _ => return false,
        }
    }
    false
}

/// The same-user `claude`, `codex` and `agy` processes that run and are not this host's own.
fn read_procs() -> Procs {
    #[cfg(windows)]
    {
        return Procs::default(); // fail-closed: Windows has no /proc cwd/cmdline inspection, so recent writes stay guarded
    }
    #[cfg(not(windows))]
    {
        let (host, me) = (std::process::id(), unsafe { geteuid() });
        let (tick, boot) = (unsafe { sysconf(2) }.max(1), boot_time());
        let mut list = Vec::new();
        let Ok(dir) = std::fs::read_dir("/proc") else { return Procs::default() };
        for entry in dir.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            let Some(comm) = read_small(&entry.path().join("comm")) else { continue };
            let provider = String::from_utf8_lossy(&comm).trim().to_string();
            if !LOOKED_AT.contains(&provider.as_str()) {
                continue;
            }
            if lico_os::unix::fs::MetadataExt::uid(&match entry.metadata() { Ok(m) => m, Err(_) => continue }) != me || is_ours(pid, host) {
                continue;
            }
            let Some((_, ticks)) = stat_of(pid) else { continue };
            let cwd = std::fs::read_link(entry.path().join("cwd")).ok().map(|p| p.to_string_lossy().into_owned());
            let args: Vec<String> = read_small(&entry.path().join("cmdline")).map(|b| b.split(|c| *c == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect()).unwrap_or_default();
            if (cwd.is_none() || args.is_empty()) && stat_of(pid).map(|(_, again)| again) != Some(ticks) {
                continue; // it ended while it was read: not a process whose folder cannot be read
            }
            if !a_writer(&provider, &args) {
                continue;
            }
            list.push(Proc { provider, pid, cwd, args, start: boot.map(|boot| boot + (ticks as i64) / tick), ticks });
        }
        Procs { list, whole: true }
    }
}

fn procs() -> Arc<Procs> {
    static CACHE: Mutex<Option<(Instant, Arc<Procs>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap();
    if let Some((at, list)) = cache.as_ref() {
        if at.elapsed().as_secs() < 2 {
            return list.clone();
        }
    }
    let list = Arc::new(read_procs());
    *cache = Some((Instant::now(), list.clone()));
    list
}

/// Whether a process of `provider` with these arguments can write a conversation of a terminal: every one, but the shared server of agy (`agy ... serve`).
fn a_writer(provider: &str, args: &[String]) -> bool {
    provider != "agy" || !args.iter().any(|a| a == "serve")
}

/// The conversation an agy process was started on, when its command line names one (`--conversation ID`, `--resume ID`, `-r ID`, or the same with `=`).
fn started_on(proc: &Proc) -> Option<&str> {
    const FLAGS: [&str; 3] = ["--conversation", "--resume", "-r"];
    if proc.provider != "agy" {
        return None;
    }
    for (i, a) in proc.args.iter().enumerate() {
        match a.split_once('=') {
            Some((flag, id)) if FLAGS.contains(&flag) => return Some(id),
            None if FLAGS.contains(&a.as_str()) => return proc.args.get(i + 1).map(String::as_str),
            _ => {}
        }
    }
    None
}

fn names(proc: &Proc, session: &str) -> bool {
    proc.args.iter().any(|a| a == session || a.strip_suffix(session).is_some_and(|head| head.ends_with('=')))
}

/// The on-disk mtime of `item`'s transcript file when available, falling back to `item.updated_at`.
/// Keeps live-write detection accurate even when `updated_at` reflects the last spoken message timestamp.
fn written_at(item: &ChatItem) -> i64 {
    item.file
        .as_deref()
        .and_then(|f| std::fs::symlink_metadata(f).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(item.updated_at as i64)
}

/// Why `item` is thought to be written by another program, if it is (see the top of this file).
pub(super) fn judge(item: &ChatItem, now: i64, view: &View) -> Option<&'static str> {
    if item.open_session.is_some() || item.ssh_host.is_some() || !item.recorded {
        return None;
    }
    let session = item.provider_session.as_str();
    let mine = || view.procs.iter().filter(|p| p.provider == item.provider);
    let runs = |r: &&Record| r.at == At::Runs;
    if view.records.iter().filter(runs).any(|r| r.session == session) || mine().any(|p| names(p, session)) {
        return Some(PROCESS_HAS_SESSION);
    }
    let written = written_at(item);
    let fresh = now - written <= write_window_secs();
    let folder = item.cwd.as_deref().map(norm_path);
    // no record of a running process names this chat (above), so a process that has one holds another conversation
    let holds_another = |p: &Proc| view.records.iter().filter(runs).any(|r| r.pid == p.pid) || started_on(p).is_some_and(|id| id != session);
    let in_folder = |p: &Proc| folder.is_some() && p.cwd.as_deref().map(norm_path) == folder && !holds_another(p) && (fresh || p.start.map_or(true, |s| written + 2 >= s));
    if mine().any(in_folder) {
        return Some(PROCESS_IN_FOLDER);
    }
    let looked_at = LOOKED_AT.contains(&item.provider.as_str());
    let told_elsewhere = view.records.iter().any(|r| r.at == At::Elsewhere && r.session == session);
    let ruled_out = view.sure && looked_at && folder.is_some() && !told_elsewhere && !mine().any(|p| p.cwd.is_none() || p.args.is_empty());
    (fresh && !ruled_out).then_some(RECENT_WRITE)
}

/// The Claude home of the process `proc`, as its environment says it (`held::home_of`). A process keeps the environment it was started with, so each is asked once and the
/// answer is kept while the process is in the list `alive`; an answer is not kept when the process ended while it was asked.
fn home_of(proc: &Proc, alive: &[Proc]) -> Option<PathBuf> {
    static KNOWN: Mutex<Vec<((u32, u64), Option<PathBuf>)>> = Mutex::new(Vec::new());
    let (mut known, of) = (KNOWN.lock().unwrap(), (proc.pid, proc.ticks));
    known.retain(|(of, _)| alive.iter().any(|p| (p.pid, p.ticks) == *of));
    if let Some((_, home)) = known.iter().find(|(key, _)| *key == of) {
        return home.clone();
    }
    let runs = || stat_of(proc.pid).map(|(_, ticks)| ticks) == Some(proc.ticks);
    let home = runs().then(|| held::home_of(proc.pid)).filter(|_| runs())?;
    known.push((of, home.clone()));
    home
}

/// Whether the chat is kept on a disk of this machine: by its transcript, and a conversation of agy, which has no transcript of its own in the list, by the file of the
/// person's home that lists it (`agy.rs`). Until `M31-P02e` a conversation of agy was never known to be kept here, so one written a moment ago was refused whoever ran.
fn kept_here(item: &ChatItem) -> bool {
    match item.provider.as_str() {
        "agy" => agy::home().is_some_and(|home| held::kept_here(&agy::history_path(&home))),
        _ => item.file.as_deref().is_some_and(held::kept_here),
    }
}

/// Fill `live` of the items: the process list is read once for all of them, the records once for each home, and where a transcript is kept only for a chat written a moment ago.
/// A Claude process in the folder of a chat whose record is not in the chat's home is asked for its own record in the home it uses, once for all the items.
pub(super) fn mark(items: &mut [ChatItem]) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut list: Option<Arc<Procs>> = None;
    let mut homes: Vec<(PathBuf, (Vec<Record>, bool))> = Vec::new();
    let mut theirs: Vec<(u32, Option<Record>)> = Vec::new();
    for item in items.iter_mut() {
        if item.open_session.is_some() || item.ssh_host.is_some() || !item.recorded {
            item.live = None;
            continue;
        }
        let seen = list.get_or_insert_with(procs).clone();
        let at = item.file.as_deref().and_then(|f| held::sessions_dir(&item.provider, f)).map(|dir| match homes.iter().position(|(known, _)| *known == dir) {
            Some(at) => at,
            None => {
                let host = std::process::id();
                let read = held::read(&dir, held::domain(), &|pid| stat_of(pid).map(|(_, ticks)| ticks), &|pid| is_ours(pid, host));
                homes.push((dir, read));
                homes.len() - 1
            }
        });
        let (records, read): (&[Record], bool) = at.map_or((&[], true), |at| (&homes[at].1 .0, homes[at].1 .1));
        let folder = item.cwd.as_deref().map(norm_path).filter(|_| item.provider == "claude");
        let mut with_theirs: Vec<Record> = Vec::new();
        for proc in seen.list.iter().filter(|p| folder.is_some() && p.provider == "claude" && p.cwd.as_deref().map(norm_path) == folder) {
            if records.iter().any(|r| r.at == At::Runs && r.pid == proc.pid) {
                continue; // its record is in the chat's own home: nothing more is asked of it
            }
            let known = theirs.iter().position(|(pid, _)| *pid == proc.pid).unwrap_or_else(|| {
                theirs.push((proc.pid, home_of(proc, &seen.list).and_then(|home| held::of_process(&home, proc.pid, proc.ticks, held::domain()))));
                theirs.len() - 1
            });
            with_theirs.extend(theirs[known].1.clone());
        }
        let records = if with_theirs.is_empty() {
            records
        } else {
            with_theirs.extend_from_slice(records);
            &with_theirs
        };
        let fresh = now - written_at(item) <= write_window_secs();
        let sure = seen.whole && read && (!fresh || kept_here(item));
        item.live = judge(item, now, &View { procs: &seen.list, records, sure });
    }
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/live__tests.rs"]
mod tests;

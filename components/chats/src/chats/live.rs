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
mod tests {
    use super::*;

    fn item(session: &str, folder: &str, written: i64) -> ChatItem {
        ChatItem {
            provider: "claude".into(),
            provider_session: session.into(),
            account: Some("a1".into()),
            account_label: None,
            ssh_host: None,
            cwd: Some(folder.into()),
            global: false,
            title: session.into(),
            updated_at: written as u64,
            open_session: None,
            open_state: None,
            file: None,
            turns: None,
            recorded: true,
            live: None,
            subagents: 0,
            deleted: false,
        }
    }

    fn proc(cwd: Option<&str>, args: &[&str], start: Option<i64>) -> Proc {
        Proc { provider: "claude".into(), pid: 0, cwd: cwd.map(str::to_string), args: args.iter().map(|a| a.to_string()).collect(), start, ticks: 0 }
    }

    fn record(session: &str, pid: u32, at: At) -> Record {
        Record { session: session.into(), pid, at }
    }

    /// Everything was read whole and the transcript is kept here.
    fn seen<'a>(procs: &'a [Proc], records: &'a [Record]) -> View<'a> {
        View { procs, records, sure: true }
    }

    const NOW: i64 = 1_000_000;

    #[test]
    fn a_chat_is_live_by_a_process_that_names_it_or_by_a_process_in_its_folder_since_before_its_last_write() {
        assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&[], &[])), None);
        let by_id = [proc(Some("/elsewhere"), &["claude", "--resume", "c1"], Some(NOW - 100))];
        assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&by_id, &[])), Some(PROCESS_HAS_SESSION));
        assert_eq!(judge(&item("c2", "/w", NOW - 3600), NOW, &seen(&by_id, &[])), None, "it names another chat");
        let joined = [proc(Some("/elsewhere"), &["claude", "--resume=c1"], None)];
        assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&joined, &[])), Some(PROCESS_HAS_SESSION));
        let in_folder = [proc(Some("/w/"), &["claude"], Some(NOW - 600))];
        assert_eq!(judge(&item("c1", "/w", NOW - 300), NOW, &seen(&in_folder, &[])), Some(PROCESS_IN_FOLDER), "written after the process started");
        assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&in_folder, &[])), None, "a closed chat older than the process is free");
        assert_eq!(judge(&item("c1", "/other", NOW - 300), NOW, &seen(&in_folder, &[])), None, "another folder");
    }

    #[test]
    fn a_chat_written_a_moment_ago_is_free_at_once_when_no_program_can_be_its_writer_and_refused_while_one_can() {
        let fresh = item("c1", "/w", NOW - 5);
        assert_eq!(judge(&fresh, NOW, &seen(&[], &[])), None, "its writer has ended: no wait");
        let elsewhere = [proc(Some("/elsewhere"), &["claude"], Some(NOW - 600))];
        assert_eq!(judge(&fresh, NOW, &seen(&elsewhere, &[])), None, "a process of another folder is not its writer");
        let started_after = [proc(Some("/w"), &["claude", "-c"], Some(NOW - 2))];
        assert_eq!(judge(&fresh, NOW, &seen(&started_after, &[])), Some(PROCESS_IN_FOLDER), "a process of its folder, whenever it started");
        assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&started_after, &[])), None, "and an old chat is free of a process that started later");
        assert_eq!(judge(&fresh, NOW, &View { sure: false, ..seen(&[], &[]) }), Some(RECENT_WRITE), "something could not be read");
        let unreadable = [proc(None, &["claude"], Some(NOW - 600))];
        assert_eq!(judge(&fresh, NOW, &seen(&unreadable, &[])), Some(RECENT_WRITE), "a process whose folder cannot be read");
        assert_eq!(judge(&fresh, NOW, &seen(&[proc(Some("/elsewhere"), &[], None)], &[])), Some(RECENT_WRITE), "a process whose command line cannot be read");
        assert_eq!(judge(&item("c1", "/w", NOW - 300), NOW, &seen(&unreadable, &[])), None, "what cannot be read never makes an older chat live");
        let mut nowhere = item("c1", "/w", NOW - 5);
        nowhere.cwd = None;
        assert_eq!(judge(&nowhere, NOW, &seen(&[], &[])), Some(RECENT_WRITE), "its folder is not known");
        let other = ChatItem { provider: "another".into(), ..item("c1", "/w", NOW - 5) };
        assert_eq!(judge(&other, NOW, &seen(&[], &[])), Some(RECENT_WRITE), "a program whose processes are not looked at");
    }

    #[test]
    fn an_agy_process_holds_the_conversation_it_was_started_on_or_any_of_its_folder_when_it_names_none() {
        let agy = |args: &[&str], start| [Proc { provider: "agy".into(), ..proc(Some("/w"), args, Some(start)) }];
        let chat = |session: &str, written| ChatItem { provider: "agy".into(), ..item(session, "/w", written) };
        let quiet = chat("c1", NOW - 3600);
        assert_eq!(judge(&quiet, NOW, &seen(&agy(&["agy"], NOW - 7200), &[])), Some(PROCESS_IN_FOLDER), "a terminal of its folder that names no conversation and was there at its last write: it may be the writer, however long it is quiet");
        assert_eq!(judge(&quiet, NOW, &seen(&agy(&["agy"], NOW - 60), &[])), None, "a terminal started after its last write holds a newer one");
        for named in [&["agy", "--conversation", "c1"][..], &["agy", "--conversation=c1"], &["agy", "-r", "c1"]] {
            assert_eq!(judge(&quiet, NOW, &seen(&agy(named, NOW - 60), &[])), Some(PROCESS_HAS_SESSION), "{named:?}");
        }
        assert_eq!(judge(&quiet, NOW, &seen(&agy(&["agy", "--resume", "c2"], NOW - 7200), &[])), None, "a terminal that was started on another conversation holds that one");
        assert_eq!(judge(&chat("c1", NOW - 5), NOW, &seen(&[], &[])), None, "the program is looked at, so a chat it ended a moment ago is free at once");
        let words = |args: &[&str]| args.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert!(a_writer("agy", &words(&["agy", "acp"])) && a_writer("claude", &words(&["claude", "serve"])) && !a_writer("agy", &words(&["agy", "x", "serve"])), "the shared server of agy is no terminal");
    }

    #[test]
    fn the_programs_own_record_names_the_chat_a_process_holds_and_frees_the_others_of_its_folder() {
        let mut in_folder = [proc(Some("/w"), &["claude"], Some(NOW - 600))];
        in_folder[0].pid = 41;
        let holds = [record("c1", 41, At::Runs)];
        assert_eq!(judge(&item("c1", "/elsewhere", NOW - 3600), NOW, &seen(&[], &holds)), Some(PROCESS_HAS_SESSION), "named by the record of a running process");
        assert_eq!(judge(&item("c2", "/w", NOW - 5), NOW, &seen(&in_folder, &holds)), None, "the process of its folder holds another conversation");
        assert_eq!(judge(&item("c2", "/w", NOW - 300), NOW, &seen(&in_folder, &holds)), None);
        let of_another = [record("c1", 42, At::Runs)];
        assert_eq!(judge(&item("c2", "/w", NOW - 5), NOW, &seen(&in_folder, &of_another)), Some(PROCESS_IN_FOLDER), "a record of another process says nothing of this one");
        let left_behind = [record("c1", 41, At::Ended)];
        assert_eq!(judge(&item("c1", "/w", NOW - 5), NOW, &seen(&[], &left_behind)), None, "the record of a process that has ended holds nothing");
        assert_eq!(judge(&item("c2", "/w", NOW - 5), NOW, &seen(&in_folder, &left_behind)), Some(PROCESS_IN_FOLDER), "and frees nothing");
        let far = [record("c1", 0, At::Elsewhere)];
        assert_eq!(judge(&item("c1", "/w", NOW - 5), NOW, &seen(&[], &far)), Some(RECENT_WRITE), "held where it cannot be seen: the write still refuses");
        assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&[], &far)), None, "and an old record of elsewhere does not hold it for ever");
        assert_eq!(judge(&item("c2", "/w", NOW - 5), NOW, &seen(&[], &far)), None, "it names another chat");
    }

    #[test]
    fn a_chat_of_ours_or_a_remote_one_is_never_judged_and_the_other_provider_says_nothing() {
        let mut ours = item("c1", "/w", NOW - 5);
        ours.open_session = Some("s1".into());
        assert_eq!(judge(&ours, NOW, &View { sure: false, ..seen(&[], &[]) }), None);
        let mut remote = item("c1", "/w", NOW - 5);
        remote.ssh_host = Some("gpu".into());
        assert_eq!(judge(&remote, NOW, &View { sure: false, ..seen(&[], &[]) }), None);
        let codex = [Proc { provider: "codex".into(), ..proc(Some("/w"), &[], None) }];
        assert_eq!(judge(&item("c1", "/w", NOW - 300), NOW, &seen(&codex, &[])), None, "a process of the other provider says nothing");
        assert_eq!(judge(&item("c1", "/w", NOW - 5), NOW, &seen(&codex, &[])), None, "not even one that cannot be read");
        let unknown_start = [proc(Some("/w"), &["claude"], None)];
        assert_eq!(judge(&item("c1", "/w", NOW - 3600), NOW, &seen(&unknown_start, &[])), Some(PROCESS_IN_FOLDER), "start unknown: the cautious side");
    }

    #[test]
    fn the_stat_line_is_read_from_the_last_parenthesis() {
        let (parent, _) = stat_of(std::process::id()).expect("own stat");
        assert!(parent >= 1);
    }

    #[test]
    fn a_program_that_is_ending_is_not_one_whose_folder_cannot_be_read() {
        let line = |state: &str, flags: u64| format!("77 (my (odd) claude) {state} 12 77 77 0 -1 {flags} 0 0 0 0 0 0 0 0 20 0 1 0 5150 0 0");
        assert_eq!(stat_line(&line("S", 0x40_0000)), Some((12, 5150, false)));
        assert_eq!(stat_line(&line("R", 0x40_0004)), Some((12, 5150, true)), "it gives back its memory");
        assert_eq!(stat_line(&line("Z", 0x40_0004)), None, "it only waits to be collected");
        assert_eq!(stat_line("77 (claude) S 12"), None, "a line that is cut");
        assert!(stat_of(std::process::id()).is_some(), "this test runs");
    }
}

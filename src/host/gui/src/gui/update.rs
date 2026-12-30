//! The window brings the host to its own build and keeps the sessions (M02-P01-S04).
//!
//! A host of another build than the window is replaced by the window itself, with or without sessions: wait for what is running (a turn up to a
//! minute, a sign-in up to five), stop the old host over its own socket (never by process name), start one of this build, and resume the provider
//! sessions that were alive under a new generation; one whose turn was cut is told to go on (M31-P07l). What the person reads is a header line: what was done, and anything that was not restored.
//! A host that can become another build in place (`renews` in its status, M31-P12) is asked for that instead: nothing is waited for but a sign-in, the programs go on, and only one that
//! could not go over is resumed.
//! The work is done on a thread of its own, so a waiting turn never keeps the window from showing.

use std::io::{BufRead, BufReader, Write};
use lico_os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

pub(super) enum Update {
    /// Progress: the work goes on.
    Line(String),
    /// The last word when nothing was replaced and nothing more will happen.
    Stopped(String),
    /// A host of this build answers on the socket now: connect again; the line says what was done.
    Replaced(String),
}

extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
    fn getpid() -> i32;
    fn getpgrp() -> i32;
}

const STATUS: &str = "{\"op\":\"status\"}";

/// With LICO_UPDATE_TRACE set (the tests do) every decision of this window about the host is appended, with the time, to that file: a failure of a
/// race between windows then explains itself. Nothing is written otherwise.
pub(super) fn trace(line: &str) {
    let Some(path) = std::env::var_os("LICO_UPDATE_TRACE") else { return };
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} pid {} {line}", millis % 1_000_000, std::process::id());
    }
}

fn describe(status: &Option<Value>) -> String {
    status.as_ref().map_or("no answer".to_string(), |s| format!("pid {} build {}", s["pid"], s["build"]))
}

/// One request on a connection of its own; the reply, or None when the host does not answer in time.
pub(super) fn call(socket: &str, request: &str, timeout: Duration) -> Option<Value> {
    let mut conn = UnixStream::connect(socket).ok()?;
    conn.set_read_timeout(Some(timeout)).ok()?;
    conn.write_all(format!("{request}\n").as_bytes()).ok()?;
    for line in BufReader::new(conn).lines().map_while(Result::ok) {
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if v.get("ok").is_some() {
                return Some(v);
            }
        }
    }
    None
}

fn status_of(socket: &str) -> Option<Value> {
    call(socket, STATUS, Duration::from_secs(3)).filter(|v| v["ok"] == json!(1))
}

/// The host's status when it runs another build than this window (an old host without a build id counts as another one), else None.
pub(super) fn stale(socket: &str) -> Option<Value> {
    let seen = status_of(socket);
    trace(&format!("window start: host status {}; this window is build {}", describe(&seen), lico_host::core::build_id()));
    seen.filter(|s| s["build"].as_str() != Some(lico_host::core::build_id()))
}

/// How long a running turn and a sign-in are waited for. The environment shortens them for the tests only.
fn limits() -> (Duration, Duration) {
    let millis = |name: &str, default: u64| Duration::from_millis(std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default));
    (millis("LICO_UPDATE_TURN_WAIT_MS", 60_000), millis("LICO_UPDATE_LOGIN_WAIT_MS", 300_000))
}

fn provider_sessions(status: &Value) -> impl Iterator<Item = &Value> {
    status["sessions"].as_array().into_iter().flatten().filter(|s| s["provider"].is_string())
}

/// A session that is in the middle of something: a turn is running or an approval is waiting for an answer.
fn in_the_middle(entry: &Value) -> bool {
    entry["state"] == json!("running") && (entry["activity"] == json!("working") || entry["approvals"].as_array().map_or(false, |a| !a.is_empty()))
}

/// The host that was asked to stop has ended when nothing listens, or when what answers is another process: another window's new host can come up on the same
/// path before this one has looked, so an empty socket is not something to wait for.
fn gone(socket: &str, old: Option<u64>, within: Duration) -> bool {
    let from = Instant::now();
    loop {
        if UnixStream::connect(socket).is_err() {
            return true;
        }
        if let Some(old) = old {
            if status_of(socket).map_or(false, |s| s["pid"].as_u64() != Some(old)) {
                return true;
            }
        }
        if from.elapsed() >= within {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// How the old host came to an end.
enum Stopped {
    /// This window ended it, so this window resumes the sessions.
    Here,
    /// Another window got there first (its stop was seen: `build_changed`, `stopping`, or the pid and build changed): nothing to resume from here.
    Elsewhere,
    /// The host ended without an answer and nothing listens any more: it may have crashed, or another window stopped it; nothing to resume from here.
    Ended,
    Failed(String),
}

/// Ended by the pid its own status named, after a fresh answer of the host confirmed that the number is still its.
fn end_by_pid(socket: &str, pid: u64) -> bool {
    status_of(socket).map_or(false, |s| s["pid"].as_u64() == Some(pid)) && unsafe { kill(pid as i32, 15) } == 0
}

fn stop(socket: &str, status: &Value) -> Stopped {
    let build = status["build"].as_str().map(str::to_string);
    let pid = status["pid"].as_u64();
    let request = |with_build: bool| match (&build, with_build) {
        (Some(b), true) => json!({"op": "host.stop", "force": true, "build": b}).to_string(),
        _ => json!({"op": "host.stop", "force": true}).to_string(),
    };
    let mut reply = call(socket, &request(true), Duration::from_secs(5));
    trace(&format!("host.stop with build {:?} answered {}", build, reply.as_ref().map_or("nothing".to_string(), |r| r.to_string())));
    if reply.as_ref().map_or(false, |r| r["error"] == json!("bad_request")) && build.is_some() {
        // a host that knows host.stop but not the build field: asked again without it, once the status confirms it is still the host that was seen
        let again = status_of(socket);
        if again.as_ref().map(|s| (s["pid"].as_u64(), s["build"].as_str().map(str::to_string))) != Some((pid, build.clone())) {
            return Stopped::Elsewhere;
        }
        reply = call(socket, &request(false), Duration::from_secs(5));
    }
    match reply {
        Some(r) if r["ok"] == json!(1) => {
            if gone(socket, pid, Duration::from_secs(3)) {
                Stopped::Here
            } else {
                Stopped::Failed(format!("its process {} did not end", pid.map_or("?".to_string(), |p| p.to_string())))
            }
        }
        Some(r) if matches!(r["error"].as_str(), Some("build_changed" | "stopping")) => Stopped::Elsewhere,
        other => {
            // host.stop is not understood (a host older than that call), or the host does not answer: it is ended once by the pid it reported
            trace(&format!("host.stop was not accepted ({}); nothing listens: {}", other.as_ref().map_or("no answer".to_string(), |r| r.to_string()), UnixStream::connect(socket).is_err()));
            // No answer at all: the host died on the request, or is dying, or does not answer. The kernel closes its socket only when the process is gone, so
            // for a moment after the request it can still be listening; that moment is waited for (this runs on the worker thread, the window is not held),
            // and so is another host that already answers where this one was. What stays after the wait is ended by its pid.
            if other.is_none() && gone(socket, pid, Duration::from_secs(3)) {
                return Stopped::Ended;
            }
            match pid {
                Some(pid) if end_by_pid(socket, pid) => {
                    if gone(socket, Some(pid), Duration::from_secs(3)) {
                        Stopped::Here
                    } else {
                        Stopped::Failed(format!("its process {pid} did not end"))
                    }
                }
                Some(pid) => Stopped::Failed(format!("it did not answer host.stop and its process {pid} could not be ended")),
                None => Stopped::Failed("it did not answer host.stop and did not name its process".to_string()),
            }
        }
    }
}

/// A child of the old host as it was before the stop: the start time tells a pid that is reused later from the same process, and `leader` says
/// whether it led its own process group (a provider does: its helpers are in that group).
struct Child {
    pid: u64,
    start: String,
    leader: bool,
}

/// The direct children of a process.
fn children_of(parent: u64) -> Vec<Child> {
    let mut found = Vec::new();
    #[cfg(windows)]
    {
        for (pid, ppid, _) in lico_os::sys::processes() {
            if ppid as u64 == parent && pid != 0 {
                if let Some(start) = lico_os::sys::start_time(pid) {
                    found.push(Child { pid: pid as u64, leader: true, start });
                }
            }
        }
        return found;
    }
    #[cfg(not(windows))]
    {
        for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u64>().ok()) else { continue };
            if let Some(stat) = stat_of(pid) {
                if stat.ppid == parent {
                    found.push(Child { pid, leader: stat.pgrp == pid, start: stat.start });
                }
            }
        }
        found
    }
}

#[cfg(not(windows))]
struct Stat {
    ppid: u64,
    pgrp: u64,
    start: String,
}

/// The parent, the process group and the start time of a process; the fields are counted after the last `)` because the name may hold spaces and brackets.
#[cfg(not(windows))]
fn stat_of(pid: u64) -> Option<Stat> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = stat.rsplit_once(") ")?.1;
    let fields: Vec<&str> = rest.split(' ').collect();
    if fields.first() == Some(&"Z") {
        return None; // gone but not yet reaped
    }
    Some(Stat { ppid: fields.get(1)?.parse().ok()?, pgrp: fields.get(2)?.parse().ok()?, start: fields.get(19)?.to_string() })
}

/// What the old host left running: the children that are still the same process, and every process in a group that one of them led. The old
/// build's providers die with their host (parent-death signal) and leave their helpers, in the dead leader's group, behind; a group id cannot be
/// reused while a member lives, so the scan names exactly those helpers. Never a group that no child led, never the window's own.
fn left_of(children: &[Child]) -> Vec<u64> {
    #[cfg(windows)]
    {
        let own = std::process::id() as u64;
        return children.iter().filter(|c| c.pid > 1 && c.pid != own && lico_os::sys::start_time(c.pid as u32).as_deref() == Some(c.start.as_str())).map(|c| c.pid).collect();
    }
    #[cfg(not(windows))]
    {
        let own = unsafe { getpid() } as u64;
        let own_group = unsafe { getpgrp() } as u64;
        let leaders: Vec<u64> = children.iter().filter(|c| c.leader && c.pid > 1 && c.pid != own_group).map(|c| c.pid).collect();
        let mut found = Vec::new();
        for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u64>().ok()) else { continue };
            let Some(stat) = stat_of(pid) else { continue };
            if pid <= 1 || pid == own {
                continue;
            }
            let child = children.iter().find(|c| c.pid == pid);
            // a child is the same process only with the same start time; a member of a led group is a helper
            if child.map_or(leaders.contains(&stat.pgrp), |c| c.start == stat.start) {
                found.push(pid);
            }
        }
        found
    }
}

/// Ask what the old host left running to end, then force it after two seconds, so nothing of the old host meets the session that resumes.
/// Each process is signalled by its own pid; whatever could not be ended is returned, to be named in the line.
fn end_leftovers(children: &[Child]) -> Vec<u64> {
    for signal in [15, 9] {
        let running = left_of(children);
        if running.is_empty() {
            return running;
        }
        for pid in running {
            unsafe { kill(pid as i32, signal) };
        }
        let from = Instant::now();
        while !left_of(children).is_empty() && from.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    left_of(children) // what could not be ended: named in the line
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn why(error: &str) -> &str {
    match error {
        "bad_request" => "it has no conversation to resume yet",
        "stale_generation" => "it changed meanwhile",
        "unknown_session" => "the new host does not know it",
        other => lico_gui_primitives::words::known(other).unwrap_or(other),
    }
}

/// The provider sessions that were running are resumed one by one, each with the generation the new host reports. One of `cut` was in the middle of a turn: the
/// host tells it to go on. Returns (resumed, failures, told to go on).
fn resume(socket: &str, alive: &[String], cut: &[String]) -> (usize, Vec<String>, usize) {
    let (mut resumed, mut told) = (0, 0);
    let mut failures = Vec::new();
    let Some(now) = status_of(socket) else { return (0, vec!["the new host does not answer".to_string()], 0) };
    for id in alive {
        let Some(entry) = provider_sessions(&now).find(|e| e["session"].as_str() == Some(id.as_str())) else {
            failures.push(why("unknown_session").to_string());
            continue;
        };
        match entry["state"].as_str() {
            Some("disconnected") => {
                let mut request = json!({"op": "session.resume", "session": id, "generation": entry["generation"], "via": "gui:auto"});
                if cut.contains(id) {
                    request["carry_on"] = json!(true);
                }
                match call(socket, &request.to_string(), Duration::from_secs(30)) {
                    Some(r) if r["ok"] == json!(1) => {
                        resumed += 1;
                        told += usize::from(cut.contains(id));
                    }
                    Some(r) => failures.push(why(r["error"].as_str().unwrap_or("unknown")).to_string()),
                    None => failures.push("the new host did not answer".to_string()),
                }
            }
            Some("running") => resumed += 1, // already back
            _ => failures.push(why("exited").to_string()),
        }
    }
    (resumed, failures, told)
}

/// Whether the host can become another build in place.
fn renews(status: &Value) -> bool {
    status["renews"] == json!(1)
}

/// What came of the request that the host becomes this build.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Renewed {
    /// It answers as this build.
    Here,
    /// Another window got there first.
    Elsewhere,
    /// It could not, and has ended: this window starts one and resumes the sessions.
    Ended,
    /// It refused, or it goes on as the build it was: it is stopped and another one started, as before.
    Not,
}

fn renew(socket: &str, was: &str, exe: &str, ours: &str) -> Renewed {
    let reply = call(socket, &json!({"op": "host.renew", "build": was, "exe": exe, "to": ours}).to_string(), Duration::from_secs(15));
    trace(&format!("host.renew answered {}", reply.as_ref().map_or("nothing".to_string(), |r| r.to_string())));
    let here = match reply {
        Some(r) if r["ok"] == json!(1) => true,
        Some(r) if matches!(r["error"].as_str(), Some("build_changed" | "stopping")) => false,
        _ => return Renewed::Not,
    };
    // the socket stays open all the while: a status asked in the middle is answered by the new build
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(40) {
        match status_of(socket) {
            Some(s) if s["build"].as_str() == Some(ours) => return if here { Renewed::Here } else { Renewed::Elsewhere },
            Some(_) if from.elapsed() > Duration::from_secs(5) => break, // its doors were not shut, or it came back as what it was
            None if UnixStream::connect(socket).is_err() => return if here { Renewed::Ended } else { Renewed::Not },
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    Renewed::Not
}

/// The word for the person after a renewal: `kept` sessions never stopped, and what `resume` did with the others.
fn renewed_line(was: Option<&str>, kept: usize, (resumed, failures, _): &(usize, Vec<String>, usize)) -> String {
    let mut line = format!("Updated the host ({}); {} {} on", lico_host::ident::builds(was), plural(kept, "session"), if kept == 1 { "goes" } else { "go" });
    let again = resumed.saturating_sub(kept);
    if again > 0 {
        line.push_str(&format!("; {} started again", plural(again, "session")));
    }
    if !failures.is_empty() {
        let mut reasons: Vec<&str> = failures.iter().map(String::as_str).collect();
        reasons.dedup();
        line.push_str(&format!("; {} could not be resumed ({})", failures.len(), reasons.join(", ")));
    }
    line.push('.');
    line
}

/// Replace the host that `seen` describes. `tell` reports to the window (it is called from this thread).
pub(super) fn run(socket: &str, seen: Value, start_host: &dyn Fn() -> Result<String, String>, report: &dyn Fn(Update)) {
    let tell = &|update: Update| {
        trace(&match &update {
            Update::Line(line) => format!("line: {line}"),
            Update::Stopped(line) => format!("stopped: {line}"),
            Update::Replaced(line) => format!("replaced: {line}"),
        });
        report(update)
    };
    let ours = lico_host::core::build_id();
    trace(&format!("worker: replacing {}", describe(&Some(seen.clone()))));
    let (turn_limit, login_limit) = limits();
    let began = Instant::now();
    let mut status = seen;
    let mut turn_since: Option<Instant> = None;
    let mut said = String::new();
    let mut say = |line: &str| {
        if said != line {
            said = line.to_string();
            tell(Update::Line(line.to_string()));
        }
    };
    let end = |line: &str| tell(Update::Stopped(line.to_string()));
    // 1. what is running is waited for: a turn for a limited time, a sign-in is never ended
    loop {
        let logins = status["logins_running"].as_u64().unwrap_or(0);
        if !renews(&status) && provider_sessions(&status).any(in_the_middle) {
            turn_since.get_or_insert_with(Instant::now);
        } else {
            turn_since = None;
        }
        if logins == 0 && turn_since.map_or(true, |t| t.elapsed() >= turn_limit) {
            break;
        }
        if logins > 0 && began.elapsed() >= login_limit {
            end("The host runs an older build and was not replaced: a sign-in was still in progress. Finish or cancel it, close every Lico window and run: lico host stop");
            return;
        }
        say(if logins > 0 { "Updating the host after the sign-in in progress..." } else { "Updating the host after the running turn..." });
        std::thread::sleep(Duration::from_millis(500));
        match status_of(socket) {
            Some(s) if s["build"].as_str() == Some(ours) => {
                tell(Update::Replaced("The host was replaced by another window (new build).".into())); // somebody else was quicker
                return;
            }
            Some(s) => status = s,
            None => break, // the host is gone: nothing more to wait for
        }
    }
    // 2. the state at the moment of the stop: which sessions were alive, which were in the middle of something
    if let Some(s) = status_of(socket) {
        status = s;
    }
    let alive: Vec<String> = provider_sessions(&status).filter(|e| e["state"] == json!("running")).filter_map(|e| e["session"].as_str().map(str::to_string)).collect();
    let cut: Vec<String> = provider_sessions(&status).filter(|e| in_the_middle(e)).filter_map(|e| e["session"].as_str().map(str::to_string)).collect();
    let interrupted = cut.len();
    let was = status["build"].as_str().map(str::to_string); // the id of the host that is being replaced, as its status reported it
    let children = status["pid"].as_u64().map(children_of).unwrap_or_default();
    let mut ended = false;
    if renews(&status) {
        say("Updating the host; what runs goes on...");
        let renewed = renew(socket, was.as_deref().unwrap_or(""), &std::env::current_exe().unwrap_or_default().to_string_lossy(), ours);
        trace(&format!("renew outcome: {}", match renewed { Renewed::Here => "this host is of this build now", Renewed::Elsewhere => "another window did", Renewed::Ended => "the host ended", Renewed::Not => "it was not done; the host is stopped instead" }));
        match renewed {
            Renewed::Here => {
                let kept = provider_sessions(&status_of(socket).unwrap_or_default()).filter(|e| e["state"] == json!("running") && e["session"].as_str().is_some_and(|id| alive.iter().any(|a| a == id))).count();
                let again = resume(socket, &alive, &cut);
                tell(Update::Replaced(renewed_line(was.as_deref(), kept, &again)));
                return;
            }
            Renewed::Elsewhere => {
                tell(Update::Replaced("The host was replaced by another window (new build).".into()));
                return;
            }
            Renewed::Ended => ended = true,
            Renewed::Not => {}
        }
    }
    let approvals: usize = provider_sessions(&status).filter_map(|e| e["approvals"].as_array().map(Vec::len)).sum();
    say("Restarting the host with this build...");
    let stopped = if ended { Stopped::Here } else { stop(socket, &status) };
    trace(&format!("stop outcome: {}", match &stopped { Stopped::Here => "this window ended it".to_string(), Stopped::Elsewhere => "another window did".to_string(), Stopped::Ended => "it ended without an answer".to_string(), Stopped::Failed(why) => format!("failed: {why}") }));
    let stuck = if matches!(stopped, Stopped::Here) { end_leftovers(&children) } else { Vec::new() };
    if let Stopped::Failed(why) = &stopped {
        end(&format!("The host runs an older build and could not be ended: {why}. Close every Lico window, end that process and run `lico gui` again."));
        return;
    }
    // 3. a host of this build; the sessions are resumed by the window that stopped the old one
    if let Err(why) = bring_up(socket, start_host) {
        end(&format!("The old host was ended but the new one did not start: {why}. Run `lico gui` again; the sessions are kept."));
        return;
    }
    match stopped {
        Stopped::Here => {
            trace(&format!("resuming {} session(s) that were alive", alive.len()));
            let (resumed, failures, told) = resume(socket, &alive, &cut);
            trace(&format!("resumed {resumed}, failures {failures:?}"));
            let mut line = format!("Restarted the host ({}); resumed {}", lico_host::ident::builds(was.as_deref()), plural(resumed, "session"));
            if !failures.is_empty() {
                let mut reasons: Vec<&str> = failures.iter().map(String::as_str).collect();
                reasons.dedup();
                line.push_str(&format!("; {} could not be resumed ({})", failures.len(), reasons.join(", ")));
            }
            if interrupted > 0 {
                line.push_str(&format!("; {} {} interrupted", plural(interrupted, "turn"), if interrupted == 1 { "was" } else { "were" }));
                if told > 0 {
                    line.push_str(if told < interrupted { " (those resumed go on by themselves)" } else if told == 1 { " and goes on by itself" } else { " and go on by themselves" });
                }
            }
            if approvals > 0 {
                line.push_str(&format!("; {} waiting for an answer {} not kept", plural(approvals, "approval"), if approvals == 1 { "was" } else { "were" }));
            }
            for pid in stuck {
                line.push_str(&format!("; process {pid} of the old host could not be ended"));
            }
            line.push('.');
            tell(Update::Replaced(line));
        }
        Stopped::Elsewhere => tell(Update::Replaced("The host was replaced by another window (new build).".into())),
        Stopped::Ended => tell(Update::Replaced("The host ended and a new one answers (new build).".into())), // what was seen, not a guess at who did it
        Stopped::Failed(_) => {}
    }
}

/// A window that is already open when its host goes away: waits (it starts nothing) for a host to answer on the same socket, whatever its build.
pub(super) fn wait_for_host(socket: &str) -> bool {
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(15) {
        if status_of(socket).is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

/// Until a host of this build answers on the socket: a host that is still ending is waited out, one that is missing is started.
fn bring_up(socket: &str, start_host: &dyn Fn() -> Result<String, String>) -> Result<(), String> {
    let from = Instant::now();
    loop {
        match status_of(socket) {
            Some(s) if s["build"].as_str() == Some(lico_host::core::build_id()) => return Ok(()),
            Some(_) if from.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(100)),
            Some(_) => return Err("the host on the socket is not of this build".to_string()),
            None if from.elapsed() < Duration::from_secs(20) => {
                start_host()?;
                std::thread::sleep(Duration::from_millis(100));
            }
            None => return Err("the new host does not answer".to_string()),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/update_tests.rs"]
mod tests;

fn in_a_session_of_its_own(command: &mut std::process::Command) {
    use lico_os::unix::process::CommandExt;
    unsafe {
        command.pre_exec(|| {
            extern "C" {
                fn setsid() -> i32;
            }
            setsid();
            Ok(())
        });
    }
}

/// The window for a person who typed `lico` (M33-P12) or `lico gui` with `args` (M33-P18) in a terminal: a process of its own, so the terminal is free again at once and
/// closing it does not close the window. The host is found or started first, because what goes wrong there is said in the terminal.
pub fn open_apart(args: &[String]) -> Result<(), String> {
    if !args.iter().any(|a| a == "--socket") {
        try_ensure_host().map_err(|(message, _)| message)?;
    }
    let mut command = std::process::Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    let nothing = std::process::Stdio::null;
    command.arg("gui").args(args).stdin(nothing()).stdout(nothing()).stderr(nothing());
    in_a_session_of_its_own(&mut command);
    let mut window = command.spawn().map_err(|e| format!("could not start the window: {e}"))?;
    // a window that cannot be shown (a screen that is gone) ends at once
    let from = Instant::now();
    while from.elapsed() < Duration::from_millis(400) {
        if let Ok(Some(ended)) = window.try_wait() {
            return if ended.success() { Ok(()) } else { Err("the window could not be opened; `lico gui --verbose` shows why".to_string()) };
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// The host's socket for this user, starting the host (detached, with its own state directory) when none answers.
pub(super) fn ensure_host() -> String {
    try_ensure_host().unwrap_or_else(|(message, code)| {
        eprintln!("lico: {message}");
        std::process::exit(code)
    })
}

/// The same, answering with a message and an exit code instead of ending the process (the update worker must not end the window).
pub(super) fn try_ensure_host() -> Result<String, (String, i32)> {
    let runtime = std::env::var("XDG_RUNTIME_DIR").map_err(|_| ("XDG_RUNTIME_DIR is not set; start a host with `lico host --socket PATH` and pass --socket".to_string(), 2))?;
    let dir = std::path::Path::new(&runtime).join("lico");
    {
        use lico_os::unix::fs::DirBuilderExt;
        let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir);
        lico_os::restrict_private(&dir);
    }
    let socket = dir.join("host.sock").to_string_lossy().to_string();
    if UnixStream::connect(&socket).is_ok() {
        return Ok(socket);
    }
    let Some(state) = super::look::state_folder() else {
        return Err(("neither XDG_STATE_HOME nor HOME is set, so there is nowhere to keep the host's state".to_string(), 2));
    };
    {
        use lico_os::unix::fs::DirBuilderExt;
        let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&state);
        lico_os::restrict_private(&state);
    }
    let started = std::env::current_exe().ok().and_then(|exe| {
        let mut command = std::process::Command::new(exe);
        command.arg("host").arg("--socket").arg(&socket).arg("--state-dir").arg(&state).arg("--sessions").arg("0").arg("--producing").arg("0");
        // what the host says goes to a file of its own in the state directory (owner-only), not into the void
        let log = || {
            use lico_os::unix::fs::OpenOptionsExt;
            let path = state.join("host.log");
            let file = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&path);
            if file.is_ok() {
                lico_os::restrict_private(&path);
            }
            file.map(std::process::Stdio::from).unwrap_or_else(|_| std::process::Stdio::null())
        };
        command.stdin(std::process::Stdio::null()).stdout(log()).stderr(log());
        in_a_session_of_its_own(&mut command); // closing this window does not end it
        command.spawn().ok()
    });
    if started.is_none() {
        return Err(("could not start the host".to_string(), 3));
    }
    // a second host that is started while another one is coming up ends at once, and the socket is then the other one's: either way the socket is waited for
    for _ in 0..100 {
        if UnixStream::connect(&socket).is_ok() {
            return Ok(socket);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(("the host did not come up".to_string(), 3))
}

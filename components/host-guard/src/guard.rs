//! The memory guard's host side (M19-P01): who closed each session. A side table kept while the host runs (a session closed by the person is never revived by the guard; only a
//! session the guard closed is). Requested by the owner in the chat, 2026-11-17; the spec wording approved by the lead, to be confirmed by the owner.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use lico_memguard::{ClosedBy, ContextLimits, Episodes, Idle, Level, Limits, LoopGuard, ResumeQueue};
use serde_json::Value;


static CLOSED_BY: Mutex<BTreeMap<String, &'static str>> = Mutex::new(BTreeMap::new());

/// Records who closed `session`: `person` (the default) or `guard`.
pub fn record(session: &str, by: Option<&str>) {
    let by = if by == Some("guard") { "guard" } else { "person" };
    CLOSED_BY.lock().unwrap().insert(session.to_string(), by);
}

/// The session runs again (or is gone): nobody closed it now.
pub fn clear(session: &str) {
    CLOSED_BY.lock().unwrap().remove(session);
}

pub fn closed_by(session: &str) -> Option<&'static str> {
    CLOSED_BY.lock().unwrap().get(session).copied()
}


// ---- the auto-close (Slice B): OFF unless the owner's file says so ---------------------------------------------------------------------------------------

/// How long after the person's last input to a session it still counts as being typed to.
const TYPING_QUIET_MS: u64 = 30_000;

/// The same, as the host uses it: `LICO_GUARD_TYPING_QUIET_MS` shortens it (between 100 ms and the 30 s above), for tests that would otherwise wait the whole of it; read once.
fn typing_quiet_ms() -> u64 {
    static MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MS.get_or_init(|| quiet_from(std::env::var("LICO_GUARD_TYPING_QUIET_MS").ok().as_deref()))
}

fn quiet_from(raw: Option<&str>) -> u64 {
    raw.and_then(|v| v.parse().ok()).filter(|n| (100..=TYPING_QUIET_MS).contains(n)).unwrap_or(TYPING_QUIET_MS)
}
/// The gap between two resumes by the guard.
const RESUME_GAP_MS: u64 = 20_000;
/// After the warning to the main agent the auto-close waits this long (the main agent may deal with it itself); a close for the machine is also paced by it (one at a time).
const GRACE_MS: u64 = 120_000;
/// The key of the machine's own red episode in the tables below (no session has this id).
const MACHINE_KEY: &str = "\u{0}machine";
/// When the main agent could be warned but has not been yet (it is busy), the auto-close holds this long, then closes anyway: a heavy session must not wait for ever.
const WARN_WAIT_MS: u64 = 300_000;
/// A warning that could not be delivered is tried again after this long.
const RETRY_MS: u64 = 30_000;

/// The owner's settings, `memory.json` of the state folder (an owner-only plain file): `{"warn_mb": 400, "limit_mb": 500, "auto_close": false, "auto_close_off": ["session id"]}`. No file, or a file
/// that cannot be used, means the defaults and no auto-close.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub limits: Limits,
    /// What a conversation may hold (`context_limit`, `context_warn`, in tokens): a warning without a limit is four fifths of it.
    pub context: ContextLimits,
    pub auto_close: bool,
    pub auto_close_off: Vec<String>,
    /// The warning to the main agent (ON by default, one switch) and the session the person marked as the main agent (`main_agent`).
    pub warn_main: bool,
    pub main_agent: Option<String>,
    /// Seconds of no activity after which a working session is called stalled (0: off). The owner's file gives minutes (`stall_min`); `stall_s` (seconds) wins when both are there and lets a test or a quick check use seconds.
    pub stall_secs: u64,
}

impl Default for Config {
    fn default() -> Config {
        Config { limits: Limits::default(), context: ContextLimits::default(), auto_close: false, auto_close_off: Vec::new(), warn_main: true, main_agent: None, stall_secs: lico_memguard::DEFAULT_STALL_MIN * 60 }
    }
}

pub fn parse_config(text: &str) -> Config {
    let Ok(v) = serde_json::from_str::<Value>(text) else { return Config::default() };
    let mut c = Config::default();
    let limits = Limits { warn_mb: v["warn_mb"].as_u64().unwrap_or(c.limits.warn_mb), limit_mb: v["limit_mb"].as_u64().unwrap_or(c.limits.limit_mb) };
    if limits.valid() {
        c.limits = limits;
    }
    if let Some(limit) = v["context_limit"].as_u64() {
        let context = ContextLimits { warn: v["context_warn"].as_u64().unwrap_or(limit / 5 * 4), limit };
        if context.valid() {
            c.context = context;
        }
    }
    c.auto_close = v["auto_close"].as_bool() == Some(true);
    c.stall_secs = v["stall_min"].as_u64().map_or(c.stall_secs, |m| m.min(24 * 60) * 60);
    c.stall_secs = v["stall_s"].as_u64().map_or(c.stall_secs, |s| s.min(24 * 3600));
    c.warn_main = v["warn_main"].as_bool() != Some(false);
    c.main_agent = v["main_agent"].as_str().filter(|s| !s.is_empty() && s.len() <= 64).map(str::to_string);
    c.auto_close_off = v["auto_close_off"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).take(64).collect();
    c
}

fn read_config(state_dir: &Path) -> Config {
    use lico_os::unix::fs::PermissionsExt;
    #[cfg(not(windows))]
    use lico_os::unix::fs::MetadataExt;
    let path = state_dir.join("memory.json");
    let Ok(m) = std::fs::metadata(&path) else { return Config::default() };
    #[cfg(windows)]
    let owned = lico_os::path_is_mine(&path);
    #[cfg(not(windows))]
    let owned = m.uid() == unsafe { getuid() };
    if !m.is_file() || m.permissions().mode() & 0o077 != 0 || m.len() > 4096 || !owned {
        return Config::default();
    }
    std::fs::read_to_string(path).map_or_else(|_| Config::default(), |t| parse_config(&t))
}

#[cfg(not(windows))]
extern "C" {
    fn getuid() -> u32;
}

#[derive(Default)]
struct State {
    queue: Option<ResumeQueue>,
    loops: LoopGuard,
    typed: BTreeMap<String, u64>,
    episodes: Episodes,
    /// When the main agent was first warned (the warning was tried) about a session or the machine: the auto-close waits from then.
    warned: BTreeMap<String, u64>,
    /// When the warning was last tried (a failed delivery is tried again after `RETRY_MS`).
    tried: BTreeMap<String, u64>,
    /// Since when a red session (or the machine) waits for a warning that could not be sent yet.
    waiting: BTreeMap<String, u64>,
    /// The session chosen for the machine's sake, and when the last one was really closed for it (one at a time, a grace time apart).
    machine_pick: Option<String>,
    machine_closed: Option<u64>,
    /// The memory in MB of a session the guard closed, for the note that tells the person after it resumed.
    notes: BTreeMap<String, u64>,
}

impl State {
    /// The hub really closed `id` for the guard.
    fn mark_closed(&mut self, id: &str, now: u64) {
        if self.machine_pick.as_deref() == Some(id) {
            self.machine_pick = None;
            self.machine_closed = Some(now); // the next close for the machine's sake only after another grace time
        }
        self.loops.closed(id, now);
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The person sent input to a session (the idle test must not close it while they are typing).
pub fn note_input(session: &str) {
    STATE.lock().unwrap().get_or_insert_with(State::default).typed.insert(session.to_string(), now_ms());
}

/// The warning for the main agent now, if there is one: (the main agent's session, the text, the key of the episode it belongs to). Only at an idle moment of the main agent (no turn, no approval, the person not typing), once for
/// each red episode of a session (an episode is used up only when its warning is sent) and once for each red episode of the machine; one warning at a time.
fn plan_warning(entries: &[Value], cfg: &Config, st: &mut State, now: u64, machine: Option<(u64, u64)>) -> Option<(String, String, String)> {
    let main = cfg.main_agent.as_deref()?;
    let level_of = |e: &Value| cfg.limits.level(e["memory"]["max_rss_kb"].as_u64().unwrap_or(0));
    for e in entries {
        if let Some(id) = e["session"].as_str() {
            if level_of(e) != Level::Red {
                st.episodes.warn_main(id, Level::Ok); // the episode of this session ended
                st.warned.remove(id);
                st.tried.remove(id);
            }
        }
    }
    let machine_level = machine.map_or(Level::Ok, |(avail, total)| lico_memguard::machine_level(avail, total));
    if machine_level != Level::Red {
        st.episodes.warn_main(MACHINE_KEY, Level::Ok);
        st.warned.remove(MACHINE_KEY);
        st.tried.remove(MACHINE_KEY);
    }
    let retry = |st: &State, key: &str| st.tried.get(key).is_some_and(|t| now.saturating_sub(*t) < RETRY_MS);
    if !cfg.warn_main {
        return None;
    }
    let me = entries.iter().find(|e| e["session"] == main)?;
    let typing = st.typed.get(main).is_some_and(|t| now.saturating_sub(*t) < typing_quiet_ms());
    let idle = Idle { turn_running: me["activity"] != "idle", approval_pending: me["approvals"].as_array().is_some_and(|a| !a.is_empty()), person_typing: typing };
    if me["state"] != "running" || !idle.ok() {
        return None;
    }
    for e in entries {
        let Some(id) = e["session"].as_str() else { continue };
        if id != main && e["state"] == "running" && level_of(e) == Level::Red && !retry(st, id) && st.episodes.warn_main(id, Level::Red) {
            let kb = e["memory"]["max_rss_kb"].as_u64().unwrap_or(0);
            st.warned.entry(id.to_string()).or_insert(now);
            st.tried.insert(id.to_string(), now);
            return Some((main.to_string(), lico_memguard::warning_text(id, e["name"].as_str().unwrap_or(""), kb / 1024, cfg.limits.limit_mb), id.to_string()));
        }
    }
    if let (Level::Red, Some((avail, total))) = (machine_level, machine) {
        if !retry(st, MACHINE_KEY) && st.episodes.warn_main(MACHINE_KEY, Level::Red) {
            st.warned.entry(MACHINE_KEY.to_string()).or_insert(now);
            st.tried.insert(MACHINE_KEY.to_string(), now);
            let running = entries.iter().filter(|e| e["state"] == "running").count() as u32;
            return Some((main.to_string(), lico_memguard::machine_warning_text(running, (avail.saturating_mul(100) / total.max(1)) as u32, avail / 1024), MACHINE_KEY.to_string()));
        }
    }
    None
}

/// The file that says the memory of this machine: `/proc/meminfo`, or the file `raw` names when it is an absolute path.
fn memory_source_from(raw: Option<&str>) -> PathBuf {
    raw.map(Path::new).filter(|p| p.is_absolute()).map_or_else(|| PathBuf::from("/proc/meminfo"), Path::to_path_buf)
}

/// The same, as the host uses it: `LICO_MEMINFO` names the file for a host started by a test, which must not take the memory of the machine the tests run on for the memory of the
/// machine it serves (a window under test warned of a machine that other work had filled, and two commits were refused for it: M28-P09-S6c); read once. Nobody sets it for a person's host.
fn memory_source() -> &'static Path {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| memory_source_from(std::env::var("LICO_MEMINFO").ok().as_deref()))
}

/// `MemAvailable` and `MemTotal` in kB as `file` says them (the form of `/proc/meminfo`); none when it cannot be read or does not say both.
fn meminfo_of(file: &Path) -> Option<(u64, u64)> {
    let text = std::fs::read_to_string(file).ok()?;
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.split_whitespace().next()?.parse::<u64>().ok());
    Some((get("MemAvailable:")?, get("MemTotal:")?))
}

/// `MemAvailable` and `MemTotal` of this machine in kB.
fn meminfo() -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        if std::env::var_os("LICO_MEMINFO").is_none() {
            return lico_os::sys::machine_memory_kb();
        }
    }
    meminfo_of(memory_source())
}

/// The running sessions to close and resume now: red by the largest process, auto-close on for them, idle (no turn, no approval, the person not typing), not stopped by the loop guard, and not
/// within the grace after the warning to the main agent. When the machine is red as well, the heaviest idle session that is not the main agent (by the RSS of its whole tree) is added, one
/// at a time and at most one every grace time.
fn plan(entries: &[Value], cfg: &Config, st: &mut State, now: u64, machine: Option<(u64, u64)>) -> Vec<(String, i64)> {
    if !cfg.auto_close {
        return Vec::new();
    }
    let holding = |st: &State, key: &str| st.warned.get(key).is_some_and(|t| now.saturating_sub(*t) < GRACE_MS);
    // With a main agent that could be warned (it runs, the switch is on) a heavy session is not closed before the warning has been tried: it waits for an idle moment of the main agent, for at most WARN_WAIT_MS.
    let warnable = cfg.warn_main && cfg.main_agent.as_deref().is_some_and(|m| entries.iter().any(|e| e["session"] == m && e["state"] == "running"));
    let waits_for_warning = |st: &mut State, key: &str| -> bool {
        if !warnable || cfg.main_agent.as_deref() == Some(key) || st.warned.contains_key(key) {
            return false;
        }
        let since = *st.waiting.entry(key.to_string()).or_insert(now);
        now.saturating_sub(since) < WARN_WAIT_MS
    };
    for e in entries {
        if let Some(id) = e["session"].as_str() {
            if cfg.limits.level(e["memory"]["max_rss_kb"].as_u64().unwrap_or(0)) != Level::Red {
                st.waiting.remove(id); // the episode ended
            }
        }
    }
    let ok_to_close = |st: &State, e: &Value, id: &str| -> bool {
        let typing = st.typed.get(id).is_some_and(|t| now.saturating_sub(*t) < typing_quiet_ms());
        let idle = Idle { turn_running: e["activity"] != "idle", approval_pending: e["approvals"].as_array().is_some_and(|a| !a.is_empty()), person_typing: typing };
        e["state"] == "running" && !cfg.auto_close_off.iter().any(|o| o == id) && idle.ok() && st.loops.allowed(id, now)
    };
    let mut out: Vec<(String, i64)> = Vec::new();
    for e in entries {
        let (Some(id), Some(generation)) = (e["session"].as_str(), e["generation"].as_i64()) else { continue };
        if cfg.limits.level(e["memory"]["max_rss_kb"].as_u64().unwrap_or(0)) != Level::Red || holding(st, id) || !ok_to_close(st, e, id) || waits_for_warning(st, id) {
            continue;
        }
        out.push((id.to_string(), generation));
    }
    let machine_red = machine.is_some_and(|(avail, total)| lico_memguard::machine_level(avail, total) == Level::Red);
    if !machine_red {
        st.waiting.remove(MACHINE_KEY);
    }
    let paced = st.machine_closed.is_some_and(|t| now.saturating_sub(t) < GRACE_MS);
    if machine_red && !holding(st, MACHINE_KEY) && !paced && !waits_for_warning(st, MACHINE_KEY) {
        let heaviest = entries
            .iter()
            .filter_map(|e| Some((e, e["session"].as_str()?, e["generation"].as_i64()?)))
            .filter(|(e, id, _)| Some(*id) != cfg.main_agent.as_deref() && !out.iter().any(|(o, _)| o == id) && ok_to_close(st, e, id))
            .max_by_key(|(e, _, _)| e["memory"]["rss_kb"].as_u64().or(e["memory"]["max_rss_kb"].as_u64()).unwrap_or(0));
        if let Some((_, id, generation)) = heaviest {
            out.push((id.to_string(), generation));
            st.machine_pick = Some(id.to_string()); // the pace starts when the close has really happened (`closed_ok`)
        }
    }
    out
}

/// The warning level and the limit the host uses (the owner's `memory.json`, else 400 and 500 MB): sent in every `status` reply so that the window colours by the same numbers.
pub fn limits(state_dir: &Path) -> Limits {
    read_config(state_dir).limits
}

/// What a conversation may hold before the person is asked (the owner's `memory.json`, else 240,000 and 300,000 tokens): sent in every `status` reply, as the limits of memory are.
pub fn context_limits(state_dir: &Path) -> ContextLimits {
    read_config(state_dir).context
}

/// Whether the conversation of a session is over the person's limit, so that the host does not wake it by itself; never one whose program shortens it by its own setting.
pub fn over_limit(state_dir: &Path, session: &str) -> bool {
    crate::tokens::compacts_at(session).is_none() && crate::tokens::fill(session).is_some_and(|(used, size)| context_limits(state_dir).level(used, size) == lico_memguard::Level::Red)
}

/// The stall time in seconds the host uses (the owner's `stall_min` or `stall_s`, else 10 minutes).
pub fn stall_secs(state_dir: &Path) -> u64 {
    read_config(state_dir).stall_secs
}

/// What to do now after a `status` reply (computed here, done by the hubs: this module names no hub, so it stays out of the cycle of the hubs).
pub struct Step {
    pub now: u64,
    /// The running sessions to close with `by: guard`: (id, generation, keep the worktree).
    pub close: Vec<(String, i64, bool)>,
    /// A guard-closed session whose turn has come to be resumed (one at a time, the gap since the last resume has passed).
    pub resume: Option<String>,
    /// A warning for the main agent: (the main agent's session, the text, the key of its episode: give it to `warn_failed` when it could not be delivered).
    pub warn: Option<(String, String, String)>,
}

pub fn step(state_dir: &Path, entries: &[Value]) -> Step {
    let cfg = read_config(state_dir);
    let now = now_ms();
    let machine = meminfo();
    let mut g = STATE.lock().unwrap();
    let st = g.get_or_insert_with(State::default);
    let resume = st.queue.get_or_insert_with(|| ResumeQueue::new(RESUME_GAP_MS)).next(now);
    let warn = plan_warning(entries, &cfg, st, now, machine); // first: the grace of the auto-close runs from the warning
    let close = plan(entries, &cfg, st, now, machine).into_iter().map(|(id, generation)| {
        let keep = entries.iter().find(|e| e["session"] == id.as_str()).is_some_and(|e| !e["worktree"].is_null());
        (id, generation, keep)
    });
    let close: Vec<(String, i64, bool)> = close.collect();
    Step { now, close, resume, warn }
}

/// The hub closed `id` for the guard: remember who, count it for the loop guard and queue it for its resume.
pub fn closed_ok(id: &str, now: u64, mb: u64) {
    record(id, Some("guard"));
    let mut g = STATE.lock().unwrap();
    let st = g.get_or_insert_with(State::default);
    st.notes.insert(id.to_string(), mb);
    st.mark_closed(id, now);
    st.queue.get_or_insert_with(|| ResumeQueue::new(RESUME_GAP_MS)).push(id, ClosedBy::Guard);
}

/// The warning of this episode could not be delivered: the episode is open again and the warning is tried again after `RETRY_MS` (the grace runs from the first try).
pub fn warn_failed(key: &str) {
    let mut g = STATE.lock().unwrap();
    g.get_or_insert_with(State::default).episodes.warn_main(key, Level::Ok);
}

/// The guard's resume of `id` did not work: its note is dropped (the session stays closed, marked as closed by the guard, for the person to resume).
pub fn resume_failed(id: &str) {
    take_note(id);
}

/// The line the session shows after the guard closed it and resumed it.
pub fn auto_note(mb: u64) -> String {
    format!("[memory {mb} MB: closed and resumed automatically]")
}

/// The memory (MB) the guard saw when it closed `id`, once: for the note after the resume.
pub fn take_note(id: &str) -> Option<u64> {
    STATE.lock().unwrap().get_or_insert_with(State::default).notes.remove(id)
}

/// `MemAvailable` and `MemTotal` in kB for the `status` reply (the window shows the machine's line and warns before a new session from it).
pub fn machine_memory() -> Option<(u64, u64)> {
    meminfo()
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/guard__tests.rs"]
mod tests;

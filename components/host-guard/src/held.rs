//! Who else holds a conversation (`M25-P30`). A conversation of a program (agy, Codex, Claude) may be driven by **another process** while Lico shows it: the owner opened the same
//! conversation in a terminal. A line typed in Lico would then be sent to a second program on one conversation. The host therefore asks `/proc` once in a few seconds who holds which
//! conversation, and a session whose conversation is held by a process that is not the host's own is read-only: the host refuses its input, and says who holds it.
//!
//! What is read: for the user's own processes only, the targets of the open files (`/proc/<pid>/fd`: agy keeps `conversations/<id>.db` open, Codex its `rollout-*-<id>.jsonl`) and the
//! command line (Claude Code keeps no file open between writes; a process started with `--resume <id>` or `--session-id <id>` holds it) and the process name (`comm`). Never `environ`,
//! never a file's content. A process of the host itself, and everything below it (its own programs, its archive pass), is not "another": it is excluded by walking the parents.
//! The scan is bounded (processes, links per process, parents) and its answer is kept for a few seconds, so the status of every session costs one scan, not one each.

use std::collections::HashMap;
use lico_os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

extern "C" {
    fn geteuid() -> u32;
}

/// How an answer is kept: the status is asked for often, the holders change by a person's hand.
const KEEP: Duration = Duration::from_secs(3);

/// The same, as the host uses it: `LICO_HELD_KEEP_MS` (from 100 ms to the three seconds above, never longer) lets a test host see a change of holder sooner; read once.
fn keep() -> Duration {
    static D: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *D.get_or_init(|| lico_util::knob::shortened("LICO_HELD_KEEP_MS", Duration::from_millis(100), KEEP))
}
/// The most parents looked at when a process is asked whether it is below the host.
const ANCESTORS: usize = 32;
/// The most a command line is read.
const COMMAND_MAX: u64 = 64 * 1024;
/// The characters of a process name that are kept.
const NAME_MAX: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Holder {
    pub pid: u32,
    pub name: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub processes: usize,
    pub links: usize,
}

impl Limits {
    pub const DEFAULT: Limits = Limits { processes: 8192, links: 1024 };
}

/// Who holds what: the key is the program (`agy`, `codex`, `claude`) and the id of its conversation.
pub type Held = HashMap<(String, String), Holder>;

fn clean_name(raw: &str) -> String {
    let name: String = raw.trim().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).take(NAME_MAX).collect();
    if name.is_empty() {
        "program".to_string()
    } else {
        name
    }
}

/// A Codex thread id is the last 36 characters of its rollout file's name: a UUID.
fn is_uuid(text: &str) -> bool {
    text.len() == 36 && text.char_indices().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() })
}

/// The conversation a path that a process holds open belongs to: `(program, id)`.
fn conversation_of(target: &Path) -> Option<(&'static str, String)> {
    let file = target.file_name()?.to_str()?;
    let file = file.strip_suffix(" (deleted)").unwrap_or(file);
    if target.parent().and_then(Path::file_name).is_some_and(|d| d == "conversations") {
        let id = [".db", ".db-wal", ".db-shm"].iter().find_map(|suffix| file.strip_suffix(suffix))?;
        return (!id.is_empty()).then(|| ("agy", id.to_string()));
    }
    let stem = file.strip_prefix("rollout-")?.strip_suffix(".jsonl")?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    (is_uuid(id) && target.ancestors().any(|a| a.file_name().is_some_and(|n| n == "sessions"))).then(|| ("codex", id.to_string()))
}

/// The conversations a command line names: the word after `--resume`, `-r`, `--session-id` or `resume`, or the value of `--resume=` and `--session-id=`.
/// `lico` itself (`lico session create --resume <id>`) drives no conversation: it asks this host to open one.
fn conversations_in(args: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    if args.iter().any(|a| Path::new(a).file_name().is_some_and(|n| n == "lico")) {
        return found;
    }
    for (i, arg) in args.iter().enumerate() {
        let value = match *arg {
            "--resume" | "-r" | "--session-id" | "resume" => args.get(i + 1).copied(),
            other => other.strip_prefix("--resume=").or_else(|| other.strip_prefix("--session-id=")),
        };
        if let Some(id) = value.filter(|v| lico_util::shape::valid_provider_session(v)) {
            found.push(id.to_string());
        }
    }
    found
}

fn parent_of(root: &Path, pid: u32, memo: &mut HashMap<u32, u32>) -> u32 {
    *memo.entry(pid).or_insert_with(|| {
        let text = std::fs::read_to_string(root.join(pid.to_string()).join("stat")).unwrap_or_default();
        text.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().nth(1)).and_then(|p| p.parse().ok()).unwrap_or(0)
    })
}

/// Whether the process is one of `own` or below one of them.
fn is_below(root: &Path, pid: u32, own: &[u32], memo: &mut HashMap<u32, u32>) -> bool {
    let mut at = pid;
    for _ in 0..ANCESTORS {
        if own.contains(&at) {
            return true;
        }
        if at <= 1 {
            return false;
        }
        at = parent_of(root, at, memo);
    }
    false
}

fn read_limited(path: &Path, most: u64) -> Vec<u8> {
    use std::io::Read;
    let mut bytes = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(most).read_to_end(&mut bytes);
    }
    bytes
}

/// Looks at every process of the user in `proc_root` that is not `own` or below one of them, and says which conversations the others hold. The lowest process number wins a conversation
/// that several hold.
pub fn scan(proc_root: &Path, own: &[u32], limits: Limits) -> Held {
    let mut held = Held::new();
    let Ok(entries) = std::fs::read_dir(proc_root) else { return held };
    let mut pids: Vec<u32> = entries.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
    pids.sort_unstable();
    pids.truncate(limits.processes); // the oldest processes are looked at first, and no more than this many
    let me = unsafe { geteuid() };
    let mut parents = HashMap::new();
    for pid in pids {
        let dir = proc_root.join(pid.to_string());
        if std::fs::metadata(&dir).map_or(true, |m| m.uid() != me) || is_below(proc_root, pid, own, &mut parents) {
            continue;
        }
        let mut here: Vec<(String, String)> = Vec::new();
        if let Ok(links) = std::fs::read_dir(dir.join("fd")) {
            for link in links.flatten().take(limits.links) {
                if let Some((program, id)) = std::fs::read_link(link.path()).ok().as_deref().and_then(conversation_of) {
                    here.push((program.to_string(), id));
                }
            }
        }
        let command = read_limited(&dir.join("cmdline"), COMMAND_MAX);
        let args: Vec<&str> = command.split(|b| *b == 0).filter_map(|a| std::str::from_utf8(a).ok()).collect();
        for id in conversations_in(&args) {
            // a command line names a conversation but not whose it is: a program that resumes one names its own kind
            let program = if args.first().is_some_and(|a| a.ends_with("codex")) { "codex" } else if args.first().is_some_and(|a| a.ends_with("agy")) { "agy" } else { "claude" };
            here.push((program.to_string(), id));
        }
        if here.is_empty() {
            continue;
        }
        let name = clean_name(&String::from_utf8_lossy(&read_limited(&dir.join("comm"), 64)));
        for key in here {
            held.entry(key).or_insert_with(|| Holder { pid, name: name.clone() });
        }
    }
    held
}

fn cache() -> &'static Mutex<Option<(Instant, Arc<Held>)>> {
    static CACHE: Mutex<Option<(Instant, Arc<Held>)>> = Mutex::new(None);
    &CACHE
}

fn current() -> Arc<Held> {
    let mut cached = cache().lock().unwrap();
    if let Some(held) = cached.as_ref().filter(|(at, _)| at.elapsed() < keep()).map(|(_, held)| held.clone()) {
        return held;
    }
    let held = Arc::new(scan(Path::new("/proc"), &[std::process::id()], Limits::DEFAULT));
    *cached = Some((Instant::now(), held.clone()));
    held
}

/// The holder of the conversation `id` of `program` among `held`; `None` for an id that no program makes.
pub fn holder_in(held: &Held, program: &str, id: &str) -> Option<Holder> {
    if !lico_util::shape::valid_provider_session(id) {
        return None;
    }
    held.get(&(program.to_string(), id.to_string())).cloned()
}

/// The process, other than the host and what it started, that holds the conversation `id` of `program` (seen at most a few seconds ago); `None` when no one does.
pub fn held_by(program: &str, id: &str) -> Option<Holder> {
    holder_in(&current(), program, id)
}

/// Adds `held_by` (the name and number of the process) to the status of a session whose conversation another process holds.
pub fn annotate(entry: &mut serde_json::Value, program: &str, id: Option<&str>) {
    if let Some(holder) = id.and_then(|id| held_by(program, id)) {
        entry["held_by"] = serde_json::json!({"name": holder.name, "pid": holder.pid});
    }
}

/// `Err("read_only")` when the session is one whose conversation another process drives: its program is not started (`session.resume`: a second program on one conversation, as an input would be).
pub fn refuse_resume(shared: &lico_core::core::Shared, session: &str) -> Result<(), &'static str> {
    let Some(found) = lico_core::core::find(shared, session) else { return Ok(()) }; // an unknown session is refused by the resume itself
    let s = found.lock().unwrap();
    refuse_if_held(s.provider, s.codex_thread.as_deref())
}

/// `Err("read_only")` when another process holds the conversation of the session: nothing may be sent to its program.
pub fn refuse_if_held(program: &str, id: Option<&str>) -> Result<(), &'static str> {
    if id.and_then(|id| held_by(program, id)).is_some() {
        Err("read_only")
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/held/tests.rs"]
mod tests;

//! The helpers of an agy conversation (`M31-P07z`): the sub-agents it began and the workers of its swarm, each with a name, what it does now and its last words. The program tells nothing of them
//! over its connection (only the calls that begin them), but it keeps them in files of its own in the folder of the conversation, `brain/<id>/.system_generated/`:
//!
//! - `swarm/members.json`: every member of the swarm. Its `wake_mode` is what `swarm status` of the program itself goes by: `working` while the member works, anything else while it waits
//!   (measured with agy 1.6.4 and a stand-in for the model); a member that was ended is `KILLED`.
//! - `swarm/board.jsonl`: what the members wrote to each other, one line each.
//! - `subagents/<conversation>.json`: every conversation this one began, with its role. Its state stays `ALIVE` after the work is done, so what it does is read from its own store: it rests
//!   when its newest step is a finished saying (`lico_agy_store::Rest`).
//!
//! What an earlier start of the program left there is not shown: only a helper whose store was written since this start. Everything is read-only, bounded, and looked at about every two seconds
//! for the agy sessions whose program runs; a file that did not change is not read again.

use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::io::{Read, Seek, SeekFrom};
use lico_os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lico_agy_store::{store_path, Reader, Rest};
use lico_core::core::Shared;
use lico_core::session::{Session, State};
use lico_util::shape::valid_provider_session;
use serde_json::{json, Value};

use super::open_regular_nofollow;
use crate::port::AccountsPort;

/// The longest list of members or description of a sub-agent that is read, and how much of the end of the board.
const MAX_LIST: u64 = 1024 * 1024;
const BOARD_TAIL: u64 = 128 * 1024;
/// How many files of sub-agents are looked at, and how many helpers are told: the ones at work first, then the newest.
const MAX_FILES: usize = 4096;
const MOST: usize = 40;
/// The longest name, model and words of a helper, in characters.
const NAME: usize = 48;
const MODEL: usize = 60;
const WORDS: usize = 200;

/// What was last found, for the status of the host: the helpers at work, and the list as the window gets it.
static FOUND: Mutex<Option<HashMap<String, (u32, Vec<Value>)>>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Doing {
    Works,
    Waits,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Helper {
    pub(super) name: String,
    pub(super) what: String,
    pub(super) model: String,
    pub(super) doing: Doing,
    /// When it last did something (unix seconds).
    pub(super) at: u64,
    pub(super) words: String,
}

impl Helper {
    fn told(&self) -> Value {
        let state = match self.doing {
            Doing::Works => "works",
            Doing::Waits => "waits",
            Doing::Done => "done",
        };
        let mut out = json!({"name": self.name, "what": self.what, "state": state, "at": self.at, "text": self.words});
        if !self.model.is_empty() {
            out["model"] = json!(self.model);
        }
        out
    }
}

/// The first words of a text on one line, without control characters.
pub(super) fn short(text: &str, most: usize) -> String {
    let mut out = String::new();
    for word in text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() > most {
            return out.chars().take(most - 3).chain("...".chars()).collect();
        }
    }
    out
}

type Stamp = (u64, i64, i64);

fn stamp(meta: &Metadata) -> Stamp {
    (meta.len(), meta.mtime(), meta.mtime_nsec())
}

/// What a file said when it was last read; it is read again when it changed.
#[derive(Default)]
struct Kept<T> {
    seen: Option<Stamp>,
    value: T,
}

impl<T: Default> Kept<T> {
    /// `tail`: how much of the end of the file is read. A file that is not there says nothing.
    fn look(&mut self, path: &Path, tail: u64, take: impl Fn(&str) -> Option<T>) -> &T {
        let Some((mut file, len, _)) = open_regular_nofollow(path) else {
            *self = Kept::default();
            return &self.value;
        };
        let now = file.metadata().ok().map(|m| stamp(&m));
        if now.is_none() || now != self.seen {
            let mut bytes = Vec::new();
            let read = file.seek(SeekFrom::Start(len.saturating_sub(tail))).and_then(|_| file.take(tail).read_to_end(&mut bytes));
            if let Some(value) = read.ok().and_then(|_| take(&String::from_utf8_lossy(&bytes))) {
                (self.seen, self.value) = (now, value); // (a file that is being written is not whole: what it said before stands until the next look)
            }
        }
        &self.value
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Member {
    name: String,
    conversation: String,
    model: String,
    ended: bool,
    works: bool,
}

fn members(text: &str) -> Option<Vec<Member>> {
    let list: Value = serde_json::from_str(text).ok()?;
    Some(list["members"].as_object()?.iter().filter(|(_, m)| m["role"] != "coordinator").map(|(name, m)| {
        let model = ["applied_model", "model", "desired_model"]
            .into_iter()
            .find_map(|key| m[key].as_str().map(str::trim).filter(|s| !s.is_empty()))
            .unwrap_or("");
        Member {
            name: name.clone(),
            conversation: m["conversation_id"].as_str().unwrap_or("").to_string(),
            model: short(model, MODEL),
            ended: m["killed"] == true || m["phase"] == "KILLED",
            works: m["wake_mode"] == "working",
        }
    }).collect())
}

/// The last line each member wrote on the board and, for one that wrote none, the work it was given.
fn board(text: &str) -> HashMap<String, String> {
    let (mut said, mut given) = (HashMap::new(), HashMap::new());
    for line in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let (Some(who), Some(words)) = (line["agent"].as_str(), line["text"].as_str()) else { continue };
        if line["kind"] == "brief" {
            if let Some((to, work)) = words.strip_prefix('@').and_then(|w| w.split_once(char::is_whitespace)) {
                given.insert(to.to_string(), short(work, WORDS));
            }
        } else {
            said.insert(who.to_string(), short(words, WORDS));
        }
    }
    given.extend(said);
    given
}

/// The store of one helper: when it was last written, and how it stood then.
struct Store {
    reader: Reader,
    seen: Option<[u64; 4]>,
    rest: Rest,
}

/// The helpers of one conversation, followed from look to look.
pub(super) struct Looker {
    home: PathBuf,
    dir: PathBuf,
    conversation: String,
    members: Kept<Vec<Member>>,
    board: Kept<HashMap<String, String>>,
    roles: HashMap<String, Kept<(String, String, String)>>,
    stores: HashMap<String, Store>,
}

impl Looker {
    pub(super) fn new(home: &Path, conversation: &str) -> Option<Looker> {
        if !valid_provider_session(conversation) {
            return None;
        }
        let dir = home.join(".gemini").join("antigravity-cli").join("brain").join(conversation).join(".system_generated");
        Some(Looker { home: home.to_path_buf(), dir, conversation: conversation.to_string(), members: Kept::default(), board: Kept::default(), roles: HashMap::new(), stores: HashMap::new() })
    }

    /// When the store of `id` was last written (seconds); none for one that is not there, and for one that nothing was written to since `since`.
    fn written(&mut self, id: &str, since: u64) -> Option<(u64, [u64; 4])> {
        if !self.stores.contains_key(id) {
            let reader = Reader::new(store_path(&self.home, id)?);
            self.stores.insert(id.to_string(), Store { reader, seen: None, rest: Rest::default() });
        }
        let now = self.stores[id].reader.signature()?;
        let log = if now[2] == 0 { 0 } else { now[3] }; // (an empty log is made by whoever only opens the store)
        let at = now[1].max(log) / 1_000_000_000;
        (at >= since).then_some((at, now))
    }

    fn rest(&mut self, id: &str, now: [u64; 4]) -> Rest {
        let Some(store) = self.stores.get_mut(id) else { return Rest::default() };
        if store.seen != Some(now) {
            if let Ok(rest) = store.reader.rest() {
                (store.seen, store.rest) = (Some(now), rest);
            }
        }
        store.rest.clone()
    }

    /// The helpers of the program that was started at `since` (unix seconds): the ones at work first, then the newest.
    pub(super) fn look(&mut self, since: u64) -> Vec<Helper> {
        let members = self.members.look(&self.dir.join("swarm/members.json"), MAX_LIST, members).clone();
        let mut found = Vec::new();
        if !members.is_empty() {
            let board = self.board.look(&self.dir.join("swarm/board.jsonl"), BOARD_TAIL, |text| Some(board(text))).clone();
            for m in members.iter().filter(|m| !m.ended) {
                let Some((at, _)) = self.written(&m.conversation, since) else { continue };
                let doing = if m.works { Doing::Works } else { Doing::Waits };
                found.push(Helper { name: short(&m.name, NAME), what: "swarm".into(), model: m.model.clone(), doing, at, words: board.get(&m.name).cloned().unwrap_or_default() });
            }
        }
        let of_the_swarm: HashSet<&str> = members.iter().map(|m| m.conversation.as_str()).collect();
        let files = std::fs::read_dir(self.dir.join("subagents")).into_iter().flatten().flatten().take(MAX_FILES);
        for id in files.filter_map(|f| f.file_name().to_str()?.strip_suffix(".json").map(str::to_string)) {
            if of_the_swarm.contains(id.as_str()) || id == self.conversation {
                continue;
            }
            let Some((at, now)) = self.written(&id, since) else { continue };
            let (role, state, model) = self.roles.entry(id.clone()).or_default().look(&self.dir.join("subagents").join(format!("{id}.json")), MAX_LIST, |text| {
                let v: Value = serde_json::from_str(text).ok()?;
                let of = |key: &str| v["subagentDescriptor"][key].as_str().filter(|t| !t.trim().is_empty());
                let model = v["model"].as_str().filter(|t| !t.trim().is_empty()).or_else(|| of("model")).unwrap_or("");
                Some((short(of("role").or(of("typeName")).unwrap_or("Helper"), NAME), v["state"].as_str().unwrap_or("").to_string(), short(model, MODEL)))
            }).clone();
            if state.is_empty() {
                continue; // it is being written
            }
            let rest = self.rest(&id, now);
            let doing = if rest.rests || state.ends_with("_KILLED") { Doing::Done } else { Doing::Works };
            found.push(Helper { name: role, what: "sub-agent".into(), model, doing, at, words: short(rest.said.as_deref().unwrap_or(""), WORDS) });
        }
        found.sort_by(|a, b| a.doing.cmp(&b.doing).then(b.at.cmp(&a.at)).then_with(|| a.name.cmp(&b.name)));
        found
    }
}

/// What a session needs to be looked at: its conversation, its account and since when its program runs.
fn want(s: &Session) -> Option<(String, String, Option<String>, u64)> {
    if s.purged || s.provider != "agy" || s.state != State::Running || s.agent_pid == 0 {
        return None;
    }
    Some((s.id.clone(), s.codex_thread.clone()?, s.account.clone(), s.state_at))
}

/// One look at every agy session whose program runs.
pub(super) fn tick(shared: &Shared, lookers: &mut HashMap<String, Looker>, port: &dyn AccountsPort) {
    let sessions: Vec<_> = shared.sessions.read().unwrap().clone();
    let mut now = HashMap::new();
    let mut looked = HashSet::new();
    for (session, conversation, account, since) in sessions.iter().filter_map(|s| want(&s.lock().unwrap_or_else(|e| e.into_inner()))) {
        if lookers.get(&session).is_none_or(|l| l.conversation != conversation) {
            let home = match account.as_deref() {
                Some(a) if port.ssh_host(shared, a).is_some() => None, // files on another machine are not read from here
                Some(a) => port.provider_home(shared, a),
                None => super::agy::home(),
            };
            let Some(looker) = home.and_then(|h| Looker::new(&h, &conversation)) else { continue };
            lookers.insert(session.clone(), looker);
        }
        let Some(looker) = lookers.get_mut(&session) else { continue };
        let found = looker.look(since);
        looked.insert(session.clone());
        if !found.is_empty() {
            let works = found.iter().filter(|h| h.doing == Doing::Works).count() as u32;
            now.insert(session, (works, found.iter().take(MOST).map(Helper::told).collect()));
        }
    }
    lookers.retain(|session, _| looked.contains(session));
    *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
}

/// How many helpers of the session work now, as last looked at: they are of the program that runs and end with it.
pub fn at_work(session: &str) -> u32 {
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|f| f.get(session)).map_or(0, |found| found.0)
}

/// The keys of the status line of a session: `helpers`, and `background`, how many of them work.
pub fn annotate(entry: &mut Value, s: &Session) {
    if want(s).is_none() {
        return;
    }
    let found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    let Some((works, list)) = found.as_ref().and_then(|f| f.get(&s.id)) else { return };
    if *works > 0 {
        entry["background"] = json!(works);
        if entry["activity"] == "idle" {
            entry["waiting"] = json!(true); // (`core::status_entry` says the same of the work the program itself counts)
        }
    }
    entry["helpers"] = json!(list);
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/helpers_tests.rs"]
mod tests;

//! Sessions, durable sequenced logs, and subscriber queues.
//! Each session keeps a bounded window in memory and writes records to owner-only `.seg` files.

use serde_json::{json, Value};
use std::collections::{hash_map::RandomState, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::hash::BuildHasher;
use std::sync::{atomic::AtomicBool, mpsc::SyncSender, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use lico_util::hex::hex;

pub use crate::log::{Log, LogView, Recovery};

pub const SNAPSHOT_LINES: usize = 40;
pub const MAX_TRACKED_INPUTS: usize = 65536;
pub const MAX_APPROVALS: usize = 64;
const _: () = assert!(crate::echo::PERSON_BYTES == crate::wire::MAX_INPUT_TEXT, "all of what a person typed is recorded");

pub fn obj(value: Value) -> serde_json::Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

// ---------------------------------------------------------------- subscribers
struct Queue {
    lines: VecDeque<Arc<Vec<u8>>>,
    bytes: usize,
}

pub struct Sub {
    queue: Mutex<Queue>,
    pub wake: Condvar,
    cap_bytes: usize,
    pub closed: AtomicBool,
    overflowed: Mutex<HashSet<String>>,
    room_wait: Duration,
}

/// How long a replay waits for a reader that takes nothing before it tells it to begin again.
const ROOM_WAIT: Duration = Duration::from_secs(5);

pub fn encode(mut body: serde_json::Map<String, Value>) -> Arc<Vec<u8>> {
    let mut all = serde_json::Map::new();
    all.insert("v".into(), json!(1));
    all.append(&mut body);
    let mut bytes = serde_json::to_vec(&Value::Object(all)).unwrap_or_default();
    bytes.push(b'\n');
    Arc::new(bytes)
}

impl Sub {
    pub fn new(cap_bytes: usize) -> Arc<Sub> {
        Sub::waiting(cap_bytes, ROOM_WAIT)
    }

    /// A queue that waits `room_wait` for room: the rule is the one of `new`, only the time differs (a test of the rule does not wait five seconds).
    pub(crate) fn waiting(cap_bytes: usize, room_wait: Duration) -> Arc<Sub> {
        Arc::new(Sub {
            queue: Mutex::new(Queue { lines: VecDeque::new(), bytes: 0 }),
            wake: Condvar::new(),
            cap_bytes,
            closed: AtomicBool::new(false),
            overflowed: Mutex::new(HashSet::new()),
            room_wait,
        })
    }

    /// Queue a reply or notice regardless of the cap (replies are small and rare).
    pub fn push(&self, line: Arc<Vec<u8>>) {
        let mut queue = self.queue.lock().unwrap();
        if queue.bytes > self.cap_bytes.saturating_mul(4) {
            // a peer that never reads its replies is cut off instead of growing the host
            self.closed.store(true, std::sync::atomic::Ordering::Relaxed);
            queue.lines.clear();
            queue.bytes = 0;
            self.wake.notify_one();
            return;
        }
        queue.bytes += line.len();
        queue.lines.push_back(line);
        self.wake.notify_one();
    }

    /// Queue a record; true means this subscriber must be dropped (it fell behind).
    /// The caller never waits for a slow reader.
    pub fn offer(&self, session: &str, line: Arc<Vec<u8>>) -> bool {
        if self.overflowed.lock().unwrap().contains(session) {
            return true;
        }
        let mut queue = self.queue.lock().unwrap();
        if queue.bytes + line.len() > self.cap_bytes {
            self.overflowed.lock().unwrap().insert(session.to_string());
            let notice = encode(obj(json!({"ev": "overflow", "session": session})));
            queue.bytes += notice.len();
            queue.lines.push_back(notice);
            self.wake.notify_one();
            return true;
        }
        queue.bytes += line.len();
        queue.lines.push_back(line);
        self.wake.notify_one();
        false
    }

    pub fn clear_overflow(&self, session: &str) {
        self.overflowed.lock().unwrap().remove(session);
    }

    /// The lines waiting in the queue, taken out (the tests read what was pushed to a connection).
    #[cfg(any(test, feature = "testing"))]
    pub fn drain(&self) -> Vec<String> {
        let mut queue = self.queue.lock().unwrap();
        queue.bytes = 0;
        queue.lines.drain(..).map(|l| String::from_utf8_lossy(&l).to_string()).collect()
    }

    pub fn pop_wait(&self) -> Option<Arc<Vec<u8>>> {
        let mut queue = self.queue.lock().unwrap();
        while queue.lines.is_empty() && !self.closed.load(std::sync::atomic::Ordering::Relaxed) {
            queue = self.wake.wait(queue).unwrap();
        }
        let line = queue.lines.pop_front()?;
        queue.bytes -= line.len();
        Some(line)
    }

    /// Wait (bounded) until the queue is below half its cap; used by replay so that a
    /// long replay flows at the reader's pace instead of overflowing it.
    pub fn wait_room(&self) -> bool {
        let deadline = Instant::now() + self.room_wait;
        while Instant::now() < deadline {
            if self.queue.lock().unwrap().bytes < self.cap_bytes / 2 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

// ---------------------------------------------------------------- sessions
#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Running,
    Exited,
    Disconnected, // the provider is gone; the session can be resumed
}

#[derive(Clone, Copy, PartialEq)]
pub enum InputState {
    Accepted,
    Submitted,
    Observed,
    Failed,
}

/// The most inputs a session keeps for a program that has not taken them, and their bytes: more is not kept (it is in the record all the same).
const MAX_WAITING: usize = 1024;
const MAX_WAITING_BYTES: usize = 2 * 1024 * 1024;

/// The command that makes the conversation shorter (M31-P07v). It is not a word into the turn that runs: agy ends its work at it (measured with 1.6.4), so it waits for the end of the turn.
pub fn compacts(text: &str) -> bool {
    text.trim_start().strip_prefix("/compact").is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

impl InputState {
    pub fn name(self) -> &'static str {
        match self {
            InputState::Accepted => "accepted",
            InputState::Submitted => "submitted",
            InputState::Observed => "observed",
            InputState::Failed => "failed",
        }
    }
}

/// A conversation kept on another computer whose lines are not on the screen is read there when its tab is looked at, without holding the record (`M30-P06`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Looked {
    /// A look is under way: a second one is not begun.
    pub busy: bool,
    /// A look that failed was said in the tab: a later one that fails again says nothing more.
    pub failed: bool,
    /// How many messages of the record a look put on the screen: a start that finds more shows the rest (another computer went on with the conversation since).
    pub shown: Option<usize>,
}

pub struct Session {
    pub id: String,
    pub text_mode: bool, // records are UTF-8 lines (a provider session), not bytes to show as hex
    pub purged: bool, // the session was deleted: nothing may be written for it again
    pub generation: u64,
    pub producing: bool,
    pub state: State,
    pub state_at: u64, // when the state last changed (unix seconds); kept after a disconnect
    pub last_active_at: u64, // when the session last received input or provider turn activity (never pure state changes)
    pub auto_title: Option<String>, // derived from the first user prompt (`>> `) when unnamed
    pub codex: Option<Box<dyn std::any::Any + Send>>, // the link of a Codex program (`codex::Link`), erased so that the session names no adapter (`program`)
    pub claude: Option<Box<dyn std::any::Any + Send>>, // the link of a Claude program (`claude::Link`), the same
    pub driver: Option<Box<dyn lico_driver::Link>>, // the link of a session of a driver kind, such as `local` (M16-P06)
    pub mode: &'static str, // "auto" (permissions skipped, the default of a new session) or "default" (the provider asks for what needs approval)
    pub provider: &'static str, // "codex" or "claude" for a provider session, empty otherwise
    pub settings: crate::kept::Settings, // what the person chose: folder, name, model, effort
    pub codex_thread: Option<String>,
    pub earlier: Vec<crate::kept::Earlier>, // the conversations it went on from (M33-P34), the oldest first; `went_on` adds to it
    counted: Vec<crate::contexts::Context>, // its contexts, the oldest first and the one that goes on last (M33-P59); `begins_context` adds to them
    window: VecDeque<(i64, Vec<u8>)>,
    window_cap: usize,
    pub next_seq: i64,
    pub bytes_total: i64,
    log: Log,
    pub subs: Vec<Arc<Sub>>,
    salt: u64, // of the keys below: nobody outside can choose two requests with one key
    inputs: HashMap<u64, InputState>,
    input_order: VecDeque<u64>,
    pub log_failed: bool,
    pub approvals: Vec<(i64, String)>,
    pub agent_pid: u32,
    pub account: Option<String>, // the account this session is bound to for its whole life (until a rebind of a dead session)
    pub credential_generation: u64,
    pub busy: bool, // a turn is in progress, as the provider reported it (never inferred from silence)
    pub busy_since: u64, // when the open turn began (unix seconds); meaningful while `busy`
    pub last_event_at: u64, // when the provider last sent anything (unix seconds); meaningful while `busy`
    pub resting: bool, // the turn is open and the agent works at nothing: it waits for work of its own that runs beside it, as the program shows (agy, M31-P10); over with the turn
    pub background: u32, // the background tasks that run now, as the program last said (Claude's `background_tasks_changed`, M31-P07r); 0 when it says nothing of them
    pub tasks: tasks::Tasks, // the same tasks one by one, with the last ones that ended (M31-P16)
    pub model: Option<String>, // the model the provider reported, never guessed
    pub account_issue: Option<String>, // what the provider reported about the account (authentication, limit); cleared by a successful turn
    pub broker_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>, // ends the key broker of this session's provider
    pub process_group: bool, // the process leads its own group (a provider and its helpers): stop the whole group
    pub approval_counter: i64, // approval ids are never reused within a session, across restarts too
    pub input_tx: Option<SyncSender<String>>, // lines for the agent's standard input; a writer thread owns the pipe
    pub incoming_hops: u32, // how many sessions in a row forwarded the deepest text this session received in the last `HOPS_MEMORY` seconds (0: a person's); see `count_hops`
    pub hops_set_at: u64, // when `incoming_hops` was last set or raised (unix seconds; 0: long ago, a count made by hand in a test)
    pub pending: crate::pending_state::Pending, // what this session's agent asked for that waits for the person (S04)
    pub made_by: Option<String>, // the session whose agent asked for this one with `create` (S04c); kept with the count of steps, so that the limits of `create` hold over a new version (M31-P07x)
    pub finished_seq: i64, // last sequence number at which a provider turn finished (`-1` until a turn finishes; `>> ` echo never updates it)
    pub unshown: bool, // the conversation is kept on another computer and its lines are not on the screen yet: the next start shows them from the record there (`M30-P02`); in memory only
    pub looked: Looked, // the look at the record of such a conversation when its tab is looked at (`M30-P06`); in memory only
    pub tab_closed: bool, // dismissed from the workbench tab bar (`×`, `/exit`, `/quit`); conversation stays resumable in `Chats`
    pub peer_turn: crate::peer_turn::PeerTurn, // approved agent-to-agent (`mcp__lico__send`) reply routing state
    pub offered: lico_offered::Offered, // what the program offers for the model and the effort (M25-P14): Codex and agy fill it; Claude's lists come from its help
    pub choice: lico_offered::Waits, // the model and the effort chosen while a turn runs: they are for the turns after it (M33-P05)
    pub choosing: bool,              // the turn has ended and the program is being told of them
    pub waiting: Vec<(String, String)>, // inputs the program has not taken up yet: the request id and the text it was given (`wait`)
    pub compacting: bool,               // the program is at work on `/compact`
    pub going_on: bool, // the program is being changed for one with an empty context (M33-P17): an input waits (`waiting`) until the new one is there; the next build of the host is told of it
    pub begins_anew: bool, // the conversation that went on by itself had no turn yet: a start of the program opens a new one (`to_open`), not the full one before it
    pub went_on_from: u64, // the generation before that change: an input of a window that has not heard of it is for this session all the same (0: none)
    pub cut: bool, // a turn was ended for that change: its work is to go on, in the new context or in the one it was in (M36-P01)
    pub told: Option<(String, String)>, // the words of the hand-over, while the program they are for is not there yet: the request id and the text (M36-P01)
    pub keeps_waiting: bool, // the change came to no program: what waits is for the next start, whoever asks for it (M36-P01)
    pub opened: bool, // the program that runs has said that it is there and its conversation is open: a process that was started only may end at once (M36-P01; Claude and agy say it, a start of Codex returns with it)
    pub closes: bool, // the person closed the session while its program is changed: the change ends as a closed session (M36-P01)
    pub emptying: Option<i64>, // the program was asked to empty its conversation and has not said that it did (M36-P02): the last record that the words for the new one know
    pub gone_over: bool, // what waits was given to the program that runs after a change (M36-P02): until it has taken all of it up, a host that ends loses none of it
    pub stopping: bool, // the person ended the turn that runs, and the program has not said that it is over: its work is not to go on (M36-P02)
    pub made_for_it: bool, // the session was made for another one that goes on in it, and is not the one that goes on yet: nobody is told of it (`core::keep_aside`) and it takes no input (M36-P01)
    pub renewing: bool, // a change of its program was asked for and is not over: a second one is not begun, and a close is told to it (`closes`); its own program may be at work until the new one is there (M36-P01)
}

/// How long the count of steps in a row (`incoming_hops`) is held against a shallower text from another session, so that a third session cannot reset a chain
/// by sending a short text (F4 of the gate verifier); a count older than this is replaced by the next text from a session.
pub const HOPS_MEMORY: u64 = 600;

/// Where an accepted input came from: a person typing, another session's text (S03a) with the number of sessions in a row that forwarded it, or the host's own
/// word to the session (S04: what became of a request). The last is not a step on a chain and does not change the count. `Session(0)` is a person's send that
/// names a sending session (`transfer::deliver` is the only place that makes `Session(n)`; a session's own text carries 1 or more): it counts as a person's text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Origin {
    Person,
    Voice,
    Session(u32),
    PeerReply,
    PeerReplySession(u32),
    Host,
}

impl Origin {
    /// True when the input came directly from the human (typed or voice-dictated).
    pub fn is_human(self) -> bool {
        matches!(self, Origin::Person | Origin::Voice)
    }
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

pub fn rec_line(session: &str, generation: u64, seq: i64, data: &[u8], text: bool) -> Arc<Vec<u8>> {
    let mut body = obj(json!({"ev": "rec", "session": session, "generation": generation, "seq": seq, "data": hex(data)}));
    if text {
        body.insert("text".into(), Value::String(String::from_utf8_lossy(data).into_owned()));
    }
    encode(body)
}

impl Session {
    pub fn new(id: String, producing: bool, dir: &Path, retain: usize, window_cap: usize) -> Session {
        let log = Log::new(dir, &id, retain);
        let now = now_secs();
        Session {
            id,
            text_mode: false,
            purged: false,
            generation: 1,
            codex: None,
            claude: None, driver: None,
            provider: "",
            settings: crate::kept::Settings::default(),
            mode: "auto",
            codex_thread: None,
            earlier: Vec::new(),
            counted: vec![crate::contexts::Context { began: now, ..Default::default() }],
            producing,
            state: State::Running,
            state_at: now,
            last_active_at: now,
            auto_title: None,
            window: VecDeque::new(),
            window_cap,
            next_seq: 0,
            bytes_total: 0, log,
            subs: Vec::new(),
            salt: RandomState::new().hash_one(0u8),
            inputs: HashMap::new(),
            input_order: VecDeque::new(),
            log_failed: false,
            approvals: Vec::new(),
            agent_pid: 0,
            account: None,
            credential_generation: 0,
            busy: false, resting: false, background: 0, tasks: tasks::Tasks::default(),
            busy_since: 0,
            last_event_at: 0,
            model: None,
            account_issue: None,
            broker_stop: None,
            process_group: false,
            approval_counter: 0,
            input_tx: None,
            incoming_hops: 0,
            hops_set_at: 0,
            pending: Default::default(),
            made_by: None,
            finished_seq: -1,
            unshown: false,
            looked: Looked::default(),
            tab_closed: false,
            peer_turn: Default::default(),
            offered: Default::default(),
            waiting: Vec::new(), compacting: false, choice: Default::default(), choosing: false, going_on: false, begins_anew: false, went_on_from: 0, cut: false, told: None, keeps_waiting: false, opened: false, closes: false, made_for_it: false, renewing: false, emptying: None, gone_over: false, stopping: false,
        }
    }

    pub fn mark_finished(&mut self) {
        self.stopping = false;
        if self.last_seq() >= 0 {
            self.finished_seq = self.last_seq();
        }
        self.last_active_at = now_secs().max(self.last_active_at);
    }

    /// Change the state and remember when (the last known state keeps its time after a disconnect).
    /// A turn opens or closes, as the provider says; opening stamps the start, closing forgets it.
    pub fn set_busy(&mut self, busy: bool) {
        let was_busy = self.busy;
        if busy && !was_busy {
            self.busy_since = now_secs();
            self.last_event_at = self.busy_since;
            self.last_active_at = self.busy_since.max(self.last_active_at);
        }
        self.busy = busy;
        self.stopping &= busy;
        self.compacting &= busy;
        if !busy || !was_busy {
            self.resting = false;
        }
    }

    /// An input was handed to a program that is at work and has not taken it up yet (M31-P07x). It is kept until the program says so (`advance_input`), so that a program that is started again gets it once more.
    /// False when there are too many already: it is not kept.
    pub fn wait(&mut self, request_id: &str, text: String) -> bool {
        let kept = self.waiting.len() < MAX_WAITING && self.waiting.iter().map(|(_, t)| t.len()).sum::<usize>() + text.len() <= MAX_WAITING_BYTES;
        if kept {
            self.waiting.push((request_id.to_string(), text));
            crate::flags::mark_dirty();
        }
        kept
    }

    /// Lets go of what waited for a program that is gone.
    pub fn drop_waiting(&mut self) {
        self.waiting.clear();
        (self.keeps_waiting, self.gone_over) = (false, false);
        crate::flags::mark_dirty();
    }

    /// The program says which conversation it holds. One that takes the place of another is the same session gone on (M33-P34): the one before it is remembered, so that it is no conversation of its own.
    pub fn holds(&mut self, conversation: &str) {
        let before = self.codex_thread.replace(conversation.to_string());
        self.went_on(before);
        self.context_holds(conversation);
        crate::flags::mark_dirty();
    }

    /// Remembers `before` as a conversation this session went on from, unless it is the one it holds.
    pub fn went_on(&mut self, before: Option<String>) {
        self.names_context(before.clone());
        let one = |conversation| crate::kept::Earlier { provider: self.provider.to_string(), account: self.account.clone(), conversation };
        let before = before.map(one);
        self.went_on_from_all(before.into_iter().collect());
    }

    /// Remembers all of `before`, the oldest first, each once and never the one it holds.
    pub fn went_on_from_all(&mut self, before: Vec<crate::kept::Earlier>) {
        for one in before {
            self.earlier.retain(|e| *e != one);
            self.earlier.push(one);
        }
        let (provider, held) = (self.provider, self.codex_thread.clone());
        self.earlier.retain(|e| e.provider != provider || Some(&e.conversation) != held.as_ref());
        let over = self.earlier.len().saturating_sub(crate::kept::MOST_EARLIER);
        self.earlier.drain(..over);
    }

    /// The conversation a start of the program opens: none for a new one.
    pub fn to_open(&self) -> Option<String> {
        self.codex_thread.clone().filter(|_| !self.begins_anew)
    }

    /// Whether the conversation is being made shorter (`runs`), or will be when the turn that runs has ended (`waits`).
    pub fn compaction(&self) -> Option<&'static str> {
        if lico_driver::local_kind(self.provider) { return None; } // it has no such command: the words go to the model
        if self.compacting { Some("runs") } else { self.waiting.iter().any(|(_, text)| compacts(text)).then_some("waits") }
    }

    /// The provider said something (any message, whether or not it became a line).
    pub fn heard(&mut self) {
        let now = now_secs();
        self.last_event_at = now;
        if self.busy {
            self.last_active_at = now.max(self.last_active_at);
        }
    }

    pub fn set_state(&mut self, state: State) {
        let changes = self.going_on && !self.purged && !self.log_failed; // (its program is changed: the session is not over with it, and keeps what it holds, M36-P01)
        let state = if changes && state == State::Exited { State::Disconnected } else { state };
        if self.state != state {
            let now = now_secs();
            self.opened &= state == State::Running;
            self.state = state;
            self.state_at = now;
            if state != State::Running {
                if state == State::Disconnected && !changes { self.keep_deferred(now); }
                if state == State::Exited { self.choice = Default::default(); } else { self.settle_choice(); }
                if !changes { self.peer_turn.reset_process(); self.gone_over = false; }
                if self.emptying.take().is_some() && !changes { self.cut = false; } // (nobody can say any more that the conversation is empty: the words that stand for a new one decide what the next start begins)
                self.background = 0; // they ended with the process
                self.tasks.clear();
            }
            if state == State::Exited {
                self.drop_requests(); // nobody is left to tell what became of them
            }
            crate::flags::mark_dirty();
        }
    }

    /// A session found on disk after a restart: its history and bindings, no process, state `disconnected`.
    pub fn recovered(entry: &crate::kept::Entry, dir: &Path, retain: usize, window_cap: usize) -> (Session, Recovery) {
        let (log, next, report) = Log::recover(dir, &entry.session, retain);
        let mut s = Session::new(entry.session.clone(), false, dir, retain, window_cap);
        s.log = log;
        s.next_seq = next;
        s.bytes_total = s.log.disk_bytes() as i64;
        s.text_mode = true;
        s.generation = entry.generation;
        s.provider = if entry.provider == "claude" { "claude" } else { lico_driver::get(&entry.provider).map_or("codex", |d| d.kind()) };
        s.codex_thread = entry.provider_session.clone();
        s.account = entry.account.clone(); // (before the next step, which asks for a conversation of the same account)
        (s.earlier, s.counted) = (entry.earlier.clone(), entry.contexts.clone());
        s.mode = entry.mode;
        s.settings = entry.settings.clone();
        s.credential_generation = entry.credential_generation;
        s.state = State::Disconnected;
        s.state_at = if entry.state_at > 0 { entry.state_at } else { now_secs() };
        s.last_active_at = if entry.last_active_at > 0 { entry.last_active_at } else { s.state_at };
        s.auto_title = entry.auto_title.as_deref().filter(|t| !t.trim_start().starts_with('/')).map(str::to_string);
        s.tab_closed = entry.tab_closed;
        s.waiting = entry.waiting.clone();
        s.keeps_waiting = entry.keeps_waiting;
        s.made_by = entry.made_by.clone();
        (s.incoming_hops, s.hops_set_at) = entry.hops;
        let from = (next - window_cap as i64).max(0);
        if let Ok(records) = s.log.view().read(from, next, window_cap) {
            s.window = records.into_iter().collect();
        }
        if s.codex_thread.is_none() && !s.stands_on_another_account() { s.leads_back(); } // (the host ended in the middle of a change)
        s.counts_its_lines();
        if s.auto_title.is_none() {
            let mut derived = None;
            let _ = s.log.view().scan_each(|_, bytes| {
                if let Some(rest) = std::str::from_utf8(bytes).ok().and_then(|t| t.strip_prefix(">> ")).filter(|r| !r.starts_with('[')) {
                    derived = crate::wire::derive_auto_title(rest);
                    if derived.is_some() { return false; }
                }
                true
            });
            s.auto_title = derived;
        }
        if s.auto_title != entry.auto_title {
            crate::flags::mark_dirty();
        }
        (s, report)
    }

    pub fn has_conversation(&self) -> bool {
        self.finished_seq >= 0 || self.auto_title.is_some() || self.settings.name.is_some() || !self.inputs.is_empty() || self.window.iter().any(|(_, b)| b.starts_with(b">> ")) || self.next_seq > 2
    }

    pub fn sync_log(&mut self) { self.log.sync(); }
    pub fn last_seq(&self) -> i64 { self.next_seq - 1 }
    pub fn oldest(&self) -> i64 { self.log.oldest(self.next_seq) }
    pub fn mem_start(&self) -> i64 { self.window.front().map_or(self.next_seq, |r| r.0) }
    pub fn log_view(&self) -> LogView { self.log.view() }
    pub fn stamps(&self, from: i64, until: i64) -> crate::stamps::Answer { self.log.stamps(from, until) }
    /// The lines are kept in the memory of the host from now on and in no file of this computer (`Log::to_memory`): the conversation is kept on another computer.
    pub fn lines_in_memory(&mut self) { self.log.to_memory(); }
    pub fn keeps_lines_in_memory(&self) -> bool { self.log.in_memory() }
    pub fn purge_log(&mut self) { self.log.purge(); }
    pub fn disk_bytes(&self) -> usize { self.log.disk_bytes() }

    pub fn append(&mut self, data: Vec<u8>) { self.append_at(data, None) }
    pub fn append_at(&mut self, data: Vec<u8>, secs: Option<u64>) { // written as of `secs`: a conversation said earlier and read back (`M25-P31`); `None` is now
        if self.log_failed || self.purged {
            return; // a failed log ends the session; a purged session never writes again
        }
        if data.starts_with(b"[tool]") || data.starts_with(b"$ ") { self.peer_turn.work_goes_on(); } // a step of the work: the person's words in the middle of it are answered
        let seq = self.next_seq;
        if let Err(error) = self.log.append(seq, &data, secs) {
            // the record is not sequenced, shown or replayable without its log entry: end the session
            self.log_failed = true;
            self.set_state(State::Exited);
            self.input_tx = None;
            self.stop_process();
            eprintln!("log write failed for {}: {error}", self.id);
            return;
        }
        self.next_seq += 1;
        self.bytes_total += data.len() as i64;
        let line = rec_line(&self.id, self.generation, seq, &data, self.text_mode);
        if self.window.len() == self.window_cap {
            self.window.pop_front();
        }
        self.window.push_back((seq, data));
        let id = self.id.clone();
        self.subs.retain(|sub| !sub.offer(&id, line.clone()));
    }

    pub fn window_after(&self, cursor: i64) -> Vec<(i64, Vec<u8>)> {
        self.window.iter().filter(|r| r.0 > cursor).cloned().collect()
    }

    pub fn snapshot(&self) -> serde_json::Map<String, Value> {
        let skip = self.window.len().saturating_sub(SNAPSHOT_LINES);
        let lines: Vec<Value> = self
            .window
            .iter()
            .skip(skip)
            .map(|(seq, data)| {
                if self.text_mode {
                    json!([seq, String::from_utf8_lossy(data)])
                } else {
                    json!([seq, format!("{:08} {}", seq, hex(&data[..data.len().min(44)]))])
                }
            })
            .collect();
        let mut body = obj(json!({"session": self.id, "generation": self.generation, "seq": self.last_seq(), "lines": lines}));
        if self.text_mode {
            body.insert("text".into(), json!(true));
        }
        body
    }

    // ---- input bookkeeping: a request id is dispatched at most once within the tracked window
    fn key(&self, request_id: &str) -> u64 {
        crate::wire::fnv1a([&self.salt.to_le_bytes()[..], request_id.as_bytes()].concat().as_slice()).0 // the same in every build of the host (M31-P12)
    }

    pub fn input_state(&self, request_id: &str) -> Option<InputState> {
        self.inputs.get(&self.key(request_id)).copied()
    }

    pub fn track_input(&mut self, request_id: &str) {
        let key = self.key(request_id);
        self.inputs.insert(key, InputState::Accepted);
        self.input_order.push_back(key);
        while self.input_order.len() > MAX_TRACKED_INPUTS {
            if let Some(old) = self.input_order.pop_front() {
                self.inputs.remove(&old);
            }
        }
    }

    pub fn accept_deferred_peer(&mut self, request_id: &str, origin: Origin, now: u64) {
        self.count_hops(origin, now);
        self.last_active_at = now.max(self.last_active_at);
        self.track_input(request_id);
    }

    /// The program is gone and never had the replies that were held back: they are in the record and wait for the next one, as every input it did not take up.
    fn keep_deferred(&mut self, now: u64) {
        for held in std::mem::take(&mut self.peer_turn.deferred_replies) {
            self.peer_turn.next_reply_slot = held.reply_slot; // (its turn is the one of its call)
            self.record_flushed_peer(&held.shown_text, now);
            self.wait(&held.request_id, held.send_text);
        }
    }

    pub fn record_flushed_peer(&mut self, text: &str, now: u64) {
        self.last_active_at = now.max(self.last_active_at);
        self.peer_turn.on_record_input(false);
        self.append(b"[peer reply]".to_vec());
        for record in crate::echo::records_from(text, true) { self.append(record.into_bytes()); } // once for each input the host accepts
    }

    pub fn record_input(&mut self, request_id: &str, text: &str, origin: Origin, now: u64) {
        self.count_hops(origin, now);
        self.last_active_at = now.max(self.last_active_at);
        if origin.is_human() && self.auto_title.is_none() {
            if let Some(title) = crate::wire::derive_auto_title(text) {
                self.auto_title = Some(title);
                crate::flags::mark_dirty();
            }
        }
        let is_person = matches!(origin, Origin::Person | Origin::Voice | Origin::Session(0));
        let question = matches!(origin, Origin::Session(hops) if hops >= 1) && !crate::flags::is_create_prompt();
        if question { self.peer_turn.on_record_question() } else { self.peer_turn.on_record_input(is_person) }
        if question {
            self.append(b"[peer turn started]".to_vec());
        } else if matches!(origin, Origin::PeerReply | Origin::PeerReplySession(_)) {
            self.append(b"[peer reply]".to_vec());
        } else if origin == Origin::Host {
            self.append(b"[host notice]".to_vec());
        } else if origin == Origin::Voice {
            self.append(b"[voice]".to_vec());
        } else if is_person {
            self.append(b"[person]".to_vec()); // every text has the mark of who wrote it, so that no reader has to guess it from the text or from what stands before it
        }
        for record in crate::echo::records_from(text, !origin.is_human()) { self.append(record.into_bytes()); }
        self.track_input(request_id);
    }

    /// Update `incoming_hops`: person inputs (`Person` / `Voice` / `Session(0)`) reset to 0; deeper or expired (`> HOPS_MEMORY`) session inputs replace it; host/implicit-reply inputs leave it unchanged.
    fn count_hops(&mut self, origin: Origin, now: u64) {
        let (hops, taken) = match origin {
            Origin::Person | Origin::Voice | Origin::Session(0) | Origin::PeerReplySession(0) => (0, true), // zero is made only by a person's act that names a session; a session's own text carries 1 or more
            Origin::Session(hops) | Origin::PeerReplySession(hops) => (hops, hops > self.incoming_hops || self.hops_set_at == 0 || now.saturating_sub(self.hops_set_at) > HOPS_MEMORY),
            Origin::Host | Origin::PeerReply => return,
        };
        if taken {
            (self.incoming_hops, self.hops_set_at) = (hops, now);
        }
    }

    /// Add a subscriber once: a second subscription of one connection must not double delivery.
    pub fn add_sub(&mut self, sub: &Arc<Sub>) {
        if !self.subs.iter().any(|s| Arc::ptr_eq(s, sub)) {
            self.subs.push(sub.clone());
        }
    }

    /// Advance an input to a later state (never backwards) and tell the viewers.
    pub fn advance_input(&mut self, request_id: &str, to: InputState) {
        let rank = |s: InputState| s as u8;
        let key = self.key(request_id);
        let Some(current) = self.inputs.get(&key).copied() else { return };
        if rank(to) <= rank(current) {
            return;
        }
        self.inputs.insert(key, to);
        if rank(to) >= rank(InputState::Observed) {
            if let Some(at) = self.waiting.iter().position(|(id, _)| id == request_id) {
                let (_, text) = self.waiting.remove(at);
                self.compacting = to == InputState::Observed && compacts(&text);
                if self.gone_over { crate::flags::mark_soon() } else { crate::flags::mark_dirty() } // (the registry has it still, and a host that starts again gives it once more)
                self.gone_over &= !self.waiting.is_empty();
            }
        }
        if to != InputState::Accepted {
            let line = encode(obj(json!({"ev": "input", "session": self.id, "request_id": request_id, "state": to.name()})));
            for sub in &self.subs {
                sub.push(line.clone());
            }
        }
    }

    /// End the agent or provider process (the whole group for a provider); a pid that was already
    /// reaped is zero and never signalled.
    pub fn stop_process(&mut self) {
        self.stop_broker();
        if self.agent_pid != 0 {
            let target = if self.process_group { -(self.agent_pid as i32) } else { self.agent_pid as i32 };
            unsafe { kill(target, 9) };
            self.agent_pid = 0;
        }
    }

    pub fn stop_broker(&mut self) {
        if let Some(stop) = self.broker_stop.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn add_approval(&mut self, number: i64, prompt: String) {
        if self.approvals.len() >= MAX_APPROVALS {
            return; // a bounded number of pending approvals
        }
        let prompt: String = prompt.chars().take(200).collect();
        let line = encode(obj(json!({"ev": "approval", "session": self.id, "approval_id": number, "prompt": prompt})));
        self.approvals.push((number, prompt));
        for sub in &self.subs {
            sub.push(line.clone());
        }
    }
}
mod changing;
mod choice;
mod counted;
mod handed;
pub mod tasks;
#[cfg(test)]
#[path = "../../../tests/components/core/unit/session_log_tests.rs"]
mod log_tests;
#[cfg(test)]
#[path = "../../../tests/components/core/unit/session_queue_tests.rs"]
mod queue_tests;
#[cfg(test)]
#[path = "../../../tests/components/core/unit/session_rules_tests.rs"]
mod rules_tests;

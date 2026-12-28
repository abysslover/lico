//! The session kind `agy` (M25): Antigravity's command line program run as `agy acp`, a standard Agent Client Protocol server (JSON lines on standard input and output), as a session
//! of the person's own. It is a component since M28-P06g; the host plugs it in through the driver port (`lico-driver`) and the port of its own, `Surface`.
//!
//! Three parts: `map.rs` (what the program says becomes transcript lines, the rules of `lico_protocol/agy_mapping.py`), `conn.rs` (the order of the protocol, with no input or output
//! of its own) and this file (the process, its threads, and the call of the host with what the conversation decides). The program runs as the person, in the folder the host chose
//! (or in a scratch workspace), with a minimal environment: no token and no key of the host or of another provider reaches it, and nothing here reads what it keeps for its own sign-in.
//! A permission request is put to the host as an `Approval`; what the host answers goes back as the one-shot yes or no of that one request, never wider, and the program is never started
//! with the flag that skips its permissions.
//!
//! The component owns no session, account, registry, notice or tool. Whatever reaches them goes through `Surface`, which the host implements for one session: `begin` (what the start
//! needs), `attach` (the process is the session's), `note` (the words of the place for the first prompt), `apply` (what the conversation decided, applied in one call, in order, as the host
//! needs it under one lock) and `ended` (the process is gone).

mod conn;
mod map;
mod reads;

use serde_json::{json, Value};
use lico_os::Bare as _;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use conn::Conn;
use lico_driver::{Given, HandOver, InputImage, Link, Target};
use lico_procs::{Input, Output, Pipes};
use lico_text::lines::{self, Line};

pub use conn::Effect;
pub use map::{Approval, Opt, Rec};
pub use reads::only_reads;

/// What a test of the host needs: the mapping of a whole recorded stream (to hold it to the files the Python reference is held to) and a `Wire` with nothing behind it (to give `Surface::apply`
/// a batch of effects without a process); not part of the production build.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use super::*;
    pub use crate::map::{answer, map_stream, Answered, Mapped};

    /// A wire that no thread serves, and the places a test reads what the host did to it.
    pub struct Loose {
        pub wire: Wire,
        /// The lines the host put on the wire for the program.
        pub sent: Receiver<String>,
        /// The inputs taken and not yet answered.
        pub pending: Arc<AtomicUsize>,
        /// The approvals put to the person: the number and the request of the program it stands for.
        pub asked: Arc<Mutex<BTreeMap<i64, Value>>>,
    }

    pub fn loose(pending: usize) -> Loose {
        let (writer, sent) = mpsc::sync_channel(QUEUE);
        let pending = Arc::new(AtomicUsize::new(pending));
        let asked: Asked = Arc::new(Mutex::new(BTreeMap::new()));
        Loose { wire: Wire { writer, pending: pending.clone(), asked: asked.clone() }, sent, pending, asked }
    }
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

/// The longest line of the program that is held (a longer one is cut where it is a long string, and said in the transcript).
const MAX_LINE: usize = 256 * 1024;
/// What waits in line for the actor or the program. The inputs of a person and of other sessions stand in one line, each until the program can take it; what bounds it is the memory of this
/// computer and no wish to hold anybody back (the owner's words of 2026-12-27: fifteen messages of other sessions filled a line of sixteen, and the person could not write).
const QUEUE: usize = 1024;
/// The whole environment of the program: the directories it looks in for its own sign-in and settings are the person's own, and nothing else is passed.
const KEPT_ENV: [&str; 7] = ["PATH", "LANG", "HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"];
/// What is always put after the arguments the host was given: the mode of the program, and no telemetry. `--dangerously-skip-permissions` is never passed.
/// The most that is read of the program's words about the limits.
const USAGE_MOST: u64 = 256 * 1024;
const FIXED_ARGS: [&str; 2] = ["acp", "--disable-telemetry"];
/// The name of the one MCP server the host gives the program (M25-P40), and so the first part of the name the program shows the tool under: `mcp_<server>_<tool>` (measured with the real program, M25-P39).
pub const SERVER: &str = "lico";

/// What one start of the program needs from the host, asked once, before the process is made.
pub struct Begin {
    /// The folder the process runs in.
    pub workspace: PathBuf,
    /// The conversation to bring back, as the host kept it.
    pub stored: Option<String>,
    /// The home of the account the session is bound to: the program then runs in it, as the sign-in of that account does, and no place of the person's own (the `XDG_*` names) reaches it. None: the person's own places are passed.
    pub home: Option<PathBuf>,
    /// The address of a bus for a session that has a `home` (the host's door to the entries of the keyring its account may read). None: it is given none.
    pub bus: Option<String>,
    /// A private `gh` configuration folder for a session that has a `home` (given only when its account is allowed a `gh:*` entry of the keyring). None: it is given none.
    pub gh_config: Option<PathBuf>,
    /// An isolated per-session temporary directory: passed as `TMPDIR` on Unix and `TEMP`/`TMP`/`TMPDIR` on Windows. None: no temp directory variable is added.
    pub tmp_dir: Option<PathBuf>,
    /// The MCP servers the program is given when it opens the conversation (M25-P40): the stdio entries it starts itself. Empty for a session that is offered no tool.
    pub servers: Vec<Value>,
    /// The id of the session, as the host names it: the program is told it as `LICO_SESSION`, so that what it starts can name the session it runs in.
    pub session: String,
    /// The version of the program (`clientInfo.version` of `initialize`): the host's own, not the version of this component.
    pub client_version: &'static str,
}

/// What the host did with a batch of effects: whether the connection cannot go on, and the answers to give at once to requests of the program that the host decided without asking the person
/// (`true` allows that one request, `false` refuses it). The component gives them to the conversation and applies what comes of them, as the batch was applied.
#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub fatal: bool,
    pub answers: Vec<(Value, bool)>,
}

/// The places of the component that the host reaches while it applies the effects of a turn (it holds the lock of its session then, so the calls are short and take no other lock of the host).
pub struct Wire {
    writer: SyncSender<String>,
    pending: Arc<AtomicUsize>,
    asked: Asked,
}

impl Wire {
    /// A message for the program (one line); dropped when the queue to the writer is full or its end is gone.
    pub fn send(&self, message: &Value) {
        let _ = self.writer.try_send(message.to_string());
    }

    /// A turn ended, or the words of an input joined the one that runs: one input less is taken and not yet answered.
    pub fn turn_ended(&self) {
        let _ = self.pending.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
    }

    /// An approval was put to the person under `number` (the number the host lists it by): `Link::answer(number, ..)` answers the request of the program that it stands for, once.
    pub fn ask(&self, number: i64, request_id: Value) {
        self.asked.lock().unwrap().insert(number, request_id);
    }

    /// No approval put to the person is still open (the turn ended, or the program did).
    pub fn forget_asked(&self) {
        self.asked.lock().unwrap().clear();
    }
}

/// One session of the host as the component sees it. Implemented by the host; every method but `begin` and `note` is called with nothing locked by the component.
pub trait Surface: Send + Sync {
    /// What the start needs; an error is the start's error (`busy` for a session that was deleted, `unknown_account` for an account removed under the session, what the rule of the folder says).
    fn begin(&self) -> Result<Begin, &'static str>;
    /// The process `pid` was made: it is the session's now. False when the session was deleted while the process started; the component then ends the process and the start is `busy`.
    fn attach(&self, pid: u32) -> bool;
    /// The words that tell the program where it is, given with the first input of this start (M25-P39); none for a session that is told nothing.
    fn note(&self) -> Option<String>;
    /// Applies what the conversation decided, in order, to the session (in one call, so that the host holds one lock for the batch): `pid` is the process that decided it (a process that is no
    /// longer the session's changes nothing), `heard` is whether the program itself spoke.
    fn apply(&self, wire: &Wire, pid: u32, heard: bool, effects: Vec<Effect>) -> Applied;
    /// The process `pid` is gone (its output ended and it was reaped), after the last effects were applied.
    fn ended(&self, pid: u32);
    /// What the host itself keeps for the program and needs again when another build of it goes on with the program (M31-P12): given back as `host` of what `Agy::take_over` is given.
    fn said(&self) -> Value {
        Value::Null
    }
}

pub struct Agy {
    program: PathBuf,
    args: Vec<String>,
}

impl Agy {
    pub fn new(program: PathBuf, args: Vec<String>) -> Agy {
        Agy { program, args }
    }

    /// The program takes no model of the host's (the model is its own): a target is refused.
    pub fn accepts(&self, target: Option<&Target>) -> Result<(), &'static str> {
        match target {
            None => Ok(()),
            Some(_) => Err("option_unavailable"),
        }
    }

    /// The command of one session. `home` is the home of the account the session is bound to (`M25-P11`): the program then runs in it, as the sign-in of that account does, and no place of the
    /// person's own (the `XDG_*` names) reaches it, so that what it keeps under its home is the account's and nothing else is read. With no account the person's own places are passed as before.
    fn command(&self, workspace: &Path, home: Option<&Path>, tmp_dir: Option<&Path>, session: &str) -> Command {
        let mut command = self.program_in(workspace, home, tmp_dir, &FIXED_ARGS);
        command.env("LICO_SESSION", session);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        command
    }

    fn program_in(&self, folder: &Path, home: Option<&Path>, tmp_dir: Option<&Path>, words: &[&str]) -> Command {
        let mut command = Command::new(lico_os::resolve_program(&self.program));
        command.args(&self.args).args(words).current_dir(folder).env_bare();
        let passed: &[&str] = if home.is_some() { &["PATH", "LANG"] } else { &KEPT_ENV };
        for key in passed {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        if let Some(home) = home {
            command.env_home(home);
        }
        if let Some(tmp_dir) = tmp_dir {
            command.env("TMPDIR", tmp_dir);
            #[cfg(windows)]
            command.env("TEMP", tmp_dir).env("TMP", tmp_dir);
        }
        command
    }

    /// What is left of the person's limits, in the program's own words (`agy usage --json`, M31-P16). Measured with 1.6.4: it takes about four seconds, starts no conversation and spends no turn.
    /// None when it does not answer within `wait`, or with something that is no JSON.
    pub fn usage(&self, home: Option<&Path>, wait: Duration) -> Option<Value> {
        let mut command = self.program_in(&std::env::temp_dir(), home, None, &["usage", "--json"]);
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = lico_procs::spawn_provider_process(command).ok()?;
        let stdout = child.stdout.take()?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut said = Vec::new();
            let _ = std::io::Read::read_to_end(&mut std::io::Read::take(stdout, USAGE_MOST), &mut said);
            let _ = tx.send(said);
        });
        let said = rx.recv_timeout(wait).ok();
        unsafe { kill(-(child.id() as i32), 9) }; // its own group: nothing it started stays
        let _ = child.wait();
        serde_json::from_slice(&said?).ok()
    }

    /// Starts the program for one session and returns the handle the driver port gives to the host. The surface is held no longer than the start: it is dropped when the start is refused and
    /// when the process has ended and been reaped (the host puts what must end with the start in it).
    pub fn start(&self, surface: Arc<dyn Surface>) -> Result<Box<dyn Link>, &'static str> {
        let begin = surface.begin()?;
        let mut command = self.command(&begin.workspace, begin.home.as_deref(), begin.tmp_dir.as_deref(), &begin.session);
        if begin.home.is_some() {
            if let Some(bus) = begin.bus.as_ref() {
                command.env("DBUS_SESSION_BUS_ADDRESS", bus);
            }
            if let Some(gh_config) = begin.gh_config.as_ref() {
                command.env("GH_CONFIG_DIR", gh_config);
            }
        }
        let mut child = lico_procs::spawn_provider_process(command).map_err(|_| "busy")?;
        let pid = child.id();
        let stop = |child: &mut Child| {
            unsafe { kill(-(pid as i32), 9) };
            let _ = child.wait();
        };
        let (Some(stdout), Some(stdin)) = (child.stdout.take(), child.stdin.take()) else {
            stop(&mut child);
            return Err("busy");
        };
        if !surface.attach(pid) {
            stop(&mut child); // the session was purged while this process started: it is stopped, never attached
            return Err("busy");
        }
        let mut conn = Conn::new(begin.workspace.to_string_lossy().into_owned(), begin.stored, true); // a request is held for the person; the host decides who answers it (`apply`)
        conn.set_servers(begin.servers);
        conn.set_client_version(begin.client_version);
        let kept = Kept { conn, first_input: true, pending: 0, asked: BTreeMap::new() };
        Ok(serve(surface, pid, kept, lico_procs::pipes(stdin, stdout)))
    }

    /// The program `pid` that the build of the host before this one started goes on: `said` is what `Link::hand_over` gave there, and `surface` was made of `Surface::said`.
    pub fn take_over(&self, surface: Arc<dyn Surface>, pid: u32, said: &Value, input: File, output: File) -> Result<Box<dyn Link>, &'static str> {
        let kept = Kept::of(said).ok_or("session_disconnected")?;
        if !surface.attach(pid) {
            return Err("busy");
        }
        Ok(serve(surface, pid, kept, lico_procs::pipes(input, output)))
    }
}

/// What a conversation is between two messages: of a program that was just started, or of one that goes on.
struct Kept {
    conn: Conn,
    first_input: bool,
    pending: usize,
    asked: BTreeMap<i64, Value>,
}

impl Kept {
    fn of(said: &Value) -> Option<Kept> {
        Some(Kept {
            conn: Conn::of(&said["conn"])?,
            first_input: said["first_input"].as_bool()?,
            pending: said["pending"].as_u64()? as usize,
            asked: serde_json::from_value::<Vec<(i64, Value)>>(said["asked"].clone()).ok()?.into_iter().collect(),
        })
    }
}

/// The three threads of a program: one writes what it is given, one reads what it says, and the actor of the conversation decides what comes of it.
fn serve(surface: Arc<dyn Surface>, pid: u32, kept: Kept, (pipes, mut input, output): (Pipes, Input, Output)) -> Box<dyn Link> {
    let (tx, rx) = mpsc::sync_channel::<Msg>(QUEUE);
    let (writer, to_write) = mpsc::sync_channel::<String>(QUEUE);
    let alive = Arc::new(AtomicBool::new(true));
    let pending = Arc::new(AtomicUsize::new(kept.pending));
    let asked: Asked = Arc::new(Mutex::new(kept.asked));
    thread::spawn(move || {
        for line in to_write {
            if input.line(&line).is_err() {
                return;
            }
        }
    });
    let reader_tx = tx.clone();
    thread::spawn(move || {
        for line in lines::lines(output, MAX_LINE) {
            if reader_tx.send(Msg::Line(line)).is_err() {
                return;
            }
        }
        let _ = reader_tx.send(Msg::Closed);
    });
    let actor = Actor { surface, pid, wire: Wire { writer, pending: pending.clone(), asked: asked.clone() }, alive: alive.clone(), first_input: kept.first_input, conn: kept.conn };
    thread::spawn(move || actor.run(rx));
    Box::new(Handle { tx, alive, pending, asked, pipes })
}

enum Msg {
    Input { request_id: String, text: String, joins: bool, pictures: Vec<InputImage> },
    Answer { request_id: Value, allow: bool },
    Choose { token: String, what: String, value: String },
    Interrupt,
    Line(Line),
    Closed,
    Stop,
    /// All that was said and asked before it is dealt with: the conversation as words, and then this side of it rests (none: it is not open, and goes on here).
    HandOver(SyncSender<Option<Value>>),
}

/// The approvals of the session that were put to the person: the number the session lists, and the request of the program it stands for.
type Asked = Arc<Mutex<BTreeMap<i64, Value>>>;

struct Handle {
    tx: SyncSender<Msg>,
    alive: Arc<AtomicBool>,
    pending: Arc<AtomicUsize>,
    asked: Asked,
    pipes: Pipes,
}

/// Why a message could not be queued for the actor of the conversation: the queue is full (try again) or the actor is gone.
fn queue_error<T>(error: &mpsc::TrySendError<T>) -> &'static str {
    if matches!(error, mpsc::TrySendError::Full(_)) {
        "busy"
    } else {
        "session_disconnected"
    }
}

impl Handle {
    fn take(&mut self, request_id: &str, text: &str, joins: bool, pictures: Vec<InputImage>) -> Result<(), &'static str> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err("session_disconnected");
        }
        if self.pending.fetch_add(1, Ordering::SeqCst) >= QUEUE {
            self.pending.fetch_sub(1, Ordering::SeqCst);
            return Err("busy");
        }
        match self.tx.try_send(Msg::Input { request_id: request_id.to_string(), text: text.to_string(), joins, pictures }) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.pending.fetch_sub(1, Ordering::SeqCst);
                Err(queue_error(&error))
            }
        }
    }
}

impl Link for Handle {
    fn hand_over(&mut self) -> Option<HandOver> {
        let (tx, pipes) = (self.tx.clone(), self.pipes.clone());
        Some(Box::new(move |until| {
            let left = || until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            if !pipes.read_out(until) {
                return None;
            }
            let (reply, answer) = mpsc::sync_channel(1);
            tx.try_send(Msg::HandOver(reply)).ok()?;
            let said = answer.recv_timeout(left()).ok()??;
            pipes.written_out(until).then(|| Given { said, input: pipes.input, output: pipes.output })
        }))
    }

    fn send_input(&mut self, request_id: &str, text: &str) -> Result<(), &'static str> {
        self.take(request_id, text, false, Vec::new())
    }

    fn join_input(&mut self, request_id: &str, text: &str) -> Result<(), &'static str> {
        self.take(request_id, text, true, Vec::new())
    }

    fn takes_images(&self) -> bool {
        true
    }

    /// The words of the person with their pictures: into the turn that runs, as their words alone (M33-P19).
    fn send_input_with_images(&mut self, request_id: &str, text: &str, images: Vec<InputImage>) -> Result<(), &'static str> {
        self.take(request_id, text, true, images)
    }

    fn stop(&mut self) {
        let _ = self.tx.try_send(Msg::Stop); // the process is killed by the caller (`stop_process`); this only ends the thread that watches it
    }

    fn purge(&mut self) {} // the conversation is kept by the program itself, in its own place: nothing of it is the host's to remove

    fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn answer(&mut self, approval_id: i64, allow: bool) -> Result<(), &'static str> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err("session_disconnected");
        }
        let mut asked = self.asked.lock().unwrap();
        let request_id = asked.get(&approval_id).cloned().ok_or("unknown_approval")?;
        match self.tx.try_send(Msg::Answer { request_id, allow }) {
            Ok(()) => {
                asked.remove(&approval_id); // one approval, one answer
                Ok(())
            }
            Err(error) => Err(queue_error(&error)),
        }
    }

    fn interrupt(&mut self) -> Result<(), &'static str> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err("session_disconnected");
        }
        self.tx.try_send(Msg::Interrupt).map_err(|error| queue_error(&error))
    }

    fn choose(&mut self, token: &str, what: &str, value: &str) -> Result<(), &'static str> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err("session_disconnected");
        }
        match self.tx.try_send(Msg::Choose { token: token.to_string(), what: what.to_string(), value: value.to_string() }) {
            Ok(()) => Ok(()),
            Err(error) => Err(queue_error(&error)),
        }
    }
}

struct Actor {
    surface: Arc<dyn Surface>,
    pid: u32,
    wire: Wire,
    alive: Arc<AtomicBool>,
    /// Whether the person has not yet spoken to this start of the program: the note of the place is given with the first words.
    first_input: bool,
    conn: Conn,
}

impl Actor {
    /// Tells the conversation where the program is (M25-P39), as it is when the person first speaks to this start; what the note says is the host's (`Surface::note`).
    fn give_note(&mut self) {
        if std::mem::take(&mut self.first_input) {
            self.conn.set_note(self.surface.note());
        }
    }

    fn run(mut self, rx: Receiver<Msg>) {
        let effects = self.conn.start(Instant::now()); // (nothing for one that goes on)
        let mut fatal = self.apply(effects, false);
        while !fatal {
            let got = match self.conn.due() {
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let (effects, heard) = match got {
                Ok(Msg::Input { request_id, text, joins, pictures }) => {
                    self.give_note();
                    (if joins { self.conn.join(&request_id, &text, pictures) } else { self.conn.input(&request_id, &text) }, false)
                }
                Ok(Msg::Answer { request_id, allow }) => (self.conn.answer(&request_id, allow), false),
                Ok(Msg::Choose { token, what, value }) => (self.conn.choose(&token, &what, &value), false),
                Ok(Msg::Interrupt) => (self.conn.interrupt(), false),
                Ok(Msg::Line(Line::Text { text, bytes })) => match serde_json::from_str::<Value>(&text) {
                    Ok(message) => (self.conn.agent(Instant::now(), &message, lines::has_cut(&message)), true),
                    Err(_) if bytes > MAX_LINE => (self.conn.omitted(bytes), true), // too long to hold, and what was held is not a whole message
                    Err(_) => (Vec::new(), false),
                },
                Ok(Msg::Line(Line::Skipped { bytes })) => (self.conn.omitted(bytes), true),
                Ok(Msg::HandOver(reply)) => {
                    let said = self.said();
                    let over = said.is_some() && self.wire.writer.try_send(lico_procs::LAST.to_string()).is_ok();
                    let _ = reply.send(said.filter(|_| over));
                    if over {
                        lico_procs::rest() // the program is another build's now: nothing of it is let go of here
                    }
                    (Vec::new(), false)
                }
                Ok(Msg::Stop) | Ok(Msg::Closed) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => (self.conn.expired(Instant::now()), false),
            };
            fatal = self.apply(effects, heard);
        }
        self.alive.store(false, Ordering::SeqCst);
        self.wire.forget_asked(); // nobody is left to answer
        let tail = self.conn.closed(); // what was said and not yet ended as a line
        self.apply(tail, false);
        unsafe { kill(-(self.pid as i32), 9) }; // its output ended (or it is to end): nothing of it, helpers included, is kept alive
        lico_procs::reap(self.pid);
        self.surface.ended(self.pid);
    }

    fn said(&self) -> Option<Value> {
        Some(json!({
            "conn": self.conn.said()?, "host": self.surface.said(), "first_input": self.first_input, "pending": self.wire.pending.load(Ordering::SeqCst),
            "asked": self.wire.asked.lock().unwrap().iter().collect::<Vec<_>>(),
        }))
    }

    /// Gives what the conversation decided to the host, in order, and says whether the connection cannot go on; the answers the host decided at once go back to the conversation and what
    /// comes of them is applied the same way.
    fn apply(&mut self, effects: Vec<Effect>, heard: bool) -> bool {
        let done = self.surface.apply(&self.wire, self.pid, heard, effects);
        let mut fatal = done.fatal;
        for (request_id, allow) in done.answers {
            let effects = self.conn.answer(&request_id, allow);
            fatal |= self.apply(effects, false);
        }
        fatal
    }
}

#[cfg(test)]
mod tests;

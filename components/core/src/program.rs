//! The port of the two programs a provider session runs (`claude`, `codex`; M28-P07a): what the host asks of the program of a session without naming which one it is. The port is
//! owned here and implemented by the two adapters, which register themselves at the start of the host (`lib.rs`: `register_programs`); the host's own modules (`core`, `session`,
//! `calls`, `folders`, `admin`, ...) reach a program only through `of_kind` and `of_link`, never by the name of an adapter. The shared state of the host is handed over as an
//! `Opaque` (as the driver port does) so that this module names the session and nothing above it.

use crate::session::{InputState, Session};
use lico_driver::Opaque;
use lico_procs::{Input, Output, Pipes, LAST};
use serde_json::Value;
use std::sync::mpsc::{Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Instant;

/// A picture that is ready to send: its kind (`image/png`, `image/jpeg`, `image/webp` or `image/gif`), its size on disk and its base64 text.
pub struct Picture {
    pub mime: &'static str,
    pub size: u64,
    pub base64: String,
}

pub type Reply = Result<(), &'static str>;

/// What the host asks of the program of a session. The first four are the program's own words to a running session, the last four are its beginning and its return.
pub trait Program: Send + Sync {
    /// `claude` or `codex`: the value of `Session::provider`.
    fn kind(&self) -> &'static str;
    /// A line of the host's own in the record of the session (`[account changed]`, `[session closed]`, ...).
    fn note(&self, s: &mut Session, line: &str);
    /// One host input; `picture` only for a program that takes one (the host asks `takes_picture` first).
    fn send_input(&self, s: &mut Session, request_id: &str, text: &str, pictures: Vec<Picture>) -> Reply;
    /// The answer of the person to an approval of the program.
    fn answer(&self, s: &mut Session, number: i64, allow: bool) -> Reply;
    /// A switch of the model or the effort of a running session (the token is the id of the request). A program that cannot says `session_disconnected`, as before.
    fn control(&self, _s: &mut Session, _token: &str, _what: &str, _value: &str) -> Reply {
        Err("session_disconnected")
    }
    /// The person's words were sent while a turn runs, and the program hears them only between two steps of its work: a step that takes long is to go on in the background now, so that it hears
    /// them at once (M31-P07u). Nothing is ended. A program that takes words into its turn by itself does nothing.
    fn make_way(&self, _s: &mut Session) {}
    /// The turn that runs now is to end (M31-P07r). The session, its conversation, its background tasks and the inputs that wait for the program stay. The turn is over when the program says so.
    fn interrupt(&self, _s: &mut Session) -> Reply {
        Err("option_unavailable")
    }
    /// The conversation is emptied in the program that runs (M33-P24), by a program whose background work is told by the host: the opening goes with the next message. `then` is called at that moment, before
    /// anything of the new conversation is recorded. The receiver hears how it ended; one that hears nothing more has lost the program.
    fn begin_anew(&self, _s: &mut Session, _then: Then) -> Result<Receiver<Emptied>, &'static str> {
        Err("option_unavailable")
    }
    /// Whether an Exit and Continue of the session stays in the program that runs (M36-P02): it can empty its conversation, and it holds something that a new process would lose: a turn, work in the
    /// background, or something the host cannot see.
    fn stays(&self, _s: &Session) -> bool {
        false
    }
    /// The conversation is emptied in the program that runs, at once, also when a turn runs, and `opening` stands in the new one without a turn. `cuts`: the turn that runs is work of the person that is to go
    /// on. The moment the program says that it is empty, or that it does not empty it, `hooks::emptied` is called, however late; the receiver hears of it too. One that hears nothing more has lost the program.
    fn empties(&self, _s: &mut Session, _opening: &str, _cuts: bool) -> Result<Receiver<Emptied>, &'static str> {
        Err("option_unavailable")
    }
    /// Something the conversation is to know, with no turn for it: behind what the program has in its own line.
    fn adds(&self, _s: &mut Session, _text: &str) {}
    /// The inputs that the program has in its own line and has not begun, by their request ids.
    fn has(&self, _s: &Session) -> Vec<String> {
        Vec::new()
    }
    /// The goal of the conversation before this one is set in the one that runs, as it was: at work or standing still (M33-P40). A program without goals has none to take.
    fn carry_goal(&self, _s: &mut Session, _goal: &lico_offered::Goal) {}
    /// A new process for a session, resuming `resume` when it is given.
    fn start(&self, shared: &Opaque, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Reply;
    /// A disconnected session brought back as the same conversation (`[provider reconnected]`).
    fn resume(&self, shared: &Opaque, session: &Arc<Mutex<Session>>) -> Reply;
    /// A disconnected session started again after a setting changed, with no note of a reconnection.
    fn restart_after_change(&self, shared: &Opaque, session: &Arc<Mutex<Session>>) -> Reply;
    /// The host is about to become another build of itself (M31-P12; the gate of the pipes is shut): what the next build needs to go on with the program of the session as it runs, and its two
    /// pipes. The session is not locked by the caller and has no link afterwards. None: it cannot be done by then, and the program is ended and brought back as before.
    fn hand_over(&self, _session: &Arc<Mutex<Session>>, _until: Instant) -> Option<lico_driver::Given> {
        None
    }
    /// The other side of it: the program `pid`, which the build before started, is the session's again.
    fn take_over(&self, _shared: &Opaque, _session: &Arc<Mutex<Session>>, _pid: u32, _given: &Value, _input: std::fs::File, _output: std::fs::File) -> Reply {
        Err("session_disconnected")
    }
}

/// What the host does the moment a conversation is empty.
pub type Then = Box<dyn FnOnce(&mut Session) + Send>;

/// How the emptying of a conversation ended (`Program::empties`, `Program::begin_anew`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emptied {
    Yes,
    No,
}

/// What the turn that ran before a conversation was emptied had been given, and what the new conversation does not know of (M36-P02).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Given {
    /// A turn was ended for it by the host.
    pub ended: bool,
    /// The inputs it took after the emptying was asked for: the request ids and the texts.
    pub inputs: Vec<(String, String)>,
    /// The background tasks that ended in it or began it, one line each.
    pub ends: Vec<String>,
    /// The program began it by itself and did not say for what: a monitor, a timer.
    pub unknown: bool,
}

/// A line for a program, and the input it carries, which is `submitted` once the line is written.
pub type Out = (String, Option<String>);

/// The body of the thread that writes to a program: it ends when the program takes no more, and rests at `LAST`.
pub fn write_out(session: Arc<Mutex<Session>>, lines: Receiver<Out>, mut input: Input) {
    for (line, request_id) in lines {
        if input.line(&line).is_err() {
            return;
        }
        if let Some(id) = request_id {
            session.lock().unwrap().advance_input(&id, InputState::Submitted);
        }
    }
}

/// The steps of `hand_over` for a program with one thread at each pipe. `link` takes the link out of the session: its two pipes, the way to its writer, and what is to be said of it (none: it
/// is not one that can go over). All that the program had said is in the session by then, and all that it was given is written when this returns.
pub fn hand_over_link(session: &Arc<Mutex<Session>>, until: Instant, pipes: fn(&Session) -> Option<Pipes>, link: fn(&mut Session) -> Option<(SyncSender<Out>, Value)>) -> Option<lico_driver::Given> {
    let pipes = pipes(&session.lock().unwrap())?;
    if !pipes.read_out(until) {
        return None;
    }
    let (tx, said) = link(&mut session.lock().unwrap())?;
    tx.try_send((LAST.to_string(), None)).ok()?;
    pipes.written_out(until).then(|| lico_driver::Given { said, input: pipes.input, output: pipes.output })
}

/// The two pipes a build was left, for the threads that serve them.
pub fn taken_pipes(input: std::fs::File, output: std::fs::File) -> (Pipes, Input, Output) {
    lico_procs::pipes(input, output)
}

fn registry() -> &'static RwLock<Vec<Arc<dyn Program>>> {
    static REGISTRY: OnceLock<RwLock<Vec<Arc<dyn Program>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(initial()))
}

/// The registry at the start: empty, because the executable fills it (`register_programs`); the host's tests fill it once through `seed_for_tests`.
fn initial() -> Vec<Arc<dyn Program>> {
    Vec::new()
}

/// `program` in the list, in place of one of the same kind.
fn put(all: &mut Vec<Arc<dyn Program>>, program: Arc<dyn Program>) {
    all.retain(|p| p.kind() != program.kind());
    all.push(program);
}

/// The program of the kind `claude` or `codex` in the list.
fn pick(all: &[Arc<dyn Program>], kind: &str) -> Option<Arc<dyn Program>> {
    let want = if kind == "claude" { "claude" } else { "codex" };
    all.iter().find(|p| p.kind() == want).cloned()
}

/// Registers a program; one of the same kind is replaced.
pub fn register(program: Arc<dyn Program>) {
    put(&mut registry().write().unwrap(), program);
}

/// The program of a provider kind: `claude` is the Claude program and any other kind is Codex, as the host always took it. Panics when the host did not register the two at its
/// start (`register_programs`): that is a fault of the start-up and says so.
pub fn of_kind(kind: &str) -> Arc<dyn Program> {
    overridden(kind).or_else(|| pick(&registry().read().unwrap(), kind)).expect("the programs are registered at the start of the host (register_programs)")
}

/// The programs a test gave to this thread (`with_programs`), none in the executable.
#[cfg(not(any(test, feature = "testing")))]
fn overridden(_: &str) -> Option<Arc<dyn Program>> {
    None
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    static OVERRIDE: std::cell::RefCell<Option<Vec<Arc<dyn Program>>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(any(test, feature = "testing"))]
fn overridden(kind: &str) -> Option<Arc<dyn Program>> {
    OVERRIDE.with(|o| o.borrow().as_ref().and_then(|list| pick(list, kind)))
}

/// `body` with `programs` in the place of the registered ones, for the calling thread alone (the tests run in parallel); what is given back is the answer of `body`.
#[cfg(any(test, feature = "testing"))]
pub fn with_programs<R>(programs: Vec<Arc<dyn Program>>, body: impl FnOnce() -> R) -> R {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            OVERRIDE.with(|o| *o.borrow_mut() = None);
        }
    }
    OVERRIDE.with(|o| *o.borrow_mut() = Some(programs));
    let _reset = Reset;
    body()
}

/// The program that holds the link of the session, Codex looked at first as the host always did; `None` for a session with no program link (a driver kind, a plain process).
pub fn of_link(s: &Session) -> Option<Arc<dyn Program>> {
    if s.codex.is_some() {
        Some(of_kind("codex"))
    } else if s.claude.is_some() {
        Some(of_kind("claude"))
    } else {
        None
    }
}

/// A line of the host in the record of a session of a provider kind; a session of a driver kind (`agy`, `local`) or of no program gets none.
pub fn note_provider(s: &mut Session, line: &str) {
    if matches!(s.provider, "claude" | "codex") {
        of_kind(s.provider).note(s, line);
    }
}

/// True when the program of the session takes a picture with an input: Claude and Codex do (a session of a driver kind says it for itself, `Link::takes_images`).
pub fn takes_picture(s: &Session) -> bool {
    s.claude.is_some() || s.codex.is_some()
}

/// The shared state of the host as the opaque handle the port takes (the handle is the same `Arc`, cloned).
pub fn handle<T: std::any::Any + Send + Sync>(shared: &Arc<T>) -> Opaque {
    shared.clone()
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/program_tests.rs"]
mod tests;

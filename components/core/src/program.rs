//! The port of the two programs a provider session runs (`claude`, `codex`; M28-P07a): what the host asks of the program of a session without naming which one it is. The port is
//! owned here and implemented by the two adapters, which register themselves at the start of the host (`lib.rs`: `register_programs`); the host's own modules (`core`, `session`,
//! `calls`, `folders`, `admin`, ...) reach a program only through `of_kind` and `of_link`, never by the name of an adapter. The shared state of the host is handed over as an
//! `Opaque` (as the driver port does) so that this module names the session and nothing above it.

use crate::session::Session;
use lico_driver::Opaque;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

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
    /// A new process for a session, resuming `resume` when it is given.
    fn start(&self, shared: &Opaque, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Reply;
    /// A disconnected session brought back as the same conversation (`[provider reconnected]`).
    fn resume(&self, shared: &Opaque, session: &Arc<Mutex<Session>>) -> Reply;
    /// A disconnected session started again after a setting changed, with no note of a reconnection.
    fn restart_after_change(&self, shared: &Opaque, session: &Arc<Mutex<Session>>) -> Reply;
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

/// True when the program of the session takes a picture with an input: only Claude does.
pub fn takes_picture(s: &Session) -> bool {
    s.claude.is_some()
}

/// The shared state of the host as the opaque handle the port takes (the handle is the same `Arc`, cloned).
pub fn handle<T: std::any::Any + Send + Sync>(shared: &Arc<T>) -> Opaque {
    shared.clone()
}

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;

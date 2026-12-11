//! The parts of the host that take a share in the life of a session without the kernel (`core`, `lifecycle`) naming them (M28-P07b): what a line of the status says beyond
//! the session's own fields, what a line of the account list says, what is asked before a session is closed or deleted and what is done after, what is said when a program
//! ends and when the host stops, and who may refuse an input. The trait is owned here and implemented in `parts.rs`; the executable registers the parts at the start
//! (`lib.rs`: `register_parts`), in the order in which they were called before, so that nothing the kernel says changes. A part does nothing by default.

use crate::core::Shared;
use crate::session::{Origin, Session};
use serde_json::{Map, Value};
use std::sync::{Arc, OnceLock, RwLock};

/// What a part may say or do in the life of a session. Every method is empty by default: a part gives the ones it takes a share in.
pub trait Part: Send + Sync {
    /// Keys of a status line of a session of a provider kind, said while the line is built (`status`).
    fn entry(&self, _shared: &Shared, _entry: &mut Value, _s: &Session) {}
    /// Keys of a status line, said last (the line has its own keys by then).
    fn entry_late(&self, _shared: &Shared, _entry: &mut Value, _s: &Session) {}
    /// Keys of one line of the account list (`account.list`).
    fn account_entry(&self, _shared: &Arc<Shared>, _account: &str, _entry: &mut Value) {}
    /// Keys beside `accounts` in the answer of `account.list`.
    fn account_reply(&self, _shared: &Shared, _reply: &mut Map<String, Value>) {}
    /// Asked before a session is closed or deleted: `Err` refuses; `Ok(true)` says this part removes something once the program has stopped (`remove_checked`).
    fn check_removal(&self, _shared: &Shared, _s: &Session, _policy: Option<&str>, _force_dirty: bool) -> Result<bool, &'static str> {
        Ok(false)
    }
    /// The thing `check_removal` approved is removed (the session's own `repo` and `id`).
    fn remove_checked(&self, _shared: &Shared, _repo: Option<&str>, _id: &str) {}
    /// The program of a session ended (closed, deleted, a switch of mode): whatever it held ends now.
    fn program_ended(&self, _session: &str) {}
    /// A session was deleted: what it owned on disk goes (`scratch` is true when its folder was the host's own).
    fn removed(&self, _shared: &Shared, _session: &str, _scratch: bool) {}
    /// The host stops: nothing it handed out stays.
    fn stopping(&self) {}
    /// Asked before an input or an answer reaches the program of a session: `Err` refuses it.
    fn refuse_input(&self, _s: &Session) -> Result<(), &'static str> {
        Ok(())
    }
    /// The words an input is sent as: `llm` is what the parts before this one (or the route of a mention) made of `text`, none when it goes as typed; a part that adds to it gives the new words.
    fn input_text(&self, _shared: &Shared, _session: &str, _origin: Origin, _text: &str, llm: Option<String>) -> Option<String> {
        llm
    }
    /// A person's text was sent to a session (no lock is held): whoever listens for it hears it and changes nothing of it.
    fn input_sent(&self, _shared: &Shared, _session: &str, _text: &str) {}
    /// A tool of the host that this part serves (`None`: not this part's tool).
    fn tool(&self, _shared: &Arc<Shared>, _caller: &str, _name: &str, _arguments: &Map<String, Value>) -> Option<Result<String, String>> {
        None
    }
    /// Whether the tool `name` is offered to `session` (`None`: not this part's tool).
    fn offers_tool(&self, _shared: &Shared, _session: &str, _name: &str) -> Option<bool> {
        None
    }
    /// Asked before the status is built: whatever has run out of time ends now.
    fn status_prepare(&self, _shared: &Shared) {}
    /// Keys of the status beside `sessions`, for the host as a whole.
    fn status_host(&self, _shared: &Shared, _reply: &mut Map<String, Value>) {}
    /// True when the session's agent waits for the person (a turn that waits for an answer is not a hang).
    fn waits(&self, _s: &Session) -> bool {
        false
    }
    /// How many sign-ins are running (the host does not stop under them unless forced).
    fn running_logins(&self, _shared: &Shared) -> usize {
        0
    }
    /// The registry of sessions is written (the host stops; a session is deleted).
    fn save_registry(&self, _shared: &Shared) {}
}

fn registry() -> &'static RwLock<Vec<Arc<dyn Part>>> {
    static REGISTRY: OnceLock<RwLock<Vec<Arc<dyn Part>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(initial()))
}

/// The registry at the start: empty, because the executable fills it (`register_parts`); the host's own tests start with the parts, since a test builds no executable.
#[cfg(not(test))]
fn initial() -> Vec<Arc<dyn Part>> {
    Vec::new()
}

#[cfg(test)]
fn initial() -> Vec<Arc<dyn Part>> {
    crate::parts::all()
}

/// Adds a part after the ones registered before it.
pub fn register(part: Arc<dyn Part>) {
    registry().write().unwrap().push(part);
}

/// The parts, in the order of their registration, cloned so that no lock is held while a part works (a part may take session locks). A test may give its thread other parts
/// (`with_parts`).
fn parts() -> Vec<Arc<dyn Part>> {
    overridden().unwrap_or_else(|| registry().read().unwrap().clone())
}

#[cfg(not(test))]
fn overridden() -> Option<Vec<Arc<dyn Part>>> {
    None
}

#[cfg(test)]
thread_local! {
    static OVERRIDE: std::cell::RefCell<Option<Vec<Arc<dyn Part>>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn overridden() -> Option<Vec<Arc<dyn Part>>> {
    OVERRIDE.with(|o| o.borrow().clone())
}

/// `body` with `given` in the place of the registered parts, for the calling thread alone (the tests run in parallel).
#[cfg(test)]
pub(crate) fn with_parts<R>(given: Vec<Arc<dyn Part>>, body: impl FnOnce() -> R) -> R {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            OVERRIDE.with(|o| *o.borrow_mut() = None);
        }
    }
    OVERRIDE.with(|o| *o.borrow_mut() = Some(given));
    let _reset = Reset;
    body()
}

/// The keys of the parts for a status line of a session of a provider kind.
pub fn entry(shared: &Shared, entry: &mut Value, s: &Session) {
    parts().iter().for_each(|p| p.entry(shared, entry, s));
}

/// The keys of the parts for a status line, last.
pub fn entry_late(shared: &Shared, entry: &mut Value, s: &Session) {
    parts().iter().for_each(|p| p.entry_late(shared, entry, s));
}

/// The keys of the parts for one line of the account list.
pub fn account_entry(shared: &Arc<Shared>, account: &str, entry: &mut Value) {
    parts().iter().for_each(|p| p.account_entry(shared, account, entry));
}

/// The keys of the parts beside `accounts` in the answer of `account.list`.
pub fn account_reply(shared: &Shared, reply: &mut Map<String, Value>) {
    parts().iter().for_each(|p| p.account_reply(shared, reply));
}

/// True when any part removes something after the program has stopped; the first refusal ends the question.
pub fn check_removal(shared: &Shared, s: &Session, policy: Option<&str>, force_dirty: bool) -> Result<bool, &'static str> {
    let mut any = false;
    for p in parts() {
        any |= p.check_removal(shared, s, policy, force_dirty)?;
    }
    Ok(any)
}

/// What the parts approved is removed.
pub fn remove_checked(shared: &Shared, repo: Option<&str>, id: &str) {
    parts().iter().for_each(|p| p.remove_checked(shared, repo, id));
}

/// The program of a session ended.
pub fn program_ended(session: &str) {
    parts().iter().for_each(|p| p.program_ended(session));
}

/// A session was deleted.
pub fn removed(shared: &Shared, session: &str, scratch: bool) {
    parts().iter().for_each(|p| p.removed(shared, session, scratch));
}

/// The host stops.
pub fn stopping() {
    parts().iter().for_each(|p| p.stopping());
}

/// The first refusal of an input or an answer.
pub fn refuse_input(s: &Session) -> Result<(), &'static str> {
    parts().iter().try_for_each(|p| p.refuse_input(s))
}

/// What the parts made of the words of an input, in order, each from what the one before gave.
pub fn input_text(shared: &Shared, session: &str, origin: Origin, text: &str, llm: Option<String>) -> Option<String> {
    parts().iter().fold(llm, |llm, p| p.input_text(shared, session, origin, text, llm))
}

/// A person's text was sent: every part hears it.
pub fn input_sent(shared: &Shared, session: &str, text: &str) {
    parts().iter().for_each(|p| p.input_sent(shared, session, text));
}

/// The answer of the first part that serves the tool `name`, none when no part does.
pub fn tool(shared: &Arc<Shared>, caller: &str, name: &str, arguments: &Map<String, Value>) -> Option<Result<String, String>> {
    parts().iter().find_map(|p| p.tool(shared, caller, name, arguments))
}

/// Whether the first part that serves the tool `name` offers it to `session`; false when no part serves it.
pub fn offers_tool(shared: &Shared, session: &str, name: &str) -> bool {
    parts().iter().find_map(|p| p.offers_tool(shared, session, name)).unwrap_or(false)
}

/// Whatever has run out of time ends before the status is built.
pub fn status_prepare(shared: &Shared) {
    parts().iter().for_each(|p| p.status_prepare(shared));
}

/// The keys of the parts beside `sessions` in the status.
pub fn status_host(shared: &Shared, reply: &mut Map<String, Value>) {
    parts().iter().for_each(|p| p.status_host(shared, reply));
}

/// True when any part says the session's agent waits for the person.
pub fn waits(s: &Session) -> bool {
    parts().iter().any(|p| p.waits(s))
}

/// The sign-ins running, over all parts.
pub fn running_logins(shared: &Shared) -> usize {
    parts().iter().map(|p| p.running_logins(shared)).sum()
}

/// The registry of sessions is written by the parts that keep it.
pub fn save_registry(shared: &Shared) {
    parts().iter().for_each(|p| p.save_registry(shared));
}

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod tests;

//! The parts of the host that take a share in the life of a session without the kernel (`core`, `lifecycle`) naming them (M28-P07b): what a line of the status says beyond
//! the session's own fields, what a line of the account list says, what is asked before a session is closed or deleted and what is done after, what is said when a program
//! ends and when the host stops, and who may refuse an input. The trait is owned here and implemented in `parts.rs`; the executable registers the parts at the start
//! (`lib.rs`: `register_parts`), in the order in which they were called before, so that nothing the kernel says changes. A part does nothing by default.
//!
//! An adapter that only the executable names (`local`) gives a part of its own when it is registered, after these (M30-P08): what is done when a session is found again
//! after a restart, when its tab is looked at, and what a request to make a session is completed with. So no module of the host names an adapter for them.

use crate::core::{Reply, Shared};
use crate::program::Given;
use crate::session::{Origin, Session};
use serde_json::{Map, Value};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// What an approved pending request asks to perform.
pub struct PerformRequest<'a> {
    pub caller: &'a str,
    pub id: i64,
    pub tool: &'a str,
    pub target: &'a str,
    pub who: &'a str,
    pub text: &'a str,
}

/// Input from a person before it reaches the session's program.
pub struct PersonInput<'a> {
    pub session: &'a str,
    pub generation: Option<i64>,
    pub request_id: &'a str,
    pub text: &'a str,
}

/// How a part routed a person's input before it reached the session's program.
#[derive(Debug)]
pub enum PersonRoute {
    Handled(Reply),
    Augmented(String),
    Plain,
}

/// Inputs to `before_peer_deliver`.
pub struct PeerDeliver<'a> {
    pub from: Option<&'a str>,
    pub to: &'a str,
    pub by_session: bool,
}

/// Inputs to `format_explicit_peer_reply`.
pub struct ExplicitPeerReply<'a> {
    pub sender_id: &'a str,
    pub sender_label: &'a str,
    pub to: &'a str,
    pub call_id: Option<&'a str>,
    pub call_round: u32,
    pub hhmm: &'a str,
    pub text: &'a str,
}

/// Outcome passed to `after_peer_deliver`.
pub struct AfterPeerDeliver<'a> {
    pub from: Option<&'a str>,
    pub to: &'a str,
    pub text: &'a str,
    pub by_session: bool,
    pub ok: bool,
    pub explicit_recorded: bool,
    pub input_ok: bool,
}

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
    /// Asked before a session is deleted, after `check_removal` agreed and with no lock held (a part may ask another computer, within a few seconds): `Err` refuses the
    /// deletion and the session stays as it was; `Ok(Some((key, value)))` is said in the answer of the deletion beside `session`.
    fn before_purge(&self, _shared: &Arc<Shared>, _session: &Arc<Mutex<Session>>) -> Result<Option<(&'static str, Value)>, &'static str> {
        Ok(None)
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
    /// An input is about to be given to the program of `s` (`s` is locked by the caller): the words that open a new conversation and stand before `text`.
    fn opening(&self, _shared: &Shared, _s: &Session, _text: &str) -> Option<String> {
        None
    }
    /// The program of `s` took the input that has these words (`taken`), or said later that it does not: then they are for the next one (`s` is locked by the caller).
    fn opening_went(&self, _shared: &Shared, _s: &mut Session, _taken: bool) {}
    /// What waited for the program of a session is about to be given to the one that was started (no lock is held).
    fn sends_again(&self, _shared: &Shared, _session: &str) {}
    /// A person's text was sent to a session (no lock is held): whoever listens for it hears it and changes nothing of it.
    fn input_sent(&self, _shared: &Shared, _session: &str, _text: &str) {}
    /// A program is started for `s`, which has none (`s` is locked by the caller): which conversation it opens is looked at after this (`Session::to_open`).
    fn starts_again(&self, _shared: &Shared, _s: &mut Session) {}
    /// The program of a session has begun a turn (no lock is held).
    fn turn_began(&self, _shared: &Shared, _session: &str) {}
    /// A turn of a session is over (no lock is held).
    fn turn_over(&self, _shared: &Shared, _session: &str) {}
    /// Asked between two steps of a turn, when `more` tokens came into the conversation since it was last counted (`s` is locked by the caller): whether the turn is to end here because the
    /// conversation is near its limit. `Some(false)`: there is room for one more step.
    fn ends_between_steps(&self, _shared: &Shared, _s: &Session, _more: u64) -> Option<bool> {
        None
    }
    /// The turn of a session was ended between two steps, as this part asked, and the session waits (`going_on`) to go on with its work (no lock is held).
    fn turn_cut(&self, _shared: &Shared, _session: &str) {}
    /// The program of `s` said that it has emptied its conversation, as it was asked (`Program::empties`), or, without `done`, that it does not (`s` is locked by the caller): what it was given goes on.
    fn emptied(&self, _shared: &Shared, _s: &mut Session, _given: Given, _done: bool) {}
    /// The conversation of `s` was to be made short in the program that runs (`lico_driver::Link::shorten`), which it was with `done`; a turn is `open` in it (`s` is locked by the caller). The words it goes
    /// on with before anything else, and their request id.
    fn shortened(&self, _shared: &Shared, _s: &mut Session, _done: bool, _open: bool) -> Option<(String, String)> {
        None
    }
    /// The turn of a session goes on and only waits for work of its own (no lock is held).
    fn turn_rests(&self, _shared: &Shared, _session: &str) {}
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
    /// A session's host-owned workspace or folder state is removed (on purge or failed creation).
    fn folder_removed(&self, _shared: &Shared, _session: &str) {}
    /// A session was renamed; listeners that keep session labels update them.
    fn session_renamed(&self, _shared: &Shared, _session: &str) {}
    /// A session was found again after a restart of the host, before anything is said in it (`clean`: nothing of its log on this computer was damaged or set aside).
    fn recovered(&self, _s: &mut Session, _clean: bool) {}
    /// The tab of a session is looked at (a window attached a view of it, or asked for its lines); `s` is `session`, locked by the caller.
    fn looked_at(&self, _shared: &Arc<Shared>, _session: &Arc<Mutex<Session>>, _s: &mut Session) {}
    /// A `session.create` that this part completes with what it knows of the conversation it names (`None`: not this part's request; `Err` answers the request).
    /// What it gives is trusted no more than a request: the caller checks it again.
    fn complete_create(&self, _shared: &Shared, _request: &Map<String, Value>) -> Option<Result<Map<String, Value>, &'static str>> {
        None
    }
    /// Dispatches an approved pending request (`calls::perform`); `None` when this part does not serve `req.tool`.
    fn perform(&self, _shared: &Arc<Shared>, _req: &PerformRequest<'_>) -> Option<Result<String, String>> {
        None
    }
    /// True when the session's program has joined the tool connection now (`tools::works`).
    fn tool_works(&self, _session: &str) -> bool {
        false
    }
    /// Sends the host's notice for a decided or expired pending request.
    fn pending_notice(&self, _shared: &Shared, _session: &str, _id: i64, _words: &str) {}
    /// Routes a person's input before it reaches the session's program (`Plain` when not handled here).
    fn route_person_input(&self, _shared: &Shared, _input: &PersonInput<'_>) -> PersonRoute {
        PersonRoute::Plain
    }
    /// Prepares peer-delivery metadata before a transfer sends to a session.
    fn before_peer_deliver(&self, _shared: &Shared, _deliver: &PeerDeliver<'_>) -> Option<(Option<String>, u32)> {
        None
    }
    /// Formats an explicit inline peer reply before transfer delivery (`None` when not served here).
    fn format_explicit_peer_reply(&self, _shared: &Shared, _reply: &ExplicitPeerReply<'_>) -> Option<String> {
        None
    }
    /// Records or rolls back peer-delivery state after transfer delivery completes.
    fn after_peer_deliver(&self, _shared: &Shared, _outcome: &AfterPeerDeliver<'_>) {}
}

fn registry() -> &'static RwLock<Vec<Arc<dyn Part>>> {
    static REGISTRY: OnceLock<RwLock<Vec<Arc<dyn Part>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(initial()))
}

/// The registry at the start: empty, because the executable fills it (`register_parts`); the host's tests fill it once through `seed_for_tests`.
fn initial() -> Vec<Arc<dyn Part>> {
    Vec::new()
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

#[cfg(not(any(test, feature = "testing")))]
fn overridden() -> Option<Vec<Arc<dyn Part>>> {
    None
}

#[cfg(any(test, feature = "testing"))]
thread_local! {
    static OVERRIDE: std::cell::RefCell<Option<Vec<Arc<dyn Part>>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(any(test, feature = "testing"))]
fn overridden() -> Option<Vec<Arc<dyn Part>>> {
    OVERRIDE.with(|o| o.borrow().clone())
}

/// `body` with `given` in the place of the registered parts, for the calling thread alone (the tests run in parallel).
#[cfg(any(test, feature = "testing"))]
pub fn with_parts<R>(given: Vec<Arc<dyn Part>>, body: impl FnOnce() -> R) -> R {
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

/// What the parts say before a session is deleted (no lock is held); the first refusal ends the question and the deletion.
pub fn before_purge(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> Result<Vec<(&'static str, Value)>, &'static str> {
    let mut said = Vec::new();
    for p in parts() {
        said.extend(p.before_purge(shared, session)?);
    }
    Ok(said)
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

/// The words that stand before the first input of a new conversation, when some wait for it: the first part that has them.
pub fn opening(shared: &Shared, s: &Session, text: &str) -> Option<String> {
    parts().iter().find_map(|p| p.opening(shared, s, text))
}

/// Whether the program took the input with those words: every part hears it.
pub fn opening_went(shared: &Shared, s: &mut Session, taken: bool) {
    parts().iter().for_each(|p| p.opening_went(shared, s, taken));
}

/// What waited is about to be sent: every part may put something before it.
pub fn sends_again(shared: &Shared, session: &str) {
    parts().iter().for_each(|p| p.sends_again(shared, session));
}

/// A person's text was sent: every part hears it.
pub fn input_sent(shared: &Shared, session: &str, text: &str) {
    parts().iter().for_each(|p| p.input_sent(shared, session, text));
}

/// A program is started for `s`: every part hears it before the conversation that it opens is given back, none for a new one.
pub fn to_open(shared: &Shared, s: &mut Session) -> Option<String> {
    parts().iter().for_each(|p| p.starts_again(shared, s));
    s.to_open()
}

/// A turn of a session has begun: every part hears it.
pub fn turn_began(shared: &Shared, session: &str) {
    parts().iter().for_each(|p| p.turn_began(shared, session));
}

/// A turn of a session is over: every part hears it.
pub fn turn_over(shared: &Shared, session: &str) {
    parts().iter().for_each(|p| p.turn_over(shared, session));
}

/// Whether the turn that runs is to end between two of its steps: the first part that says so.
pub fn ends_between_steps(shared: &Shared, s: &Session, more: u64) -> Option<bool> {
    parts().iter().find_map(|p| p.ends_between_steps(shared, s, more))
}

/// A turn was ended between two of its steps.
pub fn turn_cut(shared: &Shared, session: &str) {
    parts().iter().for_each(|p| p.turn_cut(shared, session));
}

/// A conversation was emptied in the program that runs, or its program refused to.
pub fn emptied(shared: &Shared, s: &mut Session, given: Given, done: bool) {
    parts().iter().for_each(|p| p.emptied(shared, s, given.clone(), done));
}

/// It is known whether a conversation was made short in the program that runs: the words of the first part that has some.
pub fn shortened(shared: &Shared, s: &mut Session, done: bool, open: bool) -> Option<(String, String)> {
    parts().iter().find_map(|p| p.shortened(shared, s, done, open))
}

/// The turn of a session only waits for work of its own.
pub fn turn_rests(shared: &Shared, session: &str) {
    parts().iter().for_each(|p| p.turn_rests(shared, session));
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

/// Host-owned session workspace state is removed (on purge or failed creation).
pub fn folder_removed(shared: &Shared, session: &str) {
    parts().iter().for_each(|p| p.folder_removed(shared, session));
}

/// A session was renamed; parts that cache session labels refresh them.
pub fn session_renamed(shared: &Shared, session: &str) {
    parts().iter().for_each(|p| p.session_renamed(shared, session));
}

/// A session was found again after a restart of the host.
pub fn recovered(s: &mut Session, clean: bool) {
    parts().iter().for_each(|p| p.recovered(s, clean));
}

/// The tab of a session is looked at.
pub fn looked_at(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, s: &mut Session) {
    parts().iter().for_each(|p| p.looked_at(shared, session, s));
}

/// What the first part that takes a `session.create` as its own completes it with.
pub fn complete_create(shared: &Shared, request: &Map<String, Value>) -> Option<Result<Map<String, Value>, &'static str>> {
    parts().iter().find_map(|p| p.complete_create(shared, request))
}

/// Dispatches an approved pending request to the first part that serves its tool.
pub fn perform(shared: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
    parts().iter().find_map(|p| p.perform(shared, req))
}

/// True when any part reports that `session`'s program has joined the tool connection.
pub fn tool_works(session: &str) -> bool {
    parts().iter().any(|p| p.tool_works(session))
}

/// Sends the host's notice for a decided or expired pending request.
pub fn pending_notice(shared: &Shared, session: &str, id: i64, words: &str) {
    parts().iter().for_each(|p| p.pending_notice(shared, session, id, words));
}

/// Routes a person's input through the parts before it reaches the session's program.
pub fn route_person_input(shared: &Shared, input: &PersonInput<'_>) -> PersonRoute {
    for p in parts() {
        match p.route_person_input(shared, input) {
            PersonRoute::Plain => {}
            other => return other,
        }
    }
    PersonRoute::Plain
}

/// Prepares peer-delivery metadata from the first part that handles it.
pub fn before_peer_deliver(shared: &Shared, deliver: &PeerDeliver<'_>) -> Option<(Option<String>, u32)> {
    parts().iter().find_map(|p| p.before_peer_deliver(shared, deliver))
}

/// Formats an explicit inline peer reply from the first part that handles it.
pub fn format_explicit_peer_reply(shared: &Shared, reply: &ExplicitPeerReply<'_>) -> Option<String> {
    parts().iter().find_map(|p| p.format_explicit_peer_reply(shared, reply))
}

/// Notifies parts of the outcome of a peer transfer delivery.
pub fn after_peer_deliver(shared: &Shared, outcome: &AfterPeerDeliver<'_>) {
    parts().iter().for_each(|p| p.after_peer_deliver(shared, outcome));
}


#[cfg(test)]
#[path = "../../../tests/components/core/unit/hooks_tests.rs"]
mod tests;

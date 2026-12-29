//! The Claude program as the host asks for it: each call of the port goes to the function of `claude.rs` that does it.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::{anew, answer, claude_mut, claude_ref, control, interrupt, make_way, note, restart_after_change, resume, send_input, served, start_with_resume};
use crate::core::Shared;
use crate::session::{Session, State};

/// The Claude program behind the port the host owns (`program`).
pub struct Claude;

impl crate::program::Program for Claude {
    fn kind(&self) -> &'static str {
        "claude"
    }
    fn note(&self, s: &mut Session, line: &str) {
        note(s, line);
    }
    fn send_input(&self, s: &mut Session, request_id: &str, text: &str, pictures: Vec<crate::program::Picture>) -> Result<(), &'static str> {
        send_input(s, request_id, text, pictures)
    }
    fn answer(&self, s: &mut Session, number: i64, allow: bool) -> Result<(), &'static str> {
        answer(s, number, allow)
    }
    fn control(&self, s: &mut Session, token: &str, what: &str, value: &str) -> Result<(), &'static str> {
        control(s, token, what, value)
    }
    fn interrupt(&self, s: &mut Session) -> Result<(), &'static str> {
        interrupt(s)
    }
    fn make_way(&self, s: &mut Session) {
        if let Some(link) = claude_mut(&mut s.claude) {
            link.words_wait = true;
            make_way(link);
        }
    }
    fn stays(&self, s: &Session) -> bool {
        let holds = |link: &super::Link| s.busy || s.background > 0 || link.held.may || link.held.given.ended && !link.held.given.ends.is_empty();
        let shows = || crate::vdisplay::info(&s.id).is_some(); // (a private display ends with the program that it was made for)
        s.state == State::Running && s.codex_thread.is_some() && s.emptying.is_none() && claude_ref(&s.claude).is_some_and(|link| holds(link) || shows())
    }
    fn empties(&self, s: &mut Session, opening: &str, cuts: bool) -> Result<mpsc::Receiver<crate::program::Emptied>, &'static str> {
        anew::begin(s, opening, cuts)
    }
    fn adds(&self, s: &mut Session, text: &str) {
        anew::adds(s, text);
    }
    fn has(&self, s: &Session) -> Vec<String> {
        claude_ref(&s.claude).map_or(Vec::new(), |link| link.pending_inputs.values().cloned().collect())
    }
    fn start(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Result<(), &'static str> {
        start_with_resume(&host(shared)?, session, resume)
    }
    fn resume(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
        resume(&host(shared)?, session)
    }
    fn restart_after_change(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
        restart_after_change(&host(shared)?, session)
    }
    fn hand_over(&self, session: &Arc<Mutex<Session>>, until: std::time::Instant) -> Option<lico_driver::Given> {
        served::hand_over(session, until)
    }
    fn take_over(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>, pid: u32, given: &Value, input: std::fs::File, output: std::fs::File) -> Result<(), &'static str> {
        served::take_over(&host(shared)?, session, pid, given, input, output)
    }
}

/// The host's shared state behind the opaque handle of the port; a handle that is not the host's is a fault of the caller.
fn host(shared: &lico_driver::Opaque) -> Result<Arc<Shared>, &'static str> {
    shared.clone().downcast::<Shared>().map_err(|_| "engine_failed")
}

/// Puts the Claude program in the registry of the port (`lib.rs`: `register_programs`).
pub fn register() {
    crate::program::register(Arc::new(Claude));
}

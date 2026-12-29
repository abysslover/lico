//! The Codex program as the host asks for it: each call of the port goes to the function of `codex.rs` that does it.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::Value;

use super::{anew, answer, goal, interrupt, note, resume, send_input, served, start_with_resume};
use crate::core::Shared;
use crate::session::{Session, State};

/// The Codex program behind the port the host owns (`program`).
pub struct Codex;

impl crate::program::Program for Codex {
    fn kind(&self) -> &'static str {
        "codex"
    }
    fn note(&self, s: &mut Session, line: &str) {
        note(s, line);
    }
    fn send_input(&self, s: &mut Session, request_id: &str, text: &str, pictures: Vec<crate::program::Picture>) -> Result<(), &'static str> {
        send_input(s, request_id, text, pictures.into_iter().map(|p| format!("data:{};base64,{}", p.mime, p.base64)).collect())
    }
    fn answer(&self, s: &mut Session, number: i64, allow: bool) -> Result<(), &'static str> {
        answer(s, number, allow)
    }
    fn interrupt(&self, s: &mut Session) -> Result<(), &'static str> {
        interrupt(s)
    }
    fn begin_anew(&self, s: &mut Session, then: crate::program::Then) -> Result<mpsc::Receiver<crate::program::Emptied>, &'static str> {
        anew::begin(s, then)
    }
    fn carry_goal(&self, s: &mut Session, goal: &lico_offered::Goal) {
        goal::carry(s, goal);
    }
    fn start(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Result<(), &'static str> {
        start_with_resume(&host(shared)?, session, resume)
    }
    fn resume(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
        resume(&host(shared)?, session)
    }
    /// Codex has no separate restart: a disconnected session starts again on its own thread, as `bots_ops` always did.
    fn restart_after_change(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
        let thread = {
            let mut s = session.lock().unwrap();
            if s.state != State::Disconnected {
                return Err("busy");
            }
            let shared = host(shared)?;
            crate::hooks::to_open(&shared, &mut s)
        };
        start_with_resume(&host(shared)?, session, thread)
    }
    fn hand_over(&self, session: &Arc<Mutex<Session>>, until: Instant) -> Option<lico_driver::Given> {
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

/// Puts the Codex program in the registry of the port (`lib.rs`: `register_programs`).
pub fn register() {
    crate::program::register(Arc::new(Codex));
}

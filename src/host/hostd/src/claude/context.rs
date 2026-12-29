//! Where Claude Code makes a conversation shorter by itself (M31-P07x): it is asked when the program starts, after the first turn, after a switch of the model or the effort, and when the settings
//! file of its home was written since; the question of the window and the word of the status line follow the answer. Asked no more often: the program counts the whole conversation for it.

use std::path::PathBuf;
use std::time::SystemTime;

use serde_json::{json, Value};

use super::{claude_mut, send, Link};
use crate::session::Session;

const ID: &str = "lico-context";
const SETTINGS: &str = "lico-settings";

pub(super) struct Context {
    due: bool,
    file: Option<PathBuf>, // none: the program runs on another computer
    written: Option<SystemTime>,
}

impl Context {
    pub(super) fn new(file: Option<PathBuf>) -> Context {
        let mut made = Context { due: true, file, written: None };
        made.written = made.stamp();
        made
    }
    /// Another model may hold another amount: asked again when the turn ends.
    pub(super) fn again(&mut self) {
        self.due = true;
    }
    fn stamp(&self) -> Option<SystemTime> {
        std::fs::metadata(self.file.as_deref()?).ok()?.modified().ok()
    }
}

/// The effort the program works with now, and whether its orchestration can be turned on (M31-P07y): its own word, also when nobody chose an effort.
pub(super) fn ask_settings(link: &mut Link) {
    let _ = send(link, json!({"type": "control_request", "request_id": SETTINGS, "request": {"subtype": "get_settings"}}), None);
}

fn ask(link: &mut Link) {
    ask_settings(link);
    let _ = send(link, json!({"type": "control_request", "request_id": ID, "request": {"subtype": "get_context_usage"}}), None);
}

/// The program was started: until it has answered the point is not known, and nobody is asked about the conversation. An answer without figures is asked for again after the first turn.
pub(super) fn started(session: &str, link: &mut Link) {
    crate::tokens::await_compacts_at(session);
    ask(link);
}

pub(super) fn turn_ended(s: &mut Session) {
    let Some(link) = claude_mut(&mut s.claude) else { return };
    let written = link.context.stamp();
    if std::mem::take(&mut link.context.due) || written != link.context.written {
        link.context.written = written;
        ask(link);
    }
}

pub(super) fn answered(s: &mut Session, response: &Value) {
    let session = &s.id.clone();
    if response["request_id"] == SETTINGS && response["subtype"] == "success" {
        (s.offered.effort, s.offered.said.ultracode) = lico_offered::settings_of_claude(&response["response"]);
    }
    if response["request_id"] == ID {
        let said = (response["subtype"] == "success").then(|| crate::tokens::claude_compacts_at(&response["response"])).flatten();
        crate::tokens::observe_compacts_at(session, said);
    }
}

/// The program took an input up: in a turn of its own, or in the one that runs. What waits behind it is in the program's own line, or here while its conversation is changed.
pub(super) fn taken(s: &mut Session, request_id: &str) {
    super::held::took(s, request_id);
    let waiting = claude_mut(&mut s.claude).map_or(0, |link| {
        let here = |id: &str| id != request_id && !link.pending_inputs.values().any(|with_it| with_it == id);
        link.pending_inputs.len() + s.waiting.iter().filter(|(id, _)| here(id)).count()
    });
    s.peer_turn.taken(waiting);
    s.advance_input(request_id, crate::session::InputState::Observed);
}

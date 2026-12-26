//! Where Claude Code makes a conversation shorter by itself (M31-P07x): it is asked when the program starts, after the first turn, after a switch of the model or the effort, and when the settings
//! file of its home was written since; the question of the window and the word of the status line follow the answer. Asked no more often: the program counts the whole conversation for it.

use std::path::PathBuf;
use std::time::SystemTime;

use serde_json::{json, Value};

use super::{claude_mut, send, Link};
use crate::session::Session;

const ID: &str = "lico-context";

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

fn ask(link: &mut Link) {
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

pub(super) fn answered(session: &str, response: &Value) {
    if response["request_id"] == ID {
        let said = (response["subtype"] == "success").then(|| crate::tokens::claude_compacts_at(&response["response"])).flatten();
        crate::tokens::observe_compacts_at(session, said);
    }
}

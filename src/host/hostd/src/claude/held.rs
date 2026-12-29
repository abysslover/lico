//! What a program of Claude holds that the host does not see, and what the turn that runs was given (M36-P02). A new process loses the one, an emptied conversation does not know the other.

use lico_text::{clip, sanitize};
use serde_json::{json, Value};

use super::{claude_mut, make_way};
use crate::program::Given;
use crate::session::Session;

/// How many ends of background tasks are told once more, and how long the line of one may be.
const ENDS: usize = 20;
const END_CHARS: usize = 400;

#[derive(Default)]
pub(super) struct Held {
    /// There may be a timer or a goal: the program says of neither whether it is there. True from the first sign on, as long as the process lives.
    pub(super) may: bool,
    /// The turn that runs took an input up.
    pub(super) took: bool,
    /// The person asked for the end of the turn that runs.
    pub(super) stops: bool,
    pub(super) given: Given,
}

impl Held {
    /// The turn was ended by the host.
    pub(super) fn cut(&mut self) {
        self.given.unknown = !self.took && self.given.ends.is_empty();
        self.given.ended = true;
        (self.took, self.stops) = (false, false);
    }

    /// The turn is over: what it was given was answered.
    pub(super) fn answered(&mut self) {
        (self.took, self.stops, self.given) = (false, false, Given::default());
    }

    pub(super) fn lets_go(&mut self) -> Given {
        std::mem::take(&mut self.given)
    }

    /// As words for the next build of the host.
    pub(super) fn said(&self) -> Value {
        let Given { ended, inputs, ends, unknown } = &self.given;
        json!({"may": self.may, "took": self.took, "stops": self.stops, "given": [ended, inputs, ends, unknown]})
    }

    /// A build that did not say leaves it open: then something may be held, and nothing is told of a turn it does not know.
    pub(super) fn of(said: &Value) -> Held {
        let given: Option<(bool, Vec<(String, String)>, Vec<String>, bool)> = serde_json::from_value(said["given"].clone()).ok();
        let given = given.map(|(ended, inputs, ends, unknown)| Given { ended, inputs, ends, unknown }).unwrap_or_default();
        Held { may: said["may"] != false, took: said["took"] != false, stops: said["stops"] == true, given }
    }
}

/// The program called a tool that leaves a timer behind.
pub(super) fn called(s: &mut Session, tool: &str) {
    if matches!(tool, "CronCreate" | "ScheduleWakeup") { may(s); }
}

pub(super) fn may(s: &mut Session) {
    if let Some(link) = claude_mut(&mut s.claude) { link.held.may = true; }
}

/// A command, a sub-agent or something else began. What a sub-agent or a workflow calls is not always shown to the host.
pub(super) fn began(s: &mut Session, message: &Value) {
    if let (Some(call), Some(task)) = (message["tool_use_id"].as_str(), message["task_id"].as_str()) { s.tasks.call_became(call, task); }
    if message["task_type"].as_str().is_some_and(|kind| kind != "local_bash") { may(s); }
    let waits = |link: &super::Link| link.words_wait || link.anew.as_ref().is_some_and(super::anew::Anew::asked);
    if let Some(link) = claude_mut(&mut s.claude).filter(|link| waits(link) && message["is_backgrounded"] == false) { make_way(link); } // it began after the words were sent
}

/// The end of a background task goes to the turn that runs, or begins one. The commands of a turn itself and those of a sub-agent have no file for their output.
pub(super) fn ended(s: &mut Session, message: &Value) {
    let text = |key: &str| message[key].as_str().unwrap_or("");
    let output = text("output_file");
    if output.is_empty() || text("status") == "stopped" { return; }
    let Some(link) = claude_mut(&mut s.claude).filter(|link| link.held.given.ends.len() < ENDS) else { return };
    link.held.given.ends.push(clip(&sanitize(&format!("{} ({}, {}); its output: {output}", text("summary"), text("task_id"), text("status"))), END_CHARS));
}

/// The program took the input `request_id` up while its conversation is being emptied: the new one is given it again when this turn is ended for it.
pub(super) fn took(s: &mut Session, request_id: &str) {
    let text = s.waiting.iter().find(|(id, _)| id == request_id).cloned();
    let Some(link) = claude_mut(&mut s.claude) else { return };
    link.held.took = true;
    if link.anew.as_ref().is_some_and(super::anew::Anew::asked) { link.held.given.inputs.extend(text); }
}

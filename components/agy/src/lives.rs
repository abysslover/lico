//! What would end with the program (M36-P08), as far as the program shows it: the tool calls that have not ended (a background command, a timer, a daemon: their calls stay open when the turn ends, measured with agy
//! 1.6.5), and whether helpers were ever made. The calls that make a sub-agent or a worker of a swarm end at once while the helper lives on, and nothing says when it is gone: one such call counts until the
//! program is started again. A program that was just started or resumed holds nothing: agy ends all of it with its process.

use serde_json::{json, Value};
use std::collections::BTreeMap;

use crate::conn::update_of;

/// The calls that are kept. A program that has more open ones holds something for good.
const MOST: usize = 256;
/// The call that puts a question to the person: it is answered with the next prompt.
const QUESTION: &str = "Run ask_question";
/// The calls behind which something lives that no later word ends.
const HELPERS: [&str; 3] = ["Run invoke_subagent", "Run manage_subagents", "Run swarm"];
/// The commands that put the conversation at work of its own.
const MODES: [&str; 2] = ["/goal", "/swarm"];

#[derive(Default)]
pub struct Lives {
    calls: BTreeMap<String, bool>,
    for_good: bool,
}

impl Lives {
    /// A message of the program.
    pub fn hears(&mut self, message: &Value) {
        let Some(call) = update_of(message, "tool_call").or_else(|| update_of(message, "tool_call_update")) else { return };
        let Some(id) = call.get("toolCallId").and_then(Value::as_str) else { return };
        let title = call.get("title").and_then(Value::as_str);
        self.for_good |= title.is_some_and(|title| HELPERS.contains(&title));
        let begins = call.get("sessionUpdate").and_then(Value::as_str) == Some("tool_call");
        match call.get("status").and_then(Value::as_str) {
            Some("pending" | "in_progress") | None if !begins && !self.calls.contains_key(id) => {} // (it has ended, or was never told of)
            Some("pending" | "in_progress") | None => {
                let asks = title == Some(QUESTION);
                *self.calls.entry(id.to_string()).or_insert(asks) |= asks;
                if self.calls.len() > MOST {
                    self.calls.pop_first();
                    self.for_good = true;
                }
            }
            Some(_) => drop(self.calls.remove(id)),
        }
    }

    /// Words for the program.
    pub fn told(&mut self, text: &str) {
        self.for_good |= text.split_whitespace().next().is_some_and(|first| MODES.contains(&first));
    }

    /// The turn was cancelled: the program has ended what it ran beside it (measured), helpers excepted.
    pub fn cancelled(&mut self) {
        self.calls.clear();
    }

    /// A question of the program is open.
    pub fn asks(&self) -> bool {
        self.calls.values().any(|asks| *asks)
    }

    /// Work that was seen to begin has not ended.
    pub fn runs(&self) -> bool {
        self.calls.values().any(|asks| !*asks)
    }

    pub fn holds(&self) -> bool {
        self.for_good || !self.calls.is_empty()
    }

    pub fn said(&self) -> Value {
        json!({"calls": self.calls, "for_good": self.for_good})
    }

    /// Of a build of the host that did not say it: nobody knows what runs, so something does.
    pub fn of(said: &Value) -> Lives {
        Lives { calls: serde_json::from_value(said["calls"].clone()).unwrap_or_default(), for_good: said["for_good"].as_bool().unwrap_or(true) }
    }
}

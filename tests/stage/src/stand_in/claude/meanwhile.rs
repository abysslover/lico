//! What reaches the program while it does something else, and what it begins by itself (M36-P02). A message with the priority `now` comes before all that waits and ends the turn that runs, as 2.1.358 was
//! measured to do. Files beside `<received>` say what a real program does by chance:
//!
//! | File | What happens |
//! |---|---|
//! | `.first` with `task`, `monitor` or `input` | the next `/clear` finds a turn that has just begun: for the end of the first task, for a watch that says nothing of itself, or for the first input that waits |
//! | `.deaf` | `/clear` and what came with it are not looked at while the file is there; the rest is |
//! | `.apart` | it does one thing that waits in its own line between the next `/clear` and what came with it, once |
//! | `.no_clear` | it knows no `/clear`; with `back` it does not begin on what came with it before that is taken back |
//! | `.die_at_clear` | it ends when it is to look at `/clear` |
//! | `.trigger` with `plan_mode_exit` | the next `/clear` is said as an emptying of another kind, once |
//! | `.task_end`, `.tick` | the first task ends, or the timer of `cron` comes: each begins a turn, once |

use serde_json::{json, Value};
use std::process::exit;
use std::time::{Duration, Instant};

use super::super::parts::{exists, uuid};
use super::{answer, Claude};

const LOOK: Duration = Duration::from_millis(20);

fn now(message: &Value) -> bool {
    message["priority"] == "now"
}

impl Claude {
    /// The next line of the input when it comes `within` this time. The program ends when its input does.
    fn heard(&mut self, within: Duration) -> Option<Value> {
        use std::sync::mpsc::RecvTimeoutError::{Disconnected, Timeout};
        match self.lines.recv_timeout(within) {
            Ok(raw) => {
                self.log.line(&raw);
                Some(serde_json::from_str(&raw).unwrap_or(Value::Null))
            }
            Err(Timeout) => None,
            Err(Disconnected) => exit(0),
        }
    }

    pub(super) fn read(&mut self) -> Value {
        loop {
            if let Some(message) = self.heard(LOOK) { return message; }
        }
    }

    fn beside(&self, name: &str) -> String {
        format!("{}.{name}", self.received)
    }

    pub(super) fn once(&self, name: &str) -> Option<String> {
        let text = std::fs::read_to_string(self.beside(name)).ok().filter(|_| !self.received.is_empty())?;
        std::fs::remove_file(self.beside(name)).ok().map(|()| text.trim().to_string())
    }

    /// What is neither the answer nor the stop a turn waits for.
    pub(super) fn meanwhile(&mut self, reply: Value) {
        match reply["type"].as_str() {
            Some("control_request") => self.control(&reply),
            Some("user") if now(&reply) && exists(&self.beside("deaf")) => self.not_heard.push(reply),
            Some("user") if now(&reply) => {
                let at = self.queued.iter().take_while(|m| now(m)).count();
                self.queued.insert(at, reply);
            }
            Some("user") => self.queued.push_back(reply),
            _ => {}
        }
    }

    /// The next thing to do, when there is one.
    pub(super) fn next(&mut self) -> Option<Value> {
        while let Some(message) = self.heard(if self.queued.is_empty() { LOOK } else { Duration::ZERO }) { self.meanwhile(message); }
        self.hears_after_all();
        self.queued.pop_front()
    }

    fn hears_after_all(&mut self) {
        if !self.not_heard.is_empty() && !exists(&self.beside("deaf")) {
            std::mem::take(&mut self.not_heard).into_iter().rev().for_each(|message| self.queued.push_front(message));
        }
    }

    /// Lets time go by in a turn; true when the turn was ended meanwhile.
    pub(super) fn passes(&mut self, time: Duration) -> bool {
        let end = Instant::now() + time;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if let Some(message) = self.heard(left.min(LOOK)) {
                if self.interrupted(&message, "aborted_streaming") { return true; }
                self.meanwhile(message);
            }
            self.hears_after_all();
            if self.ended_for_it("aborted_streaming") { return true; }
            if left.is_zero() { return false; }
        }
    }

    /// Whether the turn that runs ends for a message that is to come now.
    pub(super) fn ended_for_it(&mut self, why: &str) -> bool {
        let ends = self.queued.front().is_some_and(now);
        if ends {
            self.result(json!({"terminal_reason": why}));
            self.started = false;
        }
        ends
    }

    pub(super) fn takes_back(&mut self, id: &Value, uuid: &Value) {
        let (held, words) = (self.queued.len(), self.queued.iter().any(|m| m["uuid"] == *uuid && now(m)));
        let begins = std::fs::read_to_string(self.beside("first")).is_ok_and(|what| what.trim() == "input"); // (it begins on the first of them in this moment)
        let first = self.queued.iter().find(|m| !now(m)).map(|m| m["uuid"].clone()).filter(|_| begins);
        self.queued.retain(|m| m["uuid"] != *uuid || first.as_ref() == Some(uuid));
        // (whether the real one says this too was not measured: the host is to manage with it, as here for an input, and without it, as for the words)
        if self.queued.len() < held && !words { self.event("command_lifecycle", json!({"command_uuid": uuid, "state": "cancelled"})); }
        answer(id, json!({"cancelled": self.queued.len() < held, "message_uuid": uuid}));
    }

    /// Between `/clear` and the words that came with it.
    pub(super) fn before_the_words(&mut self) {
        if self.once("apart").is_none() { return; }
        let Some(at) = self.queued.iter().position(|m| !now(m)) else { return };
        let input = self.queued.remove(at).unwrap();
        self.turn(&input);
    }

    /// Reads on until the words that came with `/clear` are in its line (`there`), or are not.
    fn until_the_words_are(&mut self, there: bool) {
        while self.queued.iter().any(now) != there {
            if let Some(message) = self.heard(LOOK) { self.meanwhile(message); }
        }
    }

    /// The end of the first task, as the program says it before the turn that it begins.
    fn first_ends(&mut self) {
        if self.tasks.is_empty() { return; }
        let ended = self.tasks.remove(0);
        let id = ended["task_id"].as_str().unwrap();
        self.event("system", json!({"subtype": "task_notification", "task_id": id, "status": "completed", "output_file": format!("/tmp/tasks/{id}.output"), "summary": format!("Background command \"{id}\" completed")}));
        self.event("system", json!({"subtype": "background_tasks_changed", "tasks": self.tasks}));
    }

    /// Before `/clear` is looked at: a turn that has just begun is ended for it.
    pub(super) fn before_it_is_empty(&mut self) {
        if exists(&self.beside("die_at_clear")) { exit(3); }
        let Some(what) = self.once("first") else { return };
        match what.as_str() {
            "task" => self.first_ends(),
            "input" => {
                let Some(at) = self.queued.iter().position(|m| !now(m)) else { return };
                let input = self.queued.remove(at).unwrap();
                self.event("command_lifecycle", json!({"command_uuid": input["uuid"], "state": "started"}));
                self.event("user", json!({"uuid": input["uuid"], "parent_tool_use_id": null, "isReplay": true, "message": input["message"]}));
            }
            _ => {}
        }
        self.init(true);
        self.say("I begin");
        self.result(json!({"terminal_reason": "aborted_streaming"}));
    }

    /// True when it knows no `/clear`, and has said so.
    pub(super) fn knows_no_such_command(&mut self, message: &Value) -> bool {
        let Ok(how) = std::fs::read_to_string(self.beside("no_clear")) else { return false };
        self.until_the_words_are(true);
        let words = if how.trim() == "back" { None } else { self.queued.pop_front() };
        self.init(true);
        self.result(json!({"num_turns": 0, "result": "Unknown command: /clear"}));
        self.event("command_lifecycle", json!({"command_uuid": message["uuid"], "state": "completed"}));
        match words {
            Some(words) => self.turn(&words), // (nothing the host says of them now comes before it)
            None => self.until_the_words_are(false),
        }
        true
    }

    /// A timer, whose turns come by themselves.
    pub(super) fn sets_a_timer(&mut self) {
        self.timer = true;
        self.uses("CronCreate", json!({"cron": "*/5 * * * *", "prompt": "look at the mail"}));
        self.told(json!([{"type": "tool_result", "tool_use_id": "toolu_x", "content": "Scheduled"}]));
    }

    /// What begins a turn with no word of the host: it comes to the conversation that is there now, which knows what was put into it.
    pub(super) fn by_itself(&mut self) {
        let what = if !self.tasks.is_empty() && self.once("task_end").is_some() {
            self.first_ends();
            "the task has ended"
        } else if self.timer && self.once("tick").is_some() {
            "the timer came"
        } else {
            return;
        };
        self.init(true);
        self.put.push(what.into());
        let put = std::mem::take(&mut self.put).join("\n");
        self.say(&format!("echo: {put}"));
        self.result(json!({"uuid": uuid()}));
    }
}

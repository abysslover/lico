//! The commands that Codex leaves running when it ends its turn (M31-P10). Measured with 0.180.0: a command that outlives the first wait of its call goes on after the turn, and its end is told to
//! the client alone (`item/completed`): the model is not called again, so an agent that waits for its own command waits for ever, or asks again and again. Here the host counts them, and tells the
//! agent the end of a command that it cannot have heard. Pure: what is told, and when, is decided from the messages of the program; nothing here waits or reads a clock.

use std::collections::{HashMap, VecDeque};

use serde_json::{json, Value};

use crate::session::tasks::Task;

/// The most commands followed at once, and the most ends told in one message.
const MOST: usize = 64;
/// The inputs with an end in them that are remembered, to be told again when they are lost.
const TOLD: usize = 16;
/// The end of a command's output that is told: the last lines, up to these many characters.
const TAIL: usize = 1_500;
const COMMAND: usize = 300;

struct Open {
    command: String,
    /// When it began (unix seconds; 0: not known).
    since: u64,
    /// It still ran when the answer that called it was complete: the call came back without its end.
    outlived: bool,
    /// A turn ended while it ran.
    left: bool,
    /// The person stopped the turn that started it: its end is not told.
    quiet: bool,
}

struct End {
    text: String,
    /// The answers of the model that ended since. The first may have been asked for before the command ended; the second was told of the end by the program itself.
    answers: u32,
}

#[derive(Default)]
pub(super) struct Commands {
    open: HashMap<String, Open>,
    ended: Vec<End>,
    tell: Vec<String>,
    /// The last inputs that told an end, with their words: one that the program took and the model never had is told again.
    told: VecDeque<(String, String)>,
}

impl Commands {
    /// All of it as words, for the host that goes on with the program (M31-P12).
    pub(super) fn said(&self) -> Value {
        json!({
            "open": self.open.iter().map(|(id, o)| (id, &o.command, o.outlived, o.left, o.quiet)).collect::<Vec<_>>(),
            "since": self.open.iter().map(|(id, o)| (id.as_str(), o.since)).collect::<HashMap<_, _>>(), // (a word of its own: a build before this one said the five above)
            "ended": self.ended.iter().map(|end| (&end.text, end.answers)).collect::<Vec<_>>(),
            "tell": self.tell,
            "told": self.told,
        })
    }

    pub(super) fn of(said: &Value) -> Option<Commands> {
        let open: Vec<(String, String, bool, bool, bool)> = serde_json::from_value(said["open"].clone()).ok()?;
        let ended: Vec<(String, u32)> = serde_json::from_value(said["ended"].clone()).ok()?;
        let since: HashMap<String, u64> = serde_json::from_value(said["since"].clone()).unwrap_or_default();
        Some(Commands {
            open: open.into_iter().map(|(id, command, outlived, left, quiet)| { let since = since.get(&id).copied().unwrap_or(0); (id, Open { command, since, outlived, left, quiet }) }).collect(),
            ended: ended.into_iter().map(|(text, answers)| End { text, answers }).collect(),
            tell: serde_json::from_value(said["tell"].clone()).ok()?,
            told: serde_json::from_value(said["told"].clone()).unwrap_or_default(), // (a build before M36-P05 does not say it)
        })
    }

    pub(super) fn started(&mut self, id: &str, command: &str, now: u64) {
        if self.open.len() < MOST {
            self.open.insert(id.to_string(), Open { command: command.to_string(), since: now, outlived: false, left: false, quiet: false });
        }
    }

    /// A command ended; `turn`: a turn of the thread that began it runs.
    pub(super) fn ended(&mut self, id: &str, exit: Option<i64>, output: &str, turn: bool) {
        let Some(open) = self.open.remove(id) else { return };
        if open.quiet || (turn && !open.outlived) {
            return; // (one that ended within its call: the call's own answer says so)
        }
        let text = words(&open.command, exit, output);
        if turn {
            self.ended.push(End { text, answers: 0 });
        } else {
            self.tell.push(text);
        }
    }

    /// An answer of the model is complete, with the tools it called.
    pub(super) fn answered(&mut self) {
        self.open.values_mut().for_each(|open| open.outlived = true);
        for end in &mut self.ended {
            end.answers += 1;
        }
        self.ended.retain(|end| end.answers < 2);
    }

    /// The conversation was made shorter: what its model knows of an end is not known any more.
    pub(super) fn shorter(&mut self) {
        self.ended.iter_mut().for_each(|end| end.answers = 0);
    }

    /// The turn is over; `whole`: it came to its own end.
    pub(super) fn turn_over(&mut self, whole: bool) {
        for open in self.open.values_mut() {
            open.quiet |= !whole && !open.left; // (one that an earlier turn left is not of the turn that was stopped)
            open.left = true;
        }
        let ended = std::mem::take(&mut self.ended);
        if whole {
            self.tell.extend(ended.into_iter().map(|end| end.text));
        }
    }

    /// The ones that run beside the turns, the longest running first.
    pub(super) fn left(&self) -> Vec<Task> {
        let mut left: Vec<Task> = self.open.iter().filter(|(_, open)| open.left).map(|(id, open)| Task { id: id.clone(), what: open.command.clone(), kind: "command", since: open.since }).collect();
        left.sort_by(|a, b| (a.since, &a.id).cmp(&(b.since, &b.id)));
        left
    }

    /// What the agent is to be told now, once, in the input `request`.
    pub(super) fn to_tell(&mut self, request: impl FnOnce() -> String) -> Option<(String, String)> {
        let mut told = std::mem::take(&mut self.tell);
        let more = told.len().saturating_sub(MOST);
        told.truncate(MOST);
        if more > 0 {
            told.push(format!("({more} more ended.)"));
        }
        if told.is_empty() {
            return None;
        }
        let one = (request(), told.join("\n"));
        self.told.push_back(one.clone());
        self.told.drain(..self.told.len().saturating_sub(TOLD));
        Some(one)
    }

    /// The program took the input `request` into a turn that was stopped before the model had it: what it told is told again. (Only the end of a command that an earlier turn or an earlier conversation left
    /// running is told in a turn, and a stop of that turn does not silence it.)
    pub(super) fn lost(&mut self, request: &str) {
        if let Some(at) = self.told.iter().position(|(told, _)| told == request) {
            self.tell.extend(self.told.remove(at).map(|(_, words)| words));
        }
    }
}

/// `The command you left running has ended: exit 0.`, the command, and the end of what it printed, each line set in as its text.
fn words(command: &str, exit: Option<i64>, output: &str) -> String {
    let exit = exit.map_or("its exit is not known".to_string(), |code| format!("exit {code}"));
    let mut text = format!("The command you left running has ended: {exit}.\nCommand: {}", lico_text::clip(&lico_text::sanitize(command), COMMAND));
    let output = output.trim_end();
    let start = output.char_indices().rev().nth(TAIL).map_or(0, |(at, _)| output[at..].find('\n').map_or(at, |line| at + line + 1));
    if start > 0 {
        text.push_str("\nThe end of its output:");
    } else if !output.is_empty() {
        text.push_str("\nIts output:");
    }
    for line in output[start..].lines() {
        text.push_str("\n    ");
        text.push_str(&lico_text::sanitize(line));
    }
    text
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/codex/left_running_tests.rs"]
mod tests;

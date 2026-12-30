//! What a session runs beside its turns, one by one (M31-P16): the window names each task when the person opens the list behind `BG: 2`. The programs say it in different ways, so the adapters
//! give what their program said and this module keeps the list: which ones run, since when, and the last few that ended. The number alone stays `Session::background`.

use std::collections::VecDeque;

use serde_json::{json, Value};

/// How many are said of the running ones, how many that ended are kept, how many commands are remembered by the number of their call, and how long the words of a task may be.
const MOST: usize = 24;
const ENDED: usize = 5;
const CALLS: usize = 64;
const WORDS: usize = 200;

/// A task as the adapter gives it: the program's own number for it, what it is in words, its kind (`command`, `agent`, `tool` or `task`) and since when it runs (0: not said).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub what: String,
    pub kind: &'static str,
    pub since: u64,
}

#[derive(Debug, Default)]
pub struct Tasks {
    running: Vec<Task>,
    ended: VecDeque<(Task, u64)>,
    /// The commands the program called, by the number of the call, and by the number of the task when the program said which task the call became.
    called: VecDeque<(String, String)>,
    named: VecDeque<(String, String)>,
}

fn keep(list: &mut VecDeque<(String, String)>, key: &str, words: &str) {
    if list.len() == CALLS {
        list.pop_front();
    }
    list.push_back((key.to_string(), words.to_string()));
}

fn words_of(list: &VecDeque<(String, String)>, key: &str) -> Option<String> {
    list.iter().rev().find(|(known, _)| known == key).map(|(_, words)| words.clone())
}

fn kind_of(word: &str) -> &'static str {
    ["command", "agent", "tool"].into_iter().find(|kind| *kind == word).unwrap_or("task")
}

/// The words of a task on one line.
fn one_line(words: &str) -> String {
    lico_text::clip(&lico_text::sanitize(&words.split_whitespace().collect::<Vec<_>>().join(" ")), WORDS)
}

impl Tasks {
    /// The program called a command: `call` is its own number for the call.
    pub fn command_called(&mut self, call: &str, command: &str) {
        keep(&mut self.called, call, &one_line(command));
    }

    /// The call became the task `id`: the command says more than the program's words for the task, also when the task was named before.
    pub fn call_became(&mut self, call: &str, id: &str) {
        let Some(command) = words_of(&self.called, call) else { return };
        if let Some(task) = self.running.iter_mut().find(|task| task.id == id) {
            task.what.clone_from(&command);
        }
        keep(&mut self.named, id, &command);
    }

    /// All that run now, as the program says: what is not among them any more has ended, at `now`.
    pub fn run_now(&mut self, list: Vec<Task>, now: u64) {
        for old in std::mem::take(&mut self.running) {
            match list.iter().any(|task| task.id == old.id) {
                true => self.running.push(old),
                false => self.has_ended(old, now),
            }
        }
        for mut task in list {
            if !self.running.iter().any(|known| known.id == task.id) {
                task.what = words_of(&self.named, &task.id).unwrap_or_else(|| one_line(&task.what));
                task.since = if task.since == 0 { now } else { task.since.min(now) };
                self.running.push(task);
            }
        }
    }

    fn has_ended(&mut self, task: Task, now: u64) {
        self.ended.push_front((task, now));
        self.ended.truncate(ENDED);
    }

    /// The ones that run now.
    pub fn running(&self) -> &[Task] {
        &self.running
    }

    /// The process is gone, and all it ran with it.
    pub fn clear(&mut self) {
        *self = Tasks::default();
    }

    /// The list for the status, the longest running first and then the ones that ended, the last first; none when there is nothing to say.
    pub fn json(&self) -> Option<Value> {
        let running = self.running.iter().take(MOST).map(|task| json!({"what": task.what, "kind": task.kind, "since": task.since}));
        let ended = self.ended.iter().map(|(task, at)| json!({"what": task.what, "kind": task.kind, "since": task.since, "ended": at}));
        let all: Vec<Value> = running.chain(ended).collect();
        (!all.is_empty()).then_some(Value::Array(all))
    }

    /// The same as words for the next build of the host (M31-P12).
    pub(super) fn said(&self) -> Value {
        let one = |task: &Task| json!([task.id, task.what, task.kind, task.since]);
        json!({
            "running": self.running.iter().map(one).collect::<Vec<_>>(), "ended": self.ended.iter().map(|(task, at)| json!([one(task), at])).collect::<Vec<_>>(),
            "called": self.called, "named": self.named,
        })
    }

    /// What `said` said; a build that did not say it has nothing to go on with, and the program names what runs at its next change.
    pub(super) fn of(said: &Value) -> Tasks {
        let one = |v: &Value| Some(Task { id: v[0].as_str()?.to_string(), what: v[1].as_str()?.to_string(), kind: kind_of(v[2].as_str()?), since: v[3].as_u64()? });
        let all = |name: &str| said[name].as_array().cloned().unwrap_or_default();
        let pairs = |name: &str| serde_json::from_value(said[name].clone()).unwrap_or_default();
        Tasks {
            running: all("running").iter().filter_map(one).collect(),
            ended: all("ended").iter().filter_map(|v| Some((one(&v[0])?, v[1].as_u64()?))).collect(),
            called: pairs("called"),
            named: pairs("named"),
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/components/core/unit/session/tasks__tests.rs"]
mod tests;

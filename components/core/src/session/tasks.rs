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
mod tests {
    use super::*;

    fn task(id: &str, what: &str, since: u64) -> Task {
        Task { id: id.into(), what: what.into(), kind: "command", since }
    }

    #[test]
    fn what_runs_is_listed_with_its_command_and_what_ended_stands_after_it() {
        let mut t = Tasks::default();
        assert_eq!(t.json(), None);
        // the order of the real program: the call, then the list, then which call the task is
        t.command_called("c1", "sleep 60;\n  echo done");
        t.run_now(vec![task("b1", "wait a minute", 40)], 50);
        assert_eq!(t.json().unwrap(), json!([{"what": "wait a minute", "kind": "command", "since": 40}]));
        t.call_became("c1", "b1");
        assert_eq!(t.json().unwrap()[0]["what"], "sleep 60; echo done");
        t.call_became("c9", "b1");
        assert_eq!(t.json().unwrap()[0]["what"], "sleep 60; echo done", "a call that is not known changes nothing");
        // and the other order: the task was a call of the turn first and is moved to the background later
        t.command_called("c2", "make");
        t.call_became("c2", "b2");
        t.run_now(vec![task("b1", "wait a minute", 40), task("b2", "build", 0), task("b3", "look", 99)], 60);
        assert_eq!(t.json().unwrap(), json!([{"what": "sleep 60; echo done", "kind": "command", "since": 40}, {"what": "make", "kind": "command", "since": 60}, {"what": "look", "kind": "command", "since": 60}]), "a start that is not said, or not over yet, is now");
        t.run_now(vec![task("b2", "build", 0)], 70);
        assert_eq!(t.json().unwrap(), json!([{"what": "make", "kind": "command", "since": 60}, {"what": "look", "kind": "command", "since": 60, "ended": 70}, {"what": "sleep 60; echo done", "kind": "command", "since": 40, "ended": 70}]));
        t.clear();
        assert_eq!(t.json(), None);
    }

    #[test]
    fn the_lists_are_bounded_and_the_words_too() {
        let mut t = Tasks::default();
        for n in 0..200 {
            t.command_called(&format!("c{n}"), &"x".repeat(900));
            t.call_became(&format!("c{n}"), &format!("b{n}"));
        }
        assert_eq!((t.called.len(), t.named.len()), (CALLS, CALLS));
        t.run_now((0..100).map(|n| task(&format!("b{n}"), "\u{1b}[31mred", 1)).collect(), 9);
        let said = t.json().unwrap();
        assert_eq!(said.as_array().unwrap().len(), MOST);
        assert!(!said[0]["what"].as_str().unwrap().contains('\u{1b}'));
        t.run_now(vec![task("b199", "", 1)], 10);
        let said = t.json().unwrap();
        assert_eq!(said.as_array().unwrap().len(), 1 + ENDED);
        assert!(said[0]["what"].as_str().unwrap().chars().count() <= WORDS + 3, "{said}");
    }

    #[test]
    fn the_next_build_goes_on_with_the_list_and_one_that_was_told_nothing_begins_anew() {
        let mut t = Tasks::default();
        t.command_called("c1", "make");
        t.call_became("c1", "b1");
        t.run_now(vec![task("b1", "", 5), Task { kind: "agent", ..task("a1", "reads", 6) }], 7);
        t.run_now(vec![task("b1", "", 5)], 8);
        t.command_called("c2", "ls");
        let mut next = Tasks::of(&t.said());
        assert_eq!((next.json(), next.said()), (t.json(), t.said()));
        next.call_became("c2", "b1");
        assert_eq!(next.json().unwrap()[0]["what"], "ls");
        assert_eq!(next.json().unwrap()[1]["kind"], "agent");
        assert_eq!(Tasks::of(&Value::Null).json(), None);
        assert_eq!((kind_of("tool"), kind_of("other")), ("tool", "task"));
    }
}

//! The threads of one Codex program (M36-P05). A sub-agent of Codex is a thread of its own in the program of its parent, and every message names the thread it is of. Measured with 0.180.0: the parent
//! names an agent (`subAgentActivity`), also after the first messages of the agent's own thread; the agent ends with `turn/completed` of its thread; its answer lies in the mailbox of the parent, which is not
//! woken by it and reads it from the second request to the model on, never in the first one of a turn. A request is counted (`thread/tokenUsage/updated`) when the tools its answer called have ended, a wait
//! for an agent too; and the turn that makes a conversation shorter counts three times and reads nothing. Here a message is sorted, the agents are followed, and it is decided which of their answers the
//! main thread has to be told by the host, and when. Pure: nothing here waits, writes or reads a clock.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::agent_answers::TOLD;
use crate::session::tasks::Task;

/// The most threads beside the main one that are remembered, and the most answers that wait.
const MOST: usize = 64;
/// What is kept of an answer: one message to the main thread holds it. Codex keeps the whole answer in its record of the thread.
const ANSWER: usize = 40 * 1024;
/// The item of a conversation that is made shorter.
pub(super) const SHORTER: &str = "contextCompaction";
/// The longest words of one answer: with the lines around them they are one message (`TOLD`).
const MOST_WORDS: usize = TOLD - 1024;
const NAME: usize = 60;

/// Whose a message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Whose {
    /// Of the conversation of the session, or of the whole program.
    Main,
    /// Of a conversation the session went on from in this program: what it left running goes on, and its turns are over.
    Holder,
    Agent,
    /// Nobody has named the thread yet.
    Unknown,
}

/// The thread a message names: none for one of the whole program, or of a program that names none.
pub(super) fn named_in(params: &Value) -> Option<&str> {
    params["threadId"].as_str().or_else(|| params.pointer("/thread/id")?.as_str())
}

fn turn_in(params: &Value) -> Option<&str> {
    params["turnId"].as_str().or_else(|| params.pointer("/turn/id")?.as_str())
}

/// A thread that is neither the main one nor a holder.
#[derive(Default)]
struct Thread {
    /// The path its parent gave it (`/root/one`); none: nobody has said that it is an agent.
    path: Option<String>,
    parent: String,
    turn: Option<String>,
    since: u64,
    said: Option<String>,
    error: Option<String>,
    /// How its last turn ended, when nobody had named it yet.
    early: Option<String>,
}

/// The end of an agent's work, until the main thread has it.
struct Answer {
    who: String,
    thread: String,
    status: String,
    text: String,
    /// The agent that started this one, while its turn runs: it reads the answer itself. None: the main thread.
    reader: Option<String>,
    /// It lies in the mailbox of its reader, whose model was asked so often since, in the turn that runs; none: only the host can tell it.
    asked: Option<u32>,
    /// The input that tells it is on its way.
    told: Option<String>,
}

impl Answer {
    /// Its reader may still find it in its mailbox. `turn`: one of the main thread runs or was asked for.
    fn may_be_read(&self, turn: bool) -> bool {
        self.asked.is_some() && (turn || self.reader.is_some())
    }
}

/// What became of an input that tells an answer.
pub(super) enum Input {
    Taken,
    Waits,
    Lost,
}

pub(super) struct Threads {
    threads: HashMap<String, Thread>,
    answers: Vec<Answer>,
    /// No answer begins a turn: the person stopped the last one, it failed, or the program was started for the person and none has begun since.
    quiet: bool,
    /// The conversation is over the person's limit: the same, until the next turn or the next conversation.
    over: bool,
    /// The threads whose conversation is being made shorter (none: the main one): what is counted meanwhile is no reading.
    shortens: Vec<Option<String>>,
    /// What is to stand on the disk has changed.
    changed: bool,
}

impl Default for Threads {
    fn default() -> Threads {
        Threads { threads: HashMap::new(), answers: Vec::new(), quiet: true, over: false, shortens: Vec::new(), changed: false }
    }
}

/// `one` of `/root/one`.
fn name_of(path: &str) -> String {
    let name = lico_text::clip(&lico_text::sanitize(path.strip_prefix("/root/").unwrap_or(path)), NAME);
    if name.is_empty() { "an agent".into() } else { format!("agent {name}") }
}

impl Threads {
    /// Whose the message with `params` is. `main`: the number of the main thread (none while the program has not said it); `turn`: the turn of it that runs; `before`: whether the session went on from a thread.
    pub(super) fn whose(&self, main: Option<&str>, turn: Option<&str>, before: impl Fn(&str) -> bool, params: &Value) -> Whose {
        let (Some(main), Some(thread)) = (main, named_in(params)) else { return Whose::Main };
        if thread == main {
            Whose::Main
        } else if self.threads.get(thread).is_some_and(|t| t.path.is_some()) {
            Whose::Agent
        } else if before(thread) {
            Whose::Holder
        } else if turn.is_some() && turn_in(params) == turn {
            Whose::Main // (the turn the host began itself: whatever its thread is called, its end is awaited)
        } else {
            Whose::Unknown
        }
    }

    /// Who asks or speaks, for the person; nothing for the main thread.
    pub(super) fn who(&self, whose: Whose, params: &Value) -> Option<String> {
        match whose {
            Whose::Main => None,
            Whose::Holder => Some("the conversation before".into()),
            _ => Some(name_of(named_in(params).and_then(|t| self.threads.get(t)?.path.as_deref()).unwrap_or(""))),
        }
    }

    /// The agents that work, with the main turn or beside it.
    pub(super) fn at_work(&self) -> Vec<Task> {
        let at_work = |(id, t): (&String, &Thread)| t.turn.as_ref().and(t.path.as_ref()).map(|path| Task { id: id.clone(), what: name_of(path), kind: "agent", since: t.since });
        self.threads.iter().filter_map(at_work).collect()
    }

    fn thread(&mut self, id: &str) -> Option<&mut Thread> {
        if self.threads.len() >= MOST && !self.threads.contains_key(id) {
            let rests = |named: bool| self.threads.iter().find(|(_, t)| t.turn.is_none() && t.path.is_some() == named).map(|(id, _)| id.clone());
            let gone = rests(false).or_else(|| rests(true)).or_else(|| self.threads.iter().find(|(_, t)| t.path.is_none()).map(|(id, _)| id.clone()))?;
            self.threads.remove(&gone);
            self.reads_no_more(&gone);
        }
        Some(self.threads.entry(id.to_string()).or_default())
    }

    /// A message in which a thread names its agent. `subAgentActivity` was measured; `collabAgentToolCall` is the older form and `parentThreadId` stands in the schema. Gives a line for the record when the
    /// agent is new.
    pub(super) fn names(&mut self, main: Option<&str>, before: impl Fn(&str) -> bool, params: &Value, now: u64) -> Option<String> {
        let item = &params["item"];
        let (parent, agents, path) = match item["type"].as_str() {
            Some("subAgentActivity") => (named_in(params)?, vec![item["agentThreadId"].as_str()?], item["agentPath"].as_str().unwrap_or("")),
            Some("collabAgentToolCall") if item["tool"] == "spawnAgent" => (named_in(params)?, item["receiverThreadIds"].as_array()?.iter().filter_map(Value::as_str).collect(), ""),
            _ => (params.pointer("/thread/parentThreadId")?.as_str()?, vec![params.pointer("/thread/id")?.as_str()?], ""),
        };
        let mut line = None;
        for agent in agents.into_iter().filter(|id| Some(*id) != main && *id != parent && !before(id)) {
            let Some(thread) = self.thread(agent) else { continue };
            if let Some(known) = &mut thread.path {
                if known.is_empty() { *known = path.to_string(); }
                continue;
            }
            (thread.path, thread.parent) = (Some(path.to_string()), parent.to_string());
            if thread.since == 0 { thread.since = now; }
            line = Some(format!("[background] {}: began", name_of(path)));
            if let Some(status) = thread.early.take() {
                line = self.ended(agent, &status, main);
            }
        }
        line
    }

    /// A message of a thread that is neither the main one nor a holder. Gives a line for the record when an agent ended.
    pub(super) fn hears(&mut self, method: &str, params: &Value, main: Option<&str>, now: u64) -> Option<String> {
        let id = named_in(params)?;
        let text = |at: &str| params.pointer(at).and_then(Value::as_str);
        match method {
            "turn/started" => {
                let thread = self.thread(id)?;
                (thread.turn, thread.since, thread.said, thread.error, thread.early) = (Some(turn_in(params).unwrap_or("").to_string()), now, None, None, None);
            }
            "item/started" | "item/completed" if text("/item/type") == Some(SHORTER) => self.shorter(Some(id), method == "item/started"),
            "thread/tokenUsage/updated" => {
                self.asked(Some(id));
            }
            "item/completed" if text("/item/type") == Some("agentMessage") => {
                let thread = self.thread(id)?;
                let on_the_way = matches!(text("/item/phase"), Some("commentary" | "partial_answer"));
                if !on_the_way || thread.said.is_none() {
                    thread.said = text("/item/text").map(|said| lico_text::clip(&lico_text::lines::shown(said), ANSWER));
                }
            }
            "error" if params["willRetry"] != true => self.thread(id)?.error = text("/error/message").map(|said| lico_text::clip(said, ANSWER)),
            "turn/completed" => {
                let thread = self.threads.get_mut(id)?;
                if let Some(error) = text("/turn/error/message") {
                    thread.error = Some(lico_text::clip(error, ANSWER));
                }
                return self.over(id, text("/turn/status").unwrap_or("completed"), main);
            }
            "thread/closed" if self.threads.get(id)?.turn.is_some() => return self.over(id, "closed", main), // (no end of its turn comes any more)
            _ => {}
        }
        None
    }

    fn over(&mut self, id: &str, status: &str, main: Option<&str>) -> Option<String> {
        self.reads_no_more(id);
        let thread = self.threads.get_mut(id)?;
        if thread.turn.take().is_none() && thread.said.is_none() && thread.error.is_none() {
            return None; // (an end that was told before)
        }
        if thread.path.is_none() {
            thread.early = Some(status.to_string());
            return None;
        }
        self.ended(id, status, main)
    }

    /// The turn of the agent `id` is over, and nothing wakes it: what it has not read of the answers of its own agents is for the main thread.
    fn reads_no_more(&mut self, id: &str) {
        self.shortens.retain(|thread| thread.as_deref() != Some(id));
        for answer in self.answers.iter_mut().filter(|answer| answer.reader.as_deref() == Some(id)) {
            (answer.reader, answer.asked, self.changed) = (None, None, true);
        }
    }

    /// The turn of an agent is over. Its answer is kept until its parent has read it or the main thread was told. One that was interrupted was stopped by its parent, which knows.
    fn ended(&mut self, id: &str, status: &str, main: Option<&str>) -> Option<String> {
        let thread = self.threads.get_mut(id)?;
        let who = name_of(thread.path.as_deref().unwrap_or(""));
        let (said, error, parent) = (thread.said.take(), thread.error.take(), thread.parent.clone());
        if status != "interrupted" {
            let reader = self.threads.get(&parent).is_some_and(|agent| agent.turn.is_some()).then(|| parent.clone());
            let asked = (reader.is_some() || Some(&*parent) == main).then_some(0);
            if self.answers.len() >= MOST {
                self.answers.remove(0);
            }
            let text = if status == "completed" { said } else { error.or(said) }.unwrap_or_default();
            self.answers.push(Answer { who: who.clone(), thread: id.to_string(), status: status.to_string(), text, reader, asked, told: None });
            self.changed = true;
        }
        Some(format!("[background] {who}: {}", if status == "completed" { "has ended" } else { status }))
    }

    /// A turn of the main thread has begun: an answer may be told again. Its first request does not read the mailbox, so the requests are counted anew: one of the turn before and one of this one are no
    /// reading.
    pub(super) fn turn_began(&mut self) {
        self.stays_quiet(false);
        self.over = false;
        self.shortens.retain(Option::is_some);
        self.count_anew(None);
    }

    /// (it stands on the disk with the answers: a program that is started for the same work takes it over)
    fn stays_quiet(&mut self, quiet: bool) {
        self.changed |= std::mem::replace(&mut self.quiet, quiet) != quiet && !self.answers.is_empty();
    }

    fn count_anew(&mut self, reader: Option<&str>) {
        self.answers.iter_mut().filter(|answer| answer.reader.as_deref() == reader).for_each(|answer| answer.asked = answer.asked.map(|_| 0));
    }

    /// The model has answered a request of the thread `reader` (none: the main one). The first may have been asked before the answer was there; the second had it. False when it was asked for a shorter
    /// conversation, and read nothing.
    pub(super) fn asked(&mut self, reader: Option<&str>) -> bool {
        if self.shortens.iter().any(|thread| thread.as_deref() == reader) {
            return false;
        }
        for answer in self.answers.iter_mut().filter(|answer| answer.reader.as_deref() == reader) {
            answer.asked = answer.asked.map(|n| n + 1);
        }
        let before = self.answers.len();
        self.answers.retain(|answer| answer.told.is_some() || answer.asked.is_none_or(|n| n < 2));
        self.changed |= self.answers.len() != before;
        true
    }

    /// The conversation of the thread `reader` is being made shorter (`begins`), or was. What its model has read of the mailbox is known up to there; the next request may not read it.
    pub(super) fn shorter(&mut self, reader: Option<&str>, begins: bool) {
        self.shortens.retain(|thread| thread.as_deref() != reader);
        if begins {
            self.shortens.push(reader.map(str::to_string));
        } else {
            self.count_anew(reader);
        }
    }

    /// The turn of the main thread is over; `whole`: it came to its own end.
    pub(super) fn turn_over(&mut self, whole: bool) {
        self.shortens.retain(Option::is_some);
        self.stays_quiet(!whole);
    }

    /// The conversation goes on in another thread: what lies in the mailbox of the one before is read by nobody. (An agent that works still reads its own.)
    pub(super) fn goes_on_elsewhere(&mut self) {
        self.answers.iter_mut().filter(|answer| answer.reader.is_none()).for_each(|answer| answer.asked = None);
        self.over = false;
    }

    /// The host may not wake the conversation, which is over the person's limit: the input `request` was not sent.
    pub(super) fn over_the_limit(&mut self, request: &str) {
        self.answers.iter_mut().filter(|answer| answer.told.as_deref() == Some(request)).for_each(|answer| answer.told = None);
        (self.over, self.changed) = (true, true);
    }

    /// The program took the input `request` into a turn that was stopped before the model had it: the answers in it are told again.
    pub(super) fn lost(&mut self, request: &str) {
        for answer in self.answers.iter_mut().filter(|answer| answer.told.as_deref() == Some(request)) {
            (answer.told, self.changed) = (None, true);
        }
    }

    /// What the main thread is to be told now, once, in the input `request`: who has ended, and the words. `turn`: one runs or was asked for, and may still read its mailbox.
    pub(super) fn to_tell(&mut self, turn: bool, request: &str) -> Option<(String, String)> {
        if self.quiet || self.over {
            return None;
        }
        let (mut about, mut words) = (Vec::new(), String::new());
        for answer in self.answers.iter_mut().filter(|answer| answer.told.is_none() && !answer.may_be_read(turn)) {
            let more = answer.words(answer.asked.is_some());
            if !words.is_empty() && words.len() + more.len() > TOLD {
                break;
            }
            answer.told = Some(request.to_string());
            about.push(answer.who.clone());
            words.push_str(if words.is_empty() { "" } else { "\n" });
            words.push_str(&more);
        }
        if about.is_empty() {
            return None;
        }
        self.changed = true;
        Some((if about.len() == 1 { about.remove(0) } else { "agents".into() }, words))
    }

    /// Looks what became of the inputs that tell answers: `state` says it of one.
    pub(super) fn settle(&mut self, state: impl Fn(&str) -> Input) {
        let before = self.answers.len();
        let mut lost = false;
        self.answers.retain_mut(|answer| match answer.told.as_deref().map(&state) {
            Some(Input::Taken) => false,
            Some(Input::Lost) => {
                (answer.told, lost) = (None, true);
                true
            }
            _ => true,
        });
        self.stays_quiet(self.quiet || lost); // (not at once again: a program that refuses it would be asked for ever)
        self.changed |= lost || self.answers.len() != before;
    }

    /// Whether an answer waits, or the disk does not know yet that none does.
    pub(super) fn has_answers(&self) -> bool {
        self.changed || !self.answers.is_empty()
    }

    /// The answers as they stand on the disk, when that has changed; empty when none waits.
    pub(super) fn to_keep(&mut self) -> Option<Vec<Value>> {
        let quiet = self.quiet;
        std::mem::take(&mut self.changed).then(|| {
            self.answers.iter().map(|answer| { let mut said = answer.said(); (said["quiet"], said["words"]) = (quiet.into(), answer.words(false).into()); said }).collect()
        })
    }

    /// The threads of a program that was just started: it holds none of the answers that stand on the disk. `goes_on`: it was started to go on with the work in a new conversation, and not for the person.
    /// `waits`: whether an input that tells some waits in Lico; one that the program before had taken went with it.
    pub(super) fn after(kept: &[Value], goes_on: bool, waits: impl Fn(&str) -> bool) -> Threads {
        let quiet = !goes_on || kept.iter().any(|answer| answer["quiet"] == true);
        let answers = kept.iter().filter_map(Answer::of).map(|answer| Answer { reader: None, asked: None, told: answer.told.filter(|request| waits(request)), ..answer }).collect();
        Threads { answers, quiet, ..Threads::default() }
    }

    /// All of it as words, for the host that goes on with the program (M31-P12).
    pub(super) fn said(&self) -> Value {
        json!({
            "threads": self.threads.iter().map(|(id, t)| json!({"id": id, "path": t.path, "parent": t.parent, "turn": t.turn, "since": t.since, "said": t.said, "error": t.error, "early": t.early})).collect::<Vec<_>>(),
            "answers": self.answers.iter().map(Answer::said).collect::<Vec<_>>(), "quiet": self.quiet, "over": self.over, "shortens": self.shortens,
        })
    }

    /// What `said` said. A build of before said nothing: its agents are named by the next sign of their parent.
    pub(super) fn of(said: &Value) -> Threads {
        let text = |v: &Value| v.as_str().map(str::to_string);
        let one = |v: &Value| Some((text(&v["id"])?, Thread { path: text(&v["path"]), parent: text(&v["parent"])?, turn: text(&v["turn"]), since: v["since"].as_u64()?, said: text(&v["said"]), error: text(&v["error"]), early: text(&v["early"]) }));
        Threads {
            threads: said["threads"].as_array().into_iter().flatten().filter_map(one).collect(),
            answers: said["answers"].as_array().into_iter().flatten().filter_map(Answer::of).collect(),
            quiet: said["quiet"] == true, over: said["over"] == true, shortens: serde_json::from_value(said["shortens"].clone()).unwrap_or_default(), changed: false,
        }
    }
}

impl Answer {
    fn said(&self) -> Value {
        json!({"who": self.who, "thread": self.thread, "status": self.status, "text": self.text, "reader": self.reader, "asked": self.asked, "told": self.told})
    }

    fn of(said: &Value) -> Option<Answer> {
        let text = |key: &str| said[key].as_str().map(str::to_string);
        Some(Answer { who: text("who")?, thread: text("thread")?, status: text("status")?, text: text("text")?, reader: text("reader"), asked: said["asked"].as_u64().map(|n| n as u32), told: text("told") })
    }

    /// `The agent one has ended. Its answer:` and the answer, each line set in as its text. `twice`: it lies in the mailbox of the main thread too.
    fn words(&self, twice: bool) -> String {
        let who = self.who.strip_prefix("an ").map_or_else(|| format!("The {}", self.who), |who| format!("An {who}"));
        let mut words = match (&*self.status, self.text.is_empty()) {
            ("completed", true) => format!("{who} has ended without an answer."),
            ("completed", false) => format!("{who} has ended. Its answer:"),
            (_, true) => format!("{who} did not come to its end ({}).", self.status),
            (_, false) => format!("{who} did not come to its end ({}):", self.status),
        };
        let mut longer = self.text.len() >= ANSWER - 4;
        for line in self.text.lines().map(lico_text::sanitize) {
            if words.len() + line.len() > MOST_WORDS {
                longer = true; // (thousands of short lines grow by being set in)
                break;
            }
            words.push_str("\n    ");
            words.push_str(&line);
        }
        if longer {
            words.push_str(&format!("\n(It was longer: the whole answer is in the record of Codex of the thread {}.)", self.thread));
        }
        if twice {
            words.push_str("\n(Codex may show it to you once more: it is the same answer.)");
        }
        words
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/codex/threads_tests.rs"]
mod tests;

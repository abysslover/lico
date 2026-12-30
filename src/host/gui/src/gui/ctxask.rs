//! The question of a conversation that is over the person's limit (M31-P07v; the owner's words of 2026-12-26, `doc/runbooks/session_exit_and_restart.md`). It is about the context, never about memory: a
//! session that uses much memory does so for its work. It comes once for each time a conversation goes over, when the session is opened or is the one in front, and again whenever the person clicks the
//! square, the `Ctx` of the status line or `Reset session...` of the chat's menu (M33-P09). Over the conversation, which stays in sight: compact and go on, end and go on in an empty context (in the same
//! program or in another one), end, or nothing now.

use std::collections::BTreeMap;
use std::sync::Mutex;

use lico_memguard::{Episodes, Level};
use serde_json::json;

use super::super::ui::row::ctxrow;
use super::super::ui::Row;
use super::super::App;
use super::confirm::{Act, Ask};

/// The times a conversation went over that were asked about.
static EPISODES: Mutex<Option<Episodes>> = Mutex::new(None);
/// The sessions that were told to compact, with what they held then: nothing is asked until the program says another figure.
static COMPACTING: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

const COMPACT: &str = "C";
const RENEW: &str = "E";
const EXIT: &str = "X";
const LATER: &str = "N";
/// The program is ended and another one started, which opens its conversation.
pub(crate) const RENEW_SECONDS: u64 = 40;
/// The programs a session can go on in, with their words, and the keys of those that are not its own, in this order.
const PROGRAMS: [(&str, &str); 4] = [("claude", "Continue in Claude"), ("codex", "Continue in Codex"), ("agy", "Continue in agy"), ("local", "Continue in a local LLM")];
const NUMBERS: [&str; 3] = ["1", "2", "3"];
const ELSEWHERE: &str = "Or go on in another program: a new session of the same name in the same folder is told the last turns, and this one ends.";
/// What Exit and Continue does in the program that stays, and what becomes of a turn that runs in it. (The gentle end of a turn and the goal are not built yet: M36-P03, P04.)
const STAYS: &str = "The program stays: only its conversation is emptied, and it is told the last turns. Background tasks, sub-agents and timers go on; a goal set with /goal does not.";
const IN_IT: &str = " A command that runs in this turn goes on, a call of an MCP tool is cut.";
const LATE: &str = "The program was asked to empty it and has not answered yet; that may still come.";
/// The same of agy, which is not emptied but goes on in its conversation (M36-P08).
const STAYS_SHORT: &str = "The program and its conversation stay: it goes on in a short context, and is told the last turns. Background commands, timers, sub-agents, a swarm and a goal go on, with the same model and effort. Its list of steps is lost.";
const IN_IT_SHORT: &str = " The step that runs is finished first.";
const LATE_SHORT: &str = "The program was asked to shorten it. It finishes its step first, and the summary of a long conversation takes a while.";
const ANSWER_FIRST: &str = "It goes on in a short context after your answer to the open question.";

/// The other programs a conversation of `provider` can go on in, each with its key.
fn others(provider: &str) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> + '_ {
    NUMBERS.iter().zip(PROGRAMS.iter().filter(move |(kind, _)| *kind != provider)).map(|(key, (kind, label))| (*key, *kind, *label))
}

/// One choice: its key, its words, what it means, and whether it is the one to take.
#[derive(Debug, PartialEq)]
pub(crate) struct Choice {
    pub key: &'static str,
    pub label: &'static str,
    pub means: String,
    pub best: bool,
    /// What is said over this choice and those after it (nothing: only room).
    pub over: Option<&'static str>,
}

fn choice(key: &'static str, label: &'static str, means: String, best: bool) -> Choice {
    Choice { key, label, means, best, over: None }
}

/// What the question says of `row`: the sentence and the choices.
pub(crate) fn question(row: &Row, limit: u64) -> (String, Vec<Choice>) {
    let (working, limit) = (row.holds_a_turn(), ctxrow::tokens(row.compacts_at.unwrap_or(limit)));
    let said = match row.fill {
        Some((used, _)) if row.compacts_at.is_some() => format!("This conversation holds {} tokens; its program compacts it by itself at {limit}.", ctxrow::tokens(used)),
        Some((used, _)) if ctxrow::level(row) == Some(Level::Red) => format!("This conversation holds {} tokens; your limit is {limit}.", ctxrow::tokens(used)),
        Some((used, _)) => format!("This conversation holds {} tokens, less than your limit of {limit}.", ctxrow::tokens(used)),
        None => format!("How much this conversation holds comes with its next answer; your limit is {limit}."),
    };
    let said = match row.compaction.as_str() {
        "waits" => format!("{said} It is compacted when this turn ends: you asked for it."),
        "runs" => format!("{said} It is being compacted now."),
        _ => said,
    };
    let runs_now = row.state == "running"; // (one that was closed has nothing to compact or to end)
    let agy = row.provider == "agy";
    let said = if row.not_shortened { format!("{said} It could not be shortened the last time.") } else { said };
    let said = match row.renewal.as_str() {
        "answer" => format!("{said} {ANSWER_FIRST}"),
        "late" => format!("{said} {}", if agy { LATE_SHORT } else { LATE }),
        _ => said,
    };
    // what Claude and agy have under way, they go on with in the program that stays (M36-P02, P08); every other way ends the program
    let (stays, late) = (runs_now && row.renewal == "stays", matches!(row.renewal.as_str(), "late" | "answer"));
    let nothing_ends = stays && agy; // (also not the answer that is being written)
    let runs = match row.background {
        _ if late => " What it runs in the background and its timers end with it.".to_string(),
        0 if row.provider == "claude" => String::new(),
        0 => " What it runs in the background ends with it.".to_string(), // the program does not say whether there is any
        1 => " 1 background task ends with it.".to_string(),
        n => format!(" {n} background tasks end with it."),
    };
    let timers = if stays { " If it has timers, they end with it." } else { "" }; // (the program does not say whether there is any)
    let cut = if working { " The answer that is being written is cut" } else { "" };
    let keeps = working || row.background > 0;
    let mut choices = Vec::new();
    if runs_now && !late && matches!(row.provider.as_str(), "claude" | "codex" | "agy") && row.compaction.is_empty() { // (while the emptying is not confirmed a `/compact` is held back, and dropped when the word comes)
        let when = if working { "When the answer that is being written is done, the" } else { "The" };
        choices.push(choice(COMPACT, "Compact", format!("{when} conversation is shortened to its gist and goes on. Background tasks, sub-agents and waits keep running."), keeps && !nothing_ends && (working || !stays)));
    }
    if PROGRAMS.iter().any(|(kind, _)| *kind == row.provider) {
        let taken_up = if cut.is_empty() { String::new() } else { format!("{cut} and taken up again.") };
        let means = if nothing_ends {
            format!("{STAYS_SHORT}{}", if working { IN_IT_SHORT } else { "" })
        } else if stays {
            format!("{STAYS}{taken_up}{}", if working { IN_IT } else { "" })
        } else {
            format!("The program starts again with an empty context and is told the last turns. Same name, folder and model.{runs}{taken_up}")
        };
        choices.push(choice(RENEW, "Exit and Continue", means, !keeps || nothing_ends || stays && !working)); // (card 60: nothing that runs ends with it)
        choices.extend(others(&row.provider).enumerate().map(|(i, (key, _, label))| Choice { over: (i == 0).then_some(ELSEWHERE), ..choice(key, label, String::new(), false) }));
    }
    if runs_now {
        let ends = if cut.is_empty() { String::new() } else { format!("{cut}.") };
        choices.push(Choice { over: Some(""), ..choice(EXIT, "Exit", format!("The session ends. Its conversation stays in Chats, where a click opens it again.{runs}{timers}{ends}"), false) }); // (apart from the programs above it)
    }
    choices.push(choice(LATER, "Not now", "Nothing changes.".into(), false));
    (said, choices)
}

/// True once for each time the conversation of `row` goes over the limit; any other level ends that time.
fn first_red(row: &Row) -> bool {
    EPISODES.lock().unwrap().get_or_insert_with(Episodes::default).ask(&row.session, ctxrow::level(row).unwrap_or(Level::Ok))
}

/// Whether the question may come by itself for `row`: not where another program drives the conversation, not where the program makes it shorter by itself (M31-P07x), and not for one that is being
/// made shorter or will be when its turn ends.
fn may_ask(row: &Row) -> bool {
    let mut compacting = COMPACTING.lock().unwrap();
    let used = row.fill.map_or(0, |f| f.0);
    if row.compacts_at.is_some() || row.compacts_awaited {
        return false;
    }
    if !row.compaction.is_empty() {
        compacting.insert(row.session.clone(), used); // the figure it has when it is done, until the program says another (agy does with its next answer)
        return false;
    }
    if compacting.get(&row.session).is_some_and(|then| *then == used || used == 0) {
        return false;
    }
    compacting.remove(&row.session);
    row.held_by.is_empty()
}

impl App {
    /// The question that is open, when it is this one.
    pub(crate) fn context_asked(&self) -> Option<&Ask> {
        self.ui.panel.as_ref()?.ask.as_ref().filter(|ask| ask.act == Act::Context)
    }

    /// A click on a row of the list opened the session: if it is over the limit and this is the first look since it is, ask.
    pub(crate) fn context_question(&mut self, id: &str) {
        let asks = self.ui.rows.iter().find(|r| r.session == id).is_some_and(|row| may_ask(row) && first_red(row) && !self.goes_on_by_itself(row));
        if asks {
            self.ask_open(Act::Context);
            self.dirty = true; // it may come with a status, where nothing else asks for a new picture
        }
    }

    /// Near its limit the host lets this conversation go on in an empty context (M33-P17): there is nothing to ask. A local model has no such change.
    fn goes_on_by_itself(&self, row: &Row) -> bool {
        !self.ui.compacts_instead && matches!(row.provider.as_str(), "claude" | "codex" | "agy")
    }

    /// After every status: the times that are over end, and the session in front is asked about when nothing else is on the person's hands (no other question, no words half written).
    pub(crate) fn context_watch(&mut self) {
        for row in self.ui.rows.iter().filter(|r| ctxrow::level(r) != Some(Level::Red)) {
            first_red(row);
        }
        for row in self.ui.rows.iter().filter(|r| !r.compaction.is_empty()) {
            may_ask(row);
        }
        let quiet = self.ui.panel.is_none() && self.view.is_some() && self.ed.text().is_empty() && self.preedit.is_empty() && !self.active_call_open();
        let in_front = self.selected_row().filter(|r| r.approvals.is_empty() && ctxrow::level(r) == Some(Level::Red)).map(|r| r.session.clone());
        if let Some(id) = in_front.filter(|_| quiet) {
            self.context_question(&id);
        }
    }

    /// The square or the `Ctx` of the status line was pressed: the question comes whatever the figure is.
    pub(crate) fn context_open(&mut self, id: &str) {
        if self.ui.panel.is_some() {
            self.panel_close();
        }
        if id != self.session || self.view.is_none() {
            self.switch_to(id);
        }
        if let Some(row) = self.ui.rows.iter().find(|r| r.session == id) {
            first_red(row); // it is asked now
        }
        self.ask_open(Act::Context);
    }

    pub(crate) fn context_key(&mut self, key: char) {
        self.context_pick(&key.to_ascii_uppercase().to_string());
    }

    /// Dispatches `session.renew` asynchronously on a worker thread, closing the panel immediately and guarding against duplicate submissions.
    fn start_renew(&mut self, ask: &Ask, kind: Option<&str>, agy: bool) {
        self.panel_close();
        if !self.ui.inflight.renew.insert(ask.session.clone()) {
            self.ui.flash = Some("Already renewing this session...".into());
            self.dirty = true;
            return;
        }
        self.ui.flash = Some("Renewing session...".into());
        self.dirty = true;
        let mut req = json!({"op": "session.renew", "session": ask.session, "generation": ask.generation});
        if let Some(k) = kind {
            req["kind"] = json!(k);
        }
        let (session, generation, switch_new) = (ask.session.clone(), ask.generation, kind.is_some());
        let _ = self.spawn_host_call(req, RENEW_SECONDS, move |_| super::AsyncJob::SessionRenew { session, generation, agy, switch_new });
    }

    /// Handles the asynchronous `session.renew` reply from the host.
    pub(crate) fn on_session_renew_done(&mut self, session: String, generation: i64, agy: bool, switch_new: bool, reply: serde_json::Value) {
        self.ui.inflight.renew.remove(&session);
        self.send("{\"op\":\"status\"}");
        if reply["error"].as_str() == Some("folder_missing") {
            let mode = if switch_new { super::super::migrate_ui::MigrateMode::Auto } else { super::super::migrate_ui::MigrateMode::Renew };
            self.ui.flash = Some(if self.open_session_move_for(&session, mode, true) {
                if switch_new {
                    "That folder is gone - move the session to an existing folder first.".into()
                } else {
                    "That folder is gone - choose a new folder to continue this session.".into()
                }
            } else {
                "Not done: that folder is gone. Use Move to folder... after restoring or picking a folder.".into()
            });
            self.dirty = true;
            return;
        }
        if switch_new {
            if let Some(new) = reply["session"].as_str().filter(|_| reply["ok"] == json!(1)) {
                self.show(new, None);
            }
            self.ui.flash = Some(match reply["error"].as_str() {
                None if reply["ok"] == json!(1) => "The conversation goes on here, in a new session.".into(),
                Some("no_conversation_yet") => "Not done: nothing was said in this session yet.".into(),
                Some("read_only") => "Not done: another program drives this conversation.".into(),
                code => format!("Not done: {}. This session is as it was.", lico_gui_primitives::words::clause(code.unwrap_or("host_unreachable"))),
            });
        } else {
            let shorter = agy && reply["generation"] == json!(generation); // (the program is the same)
            self.ui.flash = Some(match reply["error"].as_str() {
                None if reply["late"] == json!(true) && shorter => "The conversation is not short yet. The session goes on, and the hand-over is kept for it.".into(),
                None if reply["late"] == json!(true) => "The program has not said yet that its conversation is empty. The session goes on, and the hand-over is kept for it.".into(),
                None if reply["ok"] == json!(1) && shorter => "The session goes on in a short context.".into(),
                Some("not_shortened") => "Not done: the context could not be shortened. The session goes on as it was.".into(),
                None if reply["ok"] == json!(1) => "The session goes on in an empty context.".into(),
                Some("no_conversation_yet") => "Not done: nothing was said in this session yet.".into(),
                Some("read_only") => "Not done: another program drives this conversation.".into(),
                code => format!("Not done: {}. If the session is closed, Ctrl+R brings it back.", lico_gui_primitives::words::clause(code.unwrap_or("host_unreachable"))),
            });
        }
        self.dirty = true;
    }

    pub(crate) fn context_pick(&mut self, key: &str) {
        let Some(ask) = self.context_asked().cloned() else { return };
        let row = self.ui.rows.iter().find(|r| r.session == ask.session);
        let offered = row.is_some_and(|row| question(row, 0).1.iter().any(|c| c.key == key));
        let used = row.and_then(|r| r.fill).map_or(0, |f| f.0);
        let working = row.is_some_and(|r| r.holds_a_turn());
        let agy = row.is_some_and(|r| r.provider == "agy");
        match key {
            COMPACT if offered => {
                self.panel_close();
                COMPACTING.lock().unwrap().insert(ask.session.clone(), used);
                EPISODES.lock().unwrap().get_or_insert_with(Episodes::default).forget(&ask.session); // asked again if it is over the limit all the same afterwards
                self.send_input(&ask.session, ask.generation, "/compact".into(), false);
                self.ui.flash = Some(if working { "It is compacted when this turn ends, and goes on by itself.".into() } else { "Compacting: the session goes on when it is done.".into() });
            }
            RENEW if offered => self.start_renew(&ask, None, agy),
            _ if offered && NUMBERS.contains(&key) => {
                let provider = row.map(|r| r.provider.clone()).unwrap_or_default();
                let chosen = others(&provider).find(|o| o.0 == key);
                match chosen {
                    Some((_, "local", _)) => self.form_go_on_local((ask.session, ask.generation)), // which server and which model: the steps of a new session ask it
                    Some((_, kind, _)) => self.start_renew(&ask, Some(kind), false),
                    None => {}
                }
            }
            EXIT if offered => {
                self.panel_close();
                let keep = (!ask.worktree_repo.is_empty()).then_some("keep");
                self.ui.flash = Some(match self.ask_do(&Ask { act: Act::CloseTab, ..ask }, "", keep, false) {
                    Ok(done) => done,
                    Err((_, text)) => format!("Not done: {text}."),
                });
            }
            LATER => self.panel_close(),
            _ => {}
        }
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/ctxask_tests.rs"]
mod tests;

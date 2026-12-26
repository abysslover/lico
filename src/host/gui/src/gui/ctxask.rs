//! The question of a conversation that is over the person's limit (M31-P07v; the owner's words of 2026-12-26, `doc/runbooks/session_exit_and_restart.md`). It is about the context, never about memory: a
//! session that uses much memory does so for its work. It comes once for each time a conversation goes over, when the session is opened or is the one in front, and again whenever the person clicks the
//! square or the `Ctx` of the status line. Over the conversation, which stays in sight: compact and go on, end and go on in an empty context, end, or nothing now.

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
const RENEW_SECONDS: u64 = 40;

/// One choice: its key, its words, what it means, and whether it is the one to take.
#[derive(Debug, PartialEq)]
pub(crate) struct Choice {
    pub key: &'static str,
    pub label: &'static str,
    pub means: String,
    pub best: bool,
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
    let runs = match row.background {
        0 if row.provider == "claude" => String::new(),
        0 => " What it runs in the background ends with it.".to_string(), // the program does not say whether there is any
        1 => " 1 background task ends with it.".to_string(),
        n => format!(" {n} background tasks end with it."),
    };
    let cut = if working { " The answer that is being written is cut" } else { "" };
    let keeps = working || row.background > 0;
    let mut choices = Vec::new();
    if matches!(row.provider.as_str(), "claude" | "codex" | "agy") {
        let when = if working { "When the answer that is being written is done, the" } else { "The" };
        if row.compaction.is_empty() { choices.push(Choice { key: COMPACT, label: "Compact", means: format!("{when} conversation is shortened to its gist and goes on. Background tasks, sub-agents and waits keep running."), best: keeps }); }
        let taken_up = if cut.is_empty() { String::new() } else { format!("{cut} and taken up again.") };
        choices.push(Choice { key: RENEW, label: "Exit and Continue", means: format!("The program starts again with an empty context and is told the last turns. Same name, folder and model.{runs}{taken_up}"), best: !keeps });
    }
    if row.bot.is_empty() {
        let ends = if cut.is_empty() { String::new() } else { format!("{cut}.") };
        choices.push(Choice { key: EXIT, label: "Exit", means: format!("The session ends. Its conversation stays in Chats, where a click opens it again.{runs}{ends}"), best: false }); // (a pinned Bot always lives)
    }
    choices.push(Choice { key: LATER, label: "Not now", means: "Nothing changes. A click on the square asks again.".into(), best: false });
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
        let asks = self.ui.rows.iter().find(|r| r.session == id).is_some_and(|row| may_ask(row) && first_red(row));
        if asks {
            self.ask_open(Act::Context);
            self.dirty = true; // it may come with a status, where nothing else asks for a new picture
        }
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

    pub(crate) fn context_pick(&mut self, key: &str) {
        let Some(ask) = self.context_asked().cloned() else { return };
        let row = self.ui.rows.iter().find(|r| r.session == ask.session);
        let offered = row.is_some_and(|row| question(row, 0).1.iter().any(|c| c.key == key));
        let used = row.and_then(|r| r.fill).map_or(0, |f| f.0);
        let working = row.is_some_and(|r| r.holds_a_turn());
        match key {
            COMPACT if offered => {
                self.panel_close();
                COMPACTING.lock().unwrap().insert(ask.session.clone(), used);
                EPISODES.lock().unwrap().get_or_insert_with(Episodes::default).forget(&ask.session); // asked again if it is over the limit all the same afterwards
                self.send_input(&ask.session, ask.generation, "/compact".into(), false);
                self.ui.flash = Some(if working { "It is compacted when this turn ends, and goes on by itself.".into() } else { "Compacting: the session goes on when it is done.".into() });
            }
            RENEW if offered => {
                let reply = self.host_call_within(json!({"op": "session.renew", "session": ask.session, "generation": ask.generation}), RENEW_SECONDS);
                self.panel_close();
                self.ui.flash = Some(match reply["error"].as_str() {
                    None if reply["ok"] == json!(1) => "The session goes on in an empty context.".into(),
                    Some("no_conversation_yet") => "Not done: nothing was said in this session yet.".into(),
                    Some("read_only") => "Not done: another program drives this conversation.".into(),
                    code => format!("Not done: {}. If the session is closed, Ctrl+R brings it back.", lico_gui_primitives::words::clause(code.unwrap_or("host_unreachable"))),
                });
                self.send("{\"op\":\"status\"}");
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
#[path = "ctxask_tests.rs"]
mod tests;

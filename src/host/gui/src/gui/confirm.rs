//! Renaming, closing and deleting the session that is open. Each is a small panel on the machinery of the sign-in and of the new-session form
//! (one panel at a time; the draft is set aside and given back), so the input line is the one text field here too: it carries the new name.
//! Closing a session that is working and deleting any session ask first, and nothing is done until the person says yes. Every action is a
//! menu entry, a shortcut (F2, Ctrl+Shift+W, Ctrl+Delete) and a command of the command line; the host does the work and the window asks it.

use std::time::Duration;

use serde_json::json;
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::menu::Cmd;
use super::super::App;
use super::{Panel, Step};

const DOUBLE_CLICK: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Rename,
    Close,
    CloseTab,
    Delete,
    /// The question of a conversation that is over the person's limit (`ctxask.rs`).
    Context,
    /// The name of a new folder, asked on the input line by the Directories menu (`M24-P10a`); `Ask::cwd` is the folder it is made in.
    NewFolder,
    /// The new name of a row of the Directories list, asked on the input line (`M24-P10b`); `Ask::cwd` is the folder the list shows and `Ask::title` the old name.
    RenameEntry,
    /// The question before a row of the Directories list is removed (`M24-P10b`); the same fields, and `Ask::detail` says what it is.
    DeleteEntry,
    /// Confirmation before stopping a working session and archiving its conversation; `Ask::detail` holds the provider, `Ask::session` holds the provider conversation id, and `Ask::title` holds the display title.
    Archive,
}

/// The session an action is about, as the window knew it when the action was asked for. The host checks the generation again.
#[derive(Clone)]
pub struct Ask {
    pub act: Act,
    pub session: String,
    pub generation: i64,
    pub title: String,
    pub working: bool,
    pub cwd: String, // the folder the person chose; empty for a scratch workspace
    pub worktree_branch: String,
    pub worktree_repo: String,
    pub worktree_exists: bool,
    pub dirty_confirm: bool,
    /// For `DeleteEntry`: what the row is (a folder with its items, a file with its size, a link), worked out once when the question was asked. For `Delete`: the
    /// computer that keeps the conversation (a Local LLM chat whose work is done on another computer), empty when this computer keeps it.
    pub detail: String,
}

/// The line after a deletion. A conversation kept on another computer that could not be asked stays there, and the host says so (`kept_there`).
fn deleted(reply: &serde_json::Value) -> String {
    let there = &reply["kept_there"];
    match (there["ssh_host"].as_str(), there["error"].as_str()) {
        (Some(host), Some("ssh_unreachable")) => format!("Session deleted here. Its conversation stays on {host}: that computer did not answer."),
        (Some(host), code) => format!("Session deleted here. Its conversation stays on {host}: {}.", lico_gui_primitives::words::clause(code.unwrap_or("remote_timeout"))),
        _ => "Session deleted.".into(),
    }
}

fn why(error: &str) -> String {
    match error {
        "stale_generation" => "the session has changed since it was shown; try again".into(),
        "no_conversation_yet" => "this session has no conversation to come back to yet".into(),
        "session_exited" => "the session has ended".into(),
        "record_held" => "another Lico has this conversation open right now; close it there, or try again in a minute".into(),
        "unknown_session" => "the host does not know it any more".into(),
        "host_unreachable" | "host_timeout" => "the host did not answer".into(),
        other => lico_gui_primitives::words::clause(other),
    }
}

impl App {
    /// Why an action cannot be asked for now (the menu greys it with this), if it cannot.
    pub(crate) fn ask_reason(&self, act: Act) -> Option<&'static str> {
        match (act, self.selected_row().map(|r| r.state.as_str())) {
            (_, None) => Some("no session is open"),
            (Act::Close, Some("running")) | (Act::CloseTab | Act::Rename | Act::Delete | Act::NewFolder | Act::RenameEntry | Act::DeleteEntry | Act::Archive, _) => None,
            (Act::Close, Some("disconnected")) => Some("the session is already closed"),
            (Act::Close, Some(_)) => Some("the session has ended"),
            (Act::Context, Some("exited")) => Some("the session has ended"),
            (Act::Context, Some(_)) => None,
        }
    }

    /// F2, Ctrl+Shift+W and Ctrl+Delete while no panel is open; true when the key was taken.
    pub(crate) fn lifecycle_key(&mut self, event: &KeyEvent) -> bool {
        let (ctrl, shift, alt) = (self.ui.mods.control_key(), self.ui.mods.shift_key(), self.ui.mods.alt_key());
        let act = match &event.logical_key {
            Key::Named(NamedKey::F2) if !ctrl && !alt => Act::Rename,
            Key::Named(NamedKey::Delete) if ctrl && !alt => Act::Delete,
            _ if ctrl && shift && !alt && crate::gui::key_letter(event) == Some('w') => Act::Close,
            _ => return false,
        };
        if !event.repeat {
            self.ask_open(act);
        }
        true
    }

    /// Whether a press on `id` follows the last one on it so soon that the two are a double click.
    pub(crate) fn clicked_again(&self, id: &str) -> bool {
        matches!(&self.ui.clicked, Some((at, last)) if last == id && at.elapsed() < DOUBLE_CLICK)
    }

    /// A click on a row of the list: closes any open panel (giving back any parked draft first), opens the session,
    /// and on a second click soon after (when no panel was just closed) asks for its new name.
    pub(crate) fn row_click(&mut self, id: String) {
        let closed_panel = self.ui.panel.is_some();
        if closed_panel {
            self.panel_close();
        }
        if id != self.session || self.active_call_open() || self.view.is_none() {
            self.switch_to(&id);
        }
        if closed_panel {
            self.ui.clicked = Some((std::time::Instant::now(), id));
            return;
        }
        let double = self.clicked_again(&id);
        self.ui.clicked = if double { None } else { Some((std::time::Instant::now(), id.clone())) };
        if double {
            self.run_cmd(Cmd::Rename);
        } else {
            self.context_question(&id);
        }
    }

    /// Close button (`×`) on a session tab, or `/exit` (`/quit`): dismisses the tab cleanly (stopping any idle process and keeping
    /// resumable conversations in `Chats`, or purging a blank 0-turn tab).
    pub(crate) fn close_tab_by_id(&mut self, id: String) {
        if self.ui.panel.is_some() {
            self.panel_close();
        }
        if id != self.session || self.active_call_open() || self.view.is_none() {
            self.switch_to(&id);
        }
        self.ask_open(Act::CloseTab);
    }

    /// Start an action on the open session: a name is asked for, a delete and the stopping of a working turn are asked about, and closing
    /// an idle session is done at once (nothing is lost: the conversation stays and resumes).
    pub(crate) fn ask_open(&mut self, act: Act) {
        if let Some(reason) = self.ask_reason(act) {
            self.ui.flash = Some(format!("{act:?} session: {reason}"));
            self.dirty = true;
            return;
        }
        let Some(row) = self.selected_row() else { return };
        let ask = Ask {
            act,
            session: row.session.clone(),
            generation: row.generation,
            title: row.title(40).trim_end().to_string(),
            working: row.holds_a_turn(),
            cwd: row.cwd.clone(),
            worktree_branch: row.worktree_branch.clone(),
            worktree_repo: row.worktree_repo.clone(),
            worktree_exists: row.worktree_exists && act != Act::Context, // the question has one answer: the worktree is kept
            dirty_confirm: false,
            detail: match act {
                Act::Delete if row.provider == "local" => row.ssh_host.clone(), // its record is in the home of that computer, for every Lico that opened it
                _ => String::new(),
            },
        };
        if matches!(act, Act::Close | Act::CloseTab) && !ask.working && !ask.worktree_exists {
            let prefix = if act == Act::CloseTab { "Close tab" } else { "Close session" };
            return match self.ask_do(&ask, "", None, false) {
                Ok(done) => self.ui.flash = Some(done),
                Err((_, text)) => self.ui.flash = Some(format!("{prefix}: {text}")),
            };
        }
        let name = row.name.clone();
        self.panel_open(if act == Act::Rename { Step::Rename } else { Step::Confirm });
        if let Some(p) = self.ui.panel.as_mut() {
            p.ask = Some(ask);
        }
        if act == Act::Rename {
            self.ed.put(&name);
        }
    }

    /// Opens confirmation before stopping a running turn and archiving its conversation (`session.archive` with `force: true`).
    pub(crate) fn archive_confirm_open(&mut self, provider: String, conversation: String, title: String) {
        let label = if title.trim().is_empty() { conversation.clone() } else { title.trim().to_string() };
        let ask = Ask {
            act: Act::Archive,
            session: conversation,
            generation: 0,
            title: label,
            working: true,
            cwd: String::new(),
            worktree_branch: String::new(),
            worktree_repo: String::new(),
            worktree_exists: false,
            dirty_confirm: false,
            detail: provider,
        };
        self.panel_open(Step::Confirm);
        if let Some(p) = self.ui.panel.as_mut() {
            p.ask = Some(ask);
        }
    }

    /// The host does it; the window follows: a deleted session leaves the list, the screen and the draft box, a closed one stays.
    pub(super) fn ask_do(&mut self, ask: &Ask, name: &str, worktree: Option<&str>, force_dirty: bool) -> Result<String, (String, String)> {
        let mut request = match ask.act {
            Act::Rename => json!({"op": "session.rename", "session": ask.session, "name": name}),
            Act::Close => json!({"op": "session.close", "session": ask.session, "generation": ask.generation}),
            Act::CloseTab => json!({"op": "session.close", "session": ask.session, "generation": ask.generation, "hide_tab": true}),
            Act::Delete => json!({"op": "session.purge", "session": ask.session, "generation": ask.generation}),
            Act::Context => return Err((String::new(), "the question has its own answers".into())),
            Act::NewFolder | Act::RenameEntry => return Err((String::new(), "a folder or a file is changed by the window, not by the host".into())),
            Act::DeleteEntry => return self.delete_entry_do(ask),
            Act::Archive => json!({"op": "session.archive", "provider": ask.detail, "provider_session": ask.session, "archived": true, "force": true}),
        };
        if let Some(policy) = worktree {
            request["worktree"] = json!(policy);
            if force_dirty {
                request["force_dirty"] = json!(true);
            }
        }
        let mut reply = self.host_call(request);
        let mut purged_empty = false;
        if ask.act == Act::CloseTab
            && reply["ok"] != json!(1)
            && matches!(reply["error"].as_str(), Some("no_conversation_yet" | "session_exited"))
        {
            let mut purge_req = json!({"op": "session.purge", "session": ask.session, "generation": ask.generation});
            if let Some(policy) = worktree {
                purge_req["worktree"] = json!(policy);
                if force_dirty {
                    purge_req["force_dirty"] = json!(true);
                }
            }
            reply = self.host_call(purge_req);
            purged_empty = true;
        }
        if reply["ok"] != json!(1) {
            let code = reply["error"].as_str().unwrap_or("unknown").to_string();
            let text = why(&code);
            return Err((code, text));
        }
        if ask.act == Act::Delete {
            self.session_gone(&ask.session);
            self.chats_forget(&ask.session, !ask.detail.is_empty() && reply.get("kept_there").is_none());
        } else if ask.act == Act::CloseTab {
            self.dismiss_tab_after(&ask.session, purged_empty);
        } else if ask.act == Act::Archive && self.ui.sidebar.tab == 1 {
            self.chats_start_fetch(self.ui.sidebar.chats.page, false);
        }
        self.send("{\"op\":\"status\"}");
        Ok(match (ask.act, worktree) {
            (Act::Rename, _) if name.is_empty() => "The name is taken away.".into(),
            (Act::Rename, _) => "Renamed.".into(),
            (Act::Close, Some("remove")) => "Session closed and worktree removed (branch kept). Ctrl+R brings the session back.".into(),
            (Act::Close, Some("keep")) => "Session closed (worktree kept). Ctrl+R brings it back.".into(),
            (Act::Close, _) => "Session closed. Ctrl+R brings it back.".into(),
            (Act::CloseTab, _) if purged_empty => "Tab closed.".into(),
            (Act::CloseTab, Some("remove")) => "Tab closed and worktree removed (branch kept). Conversation stays in Chats.".into(),
            (Act::CloseTab, Some("keep")) => "Tab closed (worktree kept). Conversation stays in Chats.".into(),
            (Act::CloseTab, _) => "Tab closed. Conversation stays in Chats.".into(),
            (Act::Delete, Some("remove")) => "Session deleted and worktree removed (branch kept).".into(),
            (Act::Context, _) => String::new(),
            (Act::NewFolder | Act::RenameEntry | Act::DeleteEntry, _) => String::new(),
            (Act::Archive, _) => "Archived: a click opens it to be read, and nothing is started.".into(),
            (Act::Delete, Some("keep")) => "Session deleted (worktree kept).".into(),
            (Act::Delete, _) => deleted(&reply),
        })
    }

    fn dismiss_tab_after(&mut self, id: &str, purged: bool) {
        let pos = self.ui.numbered.iter().position(|n| n == id);
        let remaining: Vec<String> = self.ui.numbered.iter().filter(|n| n.as_str() != id).cloned().collect();
        let next_tab = pos.and_then(|i| remaining.get(i).or_else(|| remaining.last()).cloned());
        if purged {
            self.panel_close();
            self.ed.forget(id);
            self.pending_inputs.retain(|_, (session, _)| session != id);
            self.meta.retain(|m| m.id != id);
            self.ui.rows.retain(|r| r.session != id);
            self.ui.numbered.retain(|n| n != id);
        } else {
            self.panel_close();
            if let Some(row) = self.ui.rows.iter_mut().find(|r| r.session == id) {
                row.tab_closed = true;
                row.state = "disconnected".into();
                row.activity.clear();
                row.busy_since = 0;
            }
            if self.tabs_shown() {
                self.ui.numbered.retain(|n| n != id);
            }
        }
        if self.session == id {
            if self.tabs_shown() {
                if let Some(next) = next_tab {
                    self.switch_to(&next);
                } else {
                    self.go_start();
                }
            } else {
                self.go_start();
            }
        }
        self.refresh_list();
        self.chats_sync_if_open(true); // an open Chats list shows the closed conversation at once, at the place its last word gives it
    }

    /// The host deleted a session: the screen leaves it if it was shown, and the list, the draft box and the bookkeeping of the window forget it.
    fn session_gone(&mut self, id: &str) {
        self.panel_close(); // the draft of the open session comes back to the box, and goes with the session below
        if self.session == id {
            self.go_start();
        }
        self.ed.forget(id);
        self.pending_inputs.retain(|_, (session, _)| session != id); // a late refusal must not make a draft for it again
        self.meta.retain(|m| m.id != id);
        self.ui.rows.retain(|r| r.session != id);
        self.ui.numbered.retain(|n| n != id);
    }

    /// The Chats tab after a deletion, with no new list asked for: the card of a conversation that is removed on its computer goes, and any other card of the
    /// session names no tab any more (the conversation that stays there, or the one a program keeps in its own files, can be opened again).
    pub(super) fn chats_forget(&mut self, id: &str, removed_there: bool) {
        let chats = &mut self.ui.sidebar.chats;
        let before = chats.items.len();
        chats.items.retain(|it| !removed_there || it.open_session.as_deref() != Some(id));
        chats.total = chats.total.saturating_sub(before - chats.items.len());
        chats.gone.push(id.to_string());
        let mut items = std::mem::take(&mut chats.items);
        chats.leave_the_gone(&mut items);
        chats.items = items;
        self.dirty = true;
    }

    /// Starts an asynchronous `session.purge` call (12 s timeout so remote SSH and worktree purges never freeze the UI or time out at 2 s).
    fn start_delete(&mut self, ask: Ask, worktree: Option<&'static str>, force_dirty: bool) {
        if !self.ui.inflight.purge.insert(ask.session.clone()) {
            return;
        }
        let mut request = json!({"op": "session.purge", "session": ask.session, "generation": ask.generation});
        if let Some(policy) = worktree {
            request["worktree"] = json!(policy);
            if force_dirty {
                request["force_dirty"] = json!(true);
            }
        }
        if self.ui.proxy.is_some() {
            self.notice("Deleting session...".into());
            self.dirty = true;
        }
        let _ = self.spawn_host_call(request, 12, move |_| super::super::jobs::AsyncJob::SessionPurge { ask, worktree });
    }

    /// Completion handler for asynchronous `session.purge` initiated from the Delete confirmation panel.
    pub(crate) fn on_session_purge_done(&mut self, ask: Ask, worktree: Option<&'static str>, reply: serde_json::Value) {
        self.ui.inflight.purge.remove(&ask.session);
        if reply["ok"] != json!(1) {
            let code = reply["error"].as_str().unwrap_or("unknown");
            if code == "worktree_dirty" {
                if let Some(p) = self.ui.panel.as_mut() {
                    if let Some(a) = p.ask.as_mut() {
                        a.dirty_confirm = true;
                    }
                    p.notice.clear();
                }
            } else {
                self.notice(format!("Not done: {}.", why(code)));
            }
            self.dirty = true;
            return;
        }
        self.session_gone(&ask.session);
        self.chats_forget(&ask.session, !ask.detail.is_empty() && reply.get("kept_there").is_none());
        self.send("{\"op\":\"status\"}");
        self.files_ask_end(None);
        self.ui.flash = Some(match worktree {
            Some("remove") => "Session deleted and worktree removed (branch kept).".into(),
            Some("keep") => "Session deleted (worktree kept).".into(),
            _ => deleted(&reply),
        });
        self.dirty = true;
    }

    /// Y in the confirmation: do what was asked.
    fn confirm_yes(&mut self) {
        let Some(ask) = self.ui.panel.as_ref().and_then(|p| p.ask.clone()) else { return };
        if ask.act == Act::Delete {
            return self.start_delete(ask, None, false);
        }
        match self.ask_do(&ask, "", None, false) {
            Ok(done) => {
                self.files_ask_end(None);
                self.ui.flash = Some(done);
            }
            Err((_, text)) => self.notice(format!("Not done: {text}.")),
        }
    }

    fn confirm_worktree(&mut self, policy: &'static str, force_dirty: bool) {
        let Some(ask) = self.ui.panel.as_ref().and_then(|p| p.ask.clone()) else { return };
        if ask.act == Act::Delete {
            return self.start_delete(ask, Some(policy), force_dirty);
        }
        match self.ask_do(&ask, "", Some(policy), force_dirty) {
            Ok(done) => {
                self.panel_close();
                self.ui.flash = Some(done);
            }
            Err((code, _)) if code == "worktree_dirty" => {
                if let Some(p) = self.ui.panel.as_mut() {
                    if let Some(a) = p.ask.as_mut() {
                        a.dirty_confirm = true;
                    }
                    p.notice.clear();
                }
                self.dirty = true;
            }
            Err((_, text)) => self.notice(format!("Not done: {text}.")),
        }
    }

    /// Enter on the name line: the host keeps the name (an empty one takes it away).
    pub(crate) fn rename_submit(&mut self, text: &str) {
        let Some(ask) = self.ui.panel.as_ref().and_then(|p| p.ask.clone()) else { return };
        if ask.act == Act::NewFolder {
            return self.new_folder_submit(&ask, text);
        }
        if ask.act == Act::RenameEntry {
            return self.rename_entry_submit(&ask, text);
        }
        let outcome = if lico_host::wire::valid_name(text) {
            self.ask_do(&ask, text, None, false).map_err(|(_, t)| t)
        } else if lico_host::wire::shows_nothing(text.trim()) {
            Err("the name shows nothing (only characters that are not drawn)".to_string())
        } else {
            Err(format!("a name has at most {} characters and no line break", lico_host::wire::MAX_NAME))
        };
        match outcome {
            Ok(done) => {
                self.panel_close();
                self.ui.flash = Some(done);
            }
            Err(why) => {
                self.ed.put(text); // what was typed stays to be corrected
                self.notice(format!("Not renamed: {why}."));
            }
        }
    }

    fn notice(&mut self, text: String) {
        if let Some(p) = self.ui.panel.as_mut() {
            p.notice = text;
        }
    }

    /// Y (or K/R/D on a worktree session) does it, N keeps the session as it is; any other key does nothing.
    pub(crate) fn confirm_key(&mut self, key: char) {
        if self.context_asked().is_some() {
            return self.context_key(key);
        }
        let Some((wt, dirty)) = self.ui.panel.as_ref().and_then(|p| p.ask.as_ref().map(|a| (a.worktree_exists, a.dirty_confirm))) else {
            return;
        };
        match (wt, dirty, key) {
            (false, _, 'y') => self.confirm_yes(),
            (true, false, 'k') | (true, true, 'k') => self.confirm_worktree("keep", false),
            (true, false, 'r') => self.confirm_worktree("remove", false),
            (true, true, 'd') => self.confirm_worktree("remove", true),
            (_, _, 'n') => self.files_ask_end(None),
            _ => {}
        }
    }

    /// A click on an action line of the confirmation; false when the line is none of them.
    pub(crate) fn confirm_click(&mut self, line: usize) -> bool {
        let Some((_, body)) = self.panel_view().filter(|_| self.ui.panel.as_ref().is_some_and(|p| p.step == Step::Confirm)) else { return false };
        let Some((wt, dirty)) = self.ui.panel.as_ref().and_then(|p| p.ask.as_ref().map(|a| (a.worktree_exists, a.dirty_confirm))) else {
            return false;
        };
        match (wt, dirty, body.get(line).and_then(|l| l.chars().next())) {
            (false, _, Some('Y')) => self.confirm_yes(),
            (true, _, Some('K')) => self.confirm_worktree("keep", false),
            (true, false, Some('R')) => self.confirm_worktree("remove", false),
            (true, true, Some('D')) => self.confirm_worktree("remove", true),
            (_, _, Some('N')) => self.files_ask_end(None),
            _ => return false,
        }
        true
    }

    /// The title and lines of the rename line and of the confirmations.
    pub(crate) fn ask_view(&self, p: &Panel) -> (String, Vec<String>) {
        let Some(ask) = p.ask.as_ref() else { return (String::new(), Vec::new()) };
        let named = format!("\"{}\"", ask.title);
        if ask.act == Act::Context {
            let (heading, lines) = self.context_lines(ask);
            return (heading, lines.into_iter().map(|l| l.text).collect());
        }
        if ask.act != Act::Rename && ask.worktree_exists {
            let verb = match ask.act {
                Act::Close => "close session",
                Act::CloseTab => "close tab",
                _ => "delete session",
            };
            if ask.dirty_confirm {
                return (
                    "Uncommitted changes in worktree".into(),
                    vec![
                        format!("The worktree of {named} (branch '{}') has uncommitted or untracked changes.", ask.worktree_branch),
                        format!("Removing it discards uncommitted files in that worktree. Branch '{}' and {} are not touched.", ask.worktree_branch, ask.worktree_repo),
                        String::new(),
                        format!("D  {verb} and remove dirty worktree anyway"),
                        format!("K  {verb} and keep worktree"),
                        "N  cancel".into(),
                    ],
                );
            }
            let heading = if matches!(ask.act, Act::Close | Act::CloseTab) { "Close worktree session" } else { "Delete worktree session" };
            let first = match (ask.act, ask.working) {
                (Act::Close | Act::CloseTab, true) => format!("Stop the work of {named} and close it?"),
                (Act::Close | Act::CloseTab, false) => format!("Close {named}? Its conversation stays; Chats / Ctrl+R brings it back."),
                _ => format!("Delete {named}? This cannot be undone."),
            };
            return (
                heading.into(),
                vec![
                    first,
                    format!("Worktree on branch '{}' (main repository {} is not touched).", ask.worktree_branch, ask.worktree_repo),
                    format!("Removing the worktree deletes only Lico's checkout; branch '{}' stays in git.", ask.worktree_branch),
                    String::new(),
                    format!("K  {verb} and keep worktree"),
                    format!("R  {verb} and remove worktree (branch stays)"),
                    "N  cancel".into(),
                ],
            );
        }
        let folder = if ask.cwd.is_empty() { "Its scratch workspace is removed with it.".to_string() } else { format!("The folder {} is not touched.", ask.cwd) };
        match ask.act {
            Act::Rename => {
                ("Rename".into(), vec![format!("Type the new name of {named}."), "Enter saves, Esc cancels. Empty goes back to the first name.".into(), "At most 60 characters. Other windows and the command line show the name too.".into()])
            }
            Act::Close | Act::CloseTab => ("Close session".into(), vec![format!("Stop the work of {named} and close it?"), "The turn that is running ends and what it has not said yet is lost.".into(), "The session and its conversation stay; Chats / Ctrl+R brings it back.".into(), String::new(), "Y  stop and close".into(), "N  keep it running".into()]),
            Act::Context => (String::new(), Vec::new()), // (answered above)
            Act::NewFolder => crate::gui::dirmenu::new_folder_view(ask),
            Act::RenameEntry => crate::gui::dirmenu::rename_entry_view(ask),
            Act::DeleteEntry => crate::gui::dirmenu::delete_entry_view(ask),
            Act::Archive => (
                "Archive session".into(),
                vec![
                    format!("Stop the work of {named} and archive it?"),
                    "The turn that is running ends and what it has not said yet is lost.".into(),
                    "The conversation is archived (read only). Right-click its card in Chats to take it out.".into(),
                    String::new(),
                    "Y  stop and archive".into(),
                    "N  keep it running".into(),
                ],
            ),
            Act::Delete => {
                let running = if ask.working { "A turn is running: it is stopped first." } else { "Its process, if any, is stopped first." };
                let mut lines = vec![format!("Delete {named}? This cannot be undone.")];
                if ask.detail.is_empty() {
                    lines.push(format!("{running} Its record is removed for good."));
                } else {
                    lines.extend([running.to_string(), format!("Its conversation is kept on {}. It is removed there, for every computer that opened it.", ask.detail)]);
                }
                lines.extend([folder, String::new(), "Y  delete it".into(), "N  keep it".into()]);
                ("Delete session".into(), lines)
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/confirm_tests.rs"]
mod tests;

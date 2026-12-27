//! The strip shows the tabs of one folder (`M29-P19`, the owner's words of 2026-12-22: once the folder is decided, the sessions that belong to it are shown, the browser tabs and
//! the terminals among them, and none of another folder).
//!
//! The folder is the one the left side lists. The host says of every session, of every folder it lists and of every terminal and browser tab which folder that is, in one word
//! (`workspace`: the root of the project for a folder under a repository, the folder itself otherwise, nothing for a session in no folder); the window compares the words and looks at
//! no disk. A tab of another folder is not drawn, with two exceptions. The tab in front stays, so the person never looks at a conversation that has no tab. And a tab of no folder (a
//! Bot of the Bots place, a chat with a local model) is of every folder: it is the tab whose switch slides it into the folder on the left, so it has to be there whatever folder that
//! is, and the left side has no place of its own for it that a person could see. A terminal or a browser tab is of the folder the left side listed when it was opened, whatever
//! folder its shell goes to afterwards. A host that says no such word (an older one that still runs) gets the strip it always had: every tab.
//!
//! What a hidden tab would have told is not lost: when a conversation of another folder waits for the person (an approval, or an answer that has not been read), a small box at the
//! right end of the strip says how many do, and a press on it goes to the first of them, which takes the left side to its folder.
//!
//! The window opens in one folder (`M29-P23`, the owner's words of 2026-12-22: only one folder can be chosen at the start, and a conversation of another one that stays there from
//! before is not understood). The left side comes back at the place it listed last; the conversation that was in front comes back with it when it is of that folder, and otherwise
//! the conversation of that folder that spoke last does, or none when the folder has none. The window waits for the answer of the left side before it puts one in front, so no
//! conversation of another folder is shown for a moment either.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::super::App;
use super::Row;

#[derive(Default)]
pub struct FolderTabs {
    /// The folder the strip was last made for (none: every tab is shown).
    pub seen: Option<String>,
    /// The folder of each terminal, as the host said it.
    pub terminals: HashMap<String, String>,
    /// The conversation that was in front when the window was closed, kept until the left side has said which folder it lists (`M29-P23`).
    pub front_wanted: Option<String>,
}

/// The conversations of other folders that wait for the person: how many, whether one of them asks for an approval, and the first, where a press goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Elsewhere {
    pub count: usize,
    pub asks: bool,
    pub session: String,
}

/// Whether a tab of the folder `of` is drawn while the left side lists the folder `now`. The tab in front always is, and so is a tab of no folder; every tab is when either word is
/// not known.
pub(crate) fn here(now: Option<&str>, of: Option<&str>, front: bool) -> bool {
    front || match (now, of) {
        (Some(now), Some(of)) => of.is_empty() || now == of,
        _ => true,
    }
}

/// The conversation the window opens with while the left side lists the folder `now`: the one that was in front (`wanted`) when it is of that folder or of none, else the one
/// of that folder that spoke last, else none. `tabs` are the open ones: the session, its folder and when it last spoke.
pub(crate) fn front_at_start(now: Option<&str>, wanted: &str, tabs: &[(&str, Option<&str>, u64)]) -> Option<String> {
    if tabs.iter().any(|t| t.0 == wanted && here(now, t.1, false)) {
        return Some(wanted.to_string());
    }
    tabs.iter().filter(|t| now.is_some() && t.1 == now).max_by_key(|t| t.2).map(|t| t.0.to_string())
}

/// What the box of the conversations elsewhere reads: the mark their tabs would carry and how many there are.
pub(crate) fn caption(e: &Elsewhere) -> String {
    format!("{} {}", if e.asks { "!" } else { "\u{2022}" }, e.count)
}

impl App {
    /// The folder the left side lists, as the host named it; unknown (none) until a host that tells folders has listed one.
    pub(crate) fn workspace_of_the_side(&self) -> Option<String> {
        self.ui.sidebar.workspace.clone()
    }

    /// The folder whose tabs the strip shows; none shows every tab (the host tells no folders, or the window has no strip and lists every session).
    pub(crate) fn workspace_now(&self) -> Option<String> {
        self.workspace_of_the_side().filter(|_| self.tabs_shown())
    }

    pub(crate) fn row_is_here(&self, row: &Row, now: Option<&str>) -> bool {
        here(now, row.workspace.as_deref(), row.session == self.session)
    }

    /// The start of the window with a conversation that was in front: true when the left side comes back at a place of its own, so the conversation waits for its answer.
    pub(crate) fn front_waits_for_the_side(&mut self, session: &str) -> bool {
        let waits = self.tabs_shown() && self.sidebar_shown() && !self.ui.sidebar.nav.history.is_empty();
        self.ui.folder_tabs.front_wanted = waits.then(|| session.to_string());
        waits
    }

    /// Before a frame is drawn: once the left side has answered, the conversation of its folder comes to the front (`front_at_start`); the left side stays at its place. A person
    /// who went somewhere meanwhile is left there.
    pub(crate) fn front_follows_the_side(&mut self) {
        let Some(wanted) = self.ui.folder_tabs.front_wanted.clone() else { return };
        if !self.session.is_empty() || self.pending_show.is_some() || self.active_call_open() || self.ui.panel.is_some() {
            self.ui.folder_tabs.front_wanted = None;
            return;
        }
        let side = &self.ui.sidebar;
        if side.loading.is_some() || (side.load_count == 0 && side.error.is_none()) {
            return;
        }
        self.ui.folder_tabs.front_wanted = None;
        let now = self.workspace_now();
        let tabs: Vec<(&str, Option<&str>, u64)> = self.ui.rows.iter().filter(|r| !r.tab_closed).map(|r| (r.session.as_str(), r.workspace.as_deref(), r.last_active_at)).collect();
        if let Some(front) = front_at_start(now.as_deref(), &wanted, &tabs) {
            self.ui.sidebar.nav.suppress_session_sync = true;
            self.switch_to(&front);
            self.ui.sidebar.nav.suppress_session_sync = false;
        }
    }

    /// Before a frame is drawn: when the left side has gone to another folder, the strip is made again for it and starts at its first tab; a tab that was being dragged is let go.
    pub(crate) fn workspace_follow(&mut self) {
        self.front_follows_the_side();
        let now = self.workspace_now();
        if now != self.ui.folder_tabs.seen {
            self.ui.folder_tabs.seen = now;
            self.ui.tab_drag = None;
            self.ui.tab_scroll = 0;
            self.refresh_list();
            self.sync_active_tab_scroll();
        }
    }

    /// The conversations of other folders that wait for the person, when there are any (the approvals first: they hold a program up).
    pub(crate) fn tabs_elsewhere(&self) -> Option<Elsewhere> {
        let now = self.workspace_now()?;
        let away: Vec<&Row> = self.ui.rows.iter().filter(|r| !r.tab_closed && !self.row_is_here(r, Some(&now))).collect();
        let asking: Vec<&&Row> = away.iter().filter(|r| !r.approvals.is_empty()).collect();
        let waiting = if asking.is_empty() { away.iter().filter(|r| self.row_unread(r)).collect() } else { asking };
        waiting.first().map(|first| Elsewhere { count: waiting.len(), asks: !first.approvals.is_empty(), session: first.session.clone() })
    }

    /// An open of a terminal or of a browser tab says the folder of the left side, so the host keeps the tab with that folder.
    pub(crate) fn with_workspace(&self, mut request: Value) -> Value {
        if matches!(request["op"].as_str(), Some("terminal.open" | "browser.open" | "browser.reopen")) {
            if let Some(now) = self.workspace_of_the_side() {
                request["workspace"] = json!(now);
            }
        }
        request
    }

    /// What an answer of the host says of the folders of the terminals: the line of a new terminal, or the lines of a listing.
    pub(crate) fn note_terminal_workspaces(&mut self, reply: &Value) {
        let lines = reply["terminals"].as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(reply));
        for line in lines {
            if let (Some(id), Some(of)) = (line["tab"].as_str(), line["workspace"].as_str()) {
                self.ui.folder_tabs.terminals.insert(id.to_string(), of.to_string());
            }
        }
    }

    /// The terminals the window no longer has are forgotten.
    pub(crate) fn forget_terminal_workspaces(&mut self) {
        let tabs = &self.ui.terminal.tabs;
        self.ui.folder_tabs.terminals.retain(|id, _| tabs.iter().any(|t| &t.id == id));
    }

    pub(crate) fn terminal_is_here(&self, id: &str, front: bool) -> bool {
        here(self.workspace_now().as_deref(), self.ui.folder_tabs.terminals.get(id).map(String::as_str), front)
    }

    /// Whether the tab of a call is drawn (`M33-P11`, the owner's words of 2026-12-27: it followed them into every conversation, and has to be seen only in the sessions it is of): while it is in front
    /// itself, or one of its two sessions is.
    pub(crate) fn call_is_here(&self, id: &str) -> bool {
        if let Some(front) = self.ui.calls.active_call.as_deref() {
            return front == id;
        }
        !self.session.is_empty() && self.calls_of(&self.session).iter().any(|(call, _)| call == id)
    }

    /// What the state of the window says of the folder of the strip and of the conversations elsewhere.
    pub(crate) fn folder_tabs_json(&self, rect: Option<[f32; 4]>) -> Value {
        let elsewhere = self.tabs_elsewhere().map(|e| json!({"count": e.count, "asks": e.asks, "session": e.session, "label": caption(&e), "rect": rect}));
        json!({"workspace": self.workspace_now(), "elsewhere": elsewhere, "front_waits": self.ui.folder_tabs.front_wanted.is_some()})
    }
}

#[cfg(test)]
#[path = "folder_tabs_tests.rs"]
mod tests;

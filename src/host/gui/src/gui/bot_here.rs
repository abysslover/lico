//! `M27-P04`: the work directory the robot and the Dashboard act on, the Bot a directory has, and what the robot does (the owner's words of 2026-12-09: a Bot belongs to its folder; there is one for
//! each folder and never a second; the global Bots live in the global space and are made with no folder current).

use serde_json::json;

use super::super::super::sidebar::paths_match;
use super::super::super::App;

impl App {
    /// The folder the robot and the Dashboard act on: the folder of the open session, else the folder the Directories tab shows. None for a session of the global space (a Bot session of the Bots place,
    /// no folder), for a session or a listing on another machine, and for a listing of the global scope.
    pub(crate) fn project_dir(&self) -> Option<String> {
        if let Some(row) = self.selected_row() {
            if !row.ssh_host.is_empty() {
                return None;
            }
            let dir = if row.worktree_repo.is_empty() { row.cwd.as_str() } else { row.worktree_repo.as_str() };
            return (!dir.is_empty()).then(|| dir.to_string());
        }
        let sidebar = &self.ui.sidebar;
        (!sidebar.global_scope && sidebar.ssh_host.is_none() && !sidebar.cwd.is_empty()).then(|| sidebar.cwd.clone())
    }

    /// The session that is the Bot of `dir`, when the window knows one.
    pub(crate) fn bot_session_of(&self, dir: &str) -> Option<String> {
        self.ui.rows.iter().find(|r| !r.bot.is_empty() && paths_match(&r.cwd, dir)).map(|r| r.session.clone())
    }

    /// The word of the robot, and why the Dashboard is not offered (none when it is): both follow the folder.
    pub(crate) fn bot_and_dashboard_words(&self) -> (String, Option<&'static str>) {
        match self.project_dir() {
            None => ("New global Bot".to_string(), Some("open a session in a folder first")),
            Some(dir) if self.bot_session_of(&dir).is_some() => ("This folder has its Bot".to_string(), None),
            Some(_) => ("Make a Bot for this folder".to_string(), None),
        }
    }

    /// The folder the wizard that is open makes the Bot of (the robot), none for any other wizard.
    pub(super) fn bot_dir(&self) -> Option<String> {
        self.ui.panel.as_ref().and_then(|p| p.form.as_ref()).and_then(|f| f.bot_dir.clone())
    }

    /// The robot: with a folder, its Bot's tab comes forward when the folder has one, else the pictures of the programs open and the Bot of the folder is made (never a second one: the host refuses
    /// it, and this does not offer it). With no folder the robot makes a global Bot.
    pub(crate) fn bot_here(&mut self) {
        let Some(dir) = self.project_dir() else {
            self.form_open_wizard(true);
            return;
        };
        if let Some(session) = self.bot_session_of(&dir) {
            self.panel_close();
            self.show(&session, None);
            self.ui.flash = Some("This folder has its Bot.".into());
            self.dirty = true;
            return;
        }
        self.form_open_at_host(dir.clone(), None);
        self.with_form(|_, f| f.bot_dir = Some(dir));
        self.wizard_begin(false);
    }

    /// The picture of agy in the wizard of a Bot: the Bot of the folder is made with agy at once (agy has no account and no other step).
    pub(super) fn bot_pin_agy(&mut self) {
        let Some(dir) = self.bot_dir() else { return };
        let reply = self.host_call(json!({"op": "bot.pin", "dir": dir, "kind": "agy"}));
        self.finish_form_start(Some(dir), reply);
    }
}

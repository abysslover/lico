//! Background session attention (M02-P06), workspace-grouped session navigation, and persistent text-size scaling (M03-P02).
//!
//! When a session that is not on screen finishes a turn or waits for approval, the session list marks it (`!` for approval, `•` for an unread finished turn;
//! `>> ` input echo does not move `finished_seq` and never marks unread) and the X11 window title appends `[approval]` or `[finished]` after the `Lico ...`
//! prefix. Viewing a session records its `finished_seq` and clears its unread mark.
//!
//! Sessions are grouped either by `(provider, account)` (`"account"`, default) or by workspace repository/folder (`"workspace"`, rolling git worktree
//! sessions up under `worktree_repo` and disambiguating colliding folder basenames as `parent/name`).

use cosmic_text::Metrics;
use serde_json::{json, Value};

use lico_host_fs::host_settings::{DEFAULT_FONT_PX, MAX_FONT_PX, MIN_FONT_PX};
use super::super::{App, FONT_PX};
use super::super::panel::Step;
use super::{memrow, ListItem, Row};

/// How long a click on a notice is opened: a window that was started for it is up by then, and later the person has gone on.
const CLICK_FRESH_MS: u64 = 15_000;

fn workspace_root(row: &Row) -> &str {
    let raw = if !row.worktree_repo.is_empty() { row.worktree_repo.as_str() } else { row.cwd.as_str() };
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() && lico_os::rooted(raw) { "/" } else { trimmed }
}

fn workspace_heading(root: &str, all_roots: &[String]) -> String {
    if root.is_empty() {
        return "workspace / (scratch)".into();
    }
    if root == "/" {
        return "workspace / /".into();
    }
    let base = root.rsplit('/').next().unwrap_or(root);
    let collides = all_roots
        .iter()
        .filter(|other| !other.is_empty() && other.as_str() != "/" && other.as_str() != root)
        .any(|other| other.rsplit('/').next().unwrap_or(other.as_str()) == base);
    if collides {
        let mut parts = root.rsplit('/');
        let leaf = parts.next().unwrap_or(base);
        if let Some(parent) = parts.next().filter(|p| !p.is_empty()) {
            return format!("workspace / {parent}/{leaf}");
        }
    }
    format!("workspace / {base}")
}

impl App {
    pub(crate) fn sync_accounts_value(&mut self, value: &Value) {
        self.native_seen(value);
        let arr = value["accounts"].as_array().into_iter().flatten();
        let mut labels = std::collections::HashMap::new();
        let mut ssh_hosts = std::collections::HashMap::new();
        let mut quotas = std::collections::HashMap::new();
        let mut quota_resets = std::collections::HashMap::new();
        let mut kinds: Vec<String> = Vec::new();
        for a in arr {
            if let Some(kind) = a["provider"].as_str().filter(|k| !kinds.iter().any(|x| x == k)) {
                kinds.push(kind.to_string()); // M22-P04b: which providers have an account (the toolbar's account icon is lit with none)
            }
            if let (Some(id), Some(lbl)) = (a["account"].as_str(), a["label"].as_str()) {
                labels.insert(id.to_string(), super::super::clean(lbl));
                if let Some(h) = a["ssh_host"].as_str().filter(|s| !s.is_empty()) {
                    ssh_hosts.insert(id.to_string(), super::super::clean(h));
                }
                if let Some(q) = super::row::parse_usage_pair(&a["usage"]) {
                    quotas.insert(id.to_string(), q);
                }
                if let Some(qr) = super::row::parse_usage_resets(&a["usage"]) {
                    quota_resets.insert(id.to_string(), qr);
                }
            }
        }
        self.ui.labels = labels;
        self.signin_note_accounts(value["accounts"].as_array().map_or(&[][..], Vec::as_slice));
        self.ui.account_kinds = Some(kinds);
        self.ui.ssh_hosts = ssh_hosts;
        self.ui.quotas = quotas;
        self.ui.quota_resets = quota_resets;
    }

    /// Logical text size in `lico gui` (`12.0..=20.0`, default `14.0`).
    pub(crate) fn font_px(&self) -> f32 {
        if self.ui.font_px == 0 { FONT_PX } else { self.ui.font_px as f32 }
    }

    /// Logical line height (`font_px + 4.0`, so `18.0` at default `14.0` px, and what the person's look adds).
    pub(crate) fn line_h(&self) -> f32 {
        self.font_px() + 4.0 + f32::from(self.ui.look.line_gap)
    }

    /// Approximate logical column advance (`8.5` at `14.0` px, scaled proportionally).
    pub(crate) fn char_w(&self) -> f32 {
        8.5 * (self.font_px() / FONT_PX)
    }

    /// Apply a new logical text size (`12..=20`), re-shaping open buffers and invalidating cached frames when changed.
    pub(crate) fn apply_font_px(&mut self, next: u8) {
        let clamped = if next == 0 { DEFAULT_FONT_PX as u8 } else { next.clamp(MIN_FONT_PX as u8, MAX_FONT_PX as u8) };
        let prev = if self.ui.font_px == 0 { DEFAULT_FONT_PX as u8 } else { self.ui.font_px };
        self.ui.font_px = clamped;
        if clamped != prev {
            self.text_size_changed();
        }
    }

    /// The letters or the lines have another height: everything is shaped again.
    pub(crate) fn text_size_changed(&mut self) {
        self.ui.fonts_gen += 1;
        self.ui.list_sig.clear();
        self.ui.composed = None;
        let s = self.ui.scale.max(1.0);
        let (fp, lh) = (self.font_px() * s, self.line_h() * s);
        if let Some(view) = self.view.as_mut() {
            view.buffer.lines.clear();
            view.buffer.set_metrics(Metrics::new(fp, lh));
        }
        self.dirty = true;
    }

    /// The person clicked a system notice (M31-P07x): the one window the host names (any, when it names none) comes to the front with that session. An older click is not opened: this window was not
    /// there then, or the person has gone on since.
    pub(crate) fn sync_opened(&mut self, status: &Value) {
        let click = &status["opened"];
        let (at, session) = (click["at"].as_u64().unwrap_or(0), click["session"].as_str().unwrap_or_default().to_string());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let mine = click["view"].as_str().is_none_or(|view| view == self.view_id);
        if at <= self.ui.opened_at || now.saturating_sub(at) > CLICK_FRESH_MS || !mine || !self.ui.rows.iter().any(|r| r.session == session) {
            return;
        }
        self.ui.opened_at = at;
        if self.ui.panel.as_ref().is_none_or(|p| p.step != Step::Login) { // (a sign-in that is on its way is not closed: the window only comes to the front)
            self.question_comes_back();
            if self.ui.panel.is_some() {
                self.panel_close();
            }
            if self.session != session {
                self.switch_to(&session);
            }
        }
        if let Some(window) = &self.window {
            window.set_minimized(false);
            window.focus_window();
        }
    }

    /// Host-directed live tab focus (`session.focus`): switches the active session tab (and sidebar workspace via `switch_to`) whenever `status.focus.seq` advances.
    pub(crate) fn sync_focus(&mut self, status: &Value) {
        let focus = &status["focus"];
        let (seq, session) = (focus["seq"].as_u64().unwrap_or(0), focus["session"].as_str().unwrap_or_default().to_string());
        if seq <= self.ui.focus_seq || session.is_empty() || !self.ui.rows.iter().any(|r| r.session == session) {
            return;
        }
        self.ui.focus_seq = seq;
        if self.ui.panel.as_ref().is_none_or(|p| p.step != Step::Login) {
            self.question_comes_back();
            if self.ui.panel.is_some() {
                self.panel_close();
            }
            if self.session != session {
                self.switch_to(&session);
            }
        }
        self.dirty = true;
    }

    /// If the currently focused tab just transitioned externally to `tab_closed && archived` (e.g. archived via CLI), step focus cleanly to an open tab in this workspace (or start screen).
    pub(crate) fn step_off_externally_archived(&mut self) {
        if self.session.is_empty() || !self.tabs_shown() {
            return;
        }
        let now_archived_closed = self.ui.rows.iter().any(|r| r.session == self.session && r.tab_closed && r.held_by == super::row::ARCHIVED);
        if !now_archived_closed {
            return;
        }
        let folder = self.workspace_now();
        let next = self
            .ui
            .rows
            .iter()
            .find(|r| r.session != self.session && !r.tab_closed && r.held_by != super::row::ARCHIVED && self.row_is_here(r, folder.as_deref()))
            .or_else(|| self.ui.rows.iter().find(|r| r.session != self.session && !r.tab_closed && r.held_by != super::row::ARCHIVED))
            .map(|r| r.session.clone());
        match next {
            Some(id) => self.switch_to(&id),
            None => self.go_start(),
        }
    }

    /// Synchronize host `settings` JSON into `UiState`.
    pub(crate) fn sync_settings(&mut self, settings: &Value) {
        self.ui.clipboard_write = settings["clipboard_write"] == json!(true);
        self.ui.agent_talk_asks = settings["agent_talk"] == json!(false);
        self.ui.agent_panes_paused = settings["agent_panes_paused"].as_u64().filter(|left| *left > 0); // a pause: `agent_panes` is false then and the switch is not off for good (`M24-P07`)
        self.ui.agent_panes_off = settings["agent_panes"] == json!(false) && self.ui.agent_panes_paused.is_none();
        self.ui.notifications_off = settings["notifications"] == json!(false);
        self.ui.claude_chrome = settings["claude_chrome"] == json!(true);
        self.ui.claude_ai = settings["claude_ai"] == json!(true);
        self.ui.compacts_instead = settings["goes_on"] == json!(false);
        self.ui.rules_stay_out = settings["global_rules"] == json!(false);
        self.ui.show_hidden = settings["show_hidden"] == json!(true);
        if self.ui.block_fold.set_start_open(settings["fold_answers"] != json!(true)) {
            self.ui.composed = None; // the blocks of the conversation begin the other way round (`M25-P09`)
            self.dirty = true;
        }
        self.sync_theme(settings);
        self.sync_language(settings);
        self.ui.calls.hidden = settings["call_tab"] == json!(false);
        let chat_detail = settings["chat_verbosity"] == json!("detail");
        if chat_detail != self.ui.chat_detail {
            self.ui.chat_detail = chat_detail;
            self.ui.sel = None;
            self.ui.composed = None;
            self.dirty = true;
        }
        let ws = settings["group_by"] == json!("workspace");
        if ws != self.ui.group_by_workspace {
            self.ui.group_by_workspace = ws;
            self.ui.list_sig.clear();
            self.dirty = true;
        }
        if let Some(px) = settings["font_px"].as_i64().filter(|n| (MIN_FONT_PX..=MAX_FONT_PX).contains(n)) {
            self.apply_font_px(px as u8);
        }
        self.ui.saved_cwd = settings["last_cwd"].as_str().unwrap_or("").to_string();
        self.ui.saved_view = settings["last_view"].as_str().unwrap_or("start").to_string();
        self.ui.saved_session = settings["last_session"].as_str().unwrap_or("").to_string();
        self.sync_nav_from_settings(settings);
    }

    /// Persist `last_cwd`, `last_view`, and/or `last_session` to the host (`settings.set`) when running as `lico gui`.
    pub(crate) fn persist_workspace(&mut self, cwd: Option<&str>, view: Option<&str>, session: Option<&str>) {
        let mut req = json!({"op": "settings.set"});
        let mut changed = false;
        if let Some(c) = cwd {
            if c != self.ui.saved_cwd {
                self.ui.saved_cwd = c.to_string();
                req["last_cwd"] = json!(c);
                changed = true;
            }
        }
        if let Some(v) = view {
            let cur = if self.ui.saved_view.is_empty() { "start" } else { self.ui.saved_view.as_str() };
            if v != cur {
                self.ui.saved_view = v.to_string();
                req["last_view"] = json!(v);
                changed = true;
            }
        }
        if let Some(s) = session {
            if s != self.ui.saved_session {
                self.ui.saved_session = s.to_string();
                req["last_session"] = json!(s);
                changed = true;
            }
        }
        if changed && !self.ui.markers && !self.socket.is_empty() {
            let reply = self.host_call_within(req, 2);
            if reply["ok"] == json!(1) {
                self.sync_settings(&reply["settings"]);
            }
        }
    }

    /// The conversation in front is remembered by itself, and then its folder (`M29-P23`): a folder the host does not take loses the folder alone. A folder of another computer
    /// is no folder of this one and is not sent: the host refused it together with the conversation, so a conversation over ssh was never the one a window opened with.
    pub(crate) fn remember_session_view(&mut self, id: &str) {
        self.persist_workspace(None, Some("session"), Some(id));
        let cwd = self.ui.rows.iter().find(|r| r.session == id && r.ssh_host.is_empty()).and_then(|r| {
            if !r.worktree_repo.is_empty() {
                Some(r.worktree_repo.clone())
            } else if !r.cwd.is_empty() {
                Some(r.cwd.clone())
            } else {
                None
            }
        });
        if let Some(cwd) = cwd {
            self.persist_workspace(Some(&cwd), None, None);
        }
    }

    pub(crate) fn remember_start_view(&mut self) {
        self.persist_workspace(None, Some("start"), Some(""));
    }

    pub(crate) fn sync_view_after_panel_close(&mut self) {
        if !self.session.is_empty() {
            let sid = self.session.clone();
            self.remember_session_view(&sid);
        } else {
            self.remember_start_view();
        }
    }

    pub(crate) fn flush_workspace_state(&mut self) {
        self.drafts_keep();
        self.flush_sidebar_nav_state();
        if let Some(cwd) = self
            .ui
            .panel
            .as_ref()
            .filter(|p| p.step == super::super::panel::Step::Files)
            .and_then(|p| p.files.as_ref())
            .filter(|ex| ex.ssh_host.is_none() && !ex.unreachable && ex.loading.is_none())
            .map(|ex| ex.cwd.clone())
            .filter(|c| !c.is_empty())
        {
            self.persist_workspace(Some(&cwd), Some("files"), None);
        } else if !self.session.is_empty() {
            let sid = self.session.clone();
            self.remember_session_view(&sid);
        }
    }

    /// Restore the last working directory or active session once on initial `status` load in `lico gui`.
    pub(crate) fn maybe_restore_workspace(&mut self) {
        if self.ui.restored_once || self.updating {
            return;
        }
        self.ui.restored_once = true;
        if self.ui.markers || self.pending_show.is_some() || !self.session.is_empty() || self.active_call_open() || self.ui.panel.is_some() {
            return;
        }
        match self.ui.saved_view.as_str() {
            "files" if !self.ui.saved_cwd.is_empty() => {
                let dir = self.ui.saved_cwd.clone();
                self.files_open_at(&dir);
            }
            "session" => {
                let sid = self.ui.saved_session.clone();
                if !sid.is_empty() && self.ui.rows.iter().any(|r| r.session == sid && (!self.tabs_shown() || !r.tab_closed)) {
                    if !self.front_waits_for_the_side(&sid) { // M29-P23: a left side that comes back at its own place decides which conversation is in front
                        self.switch_to(&sid);
                    }
                } else if !self.ui.saved_cwd.is_empty() && !self.sidebar_shown() {
                    let dir = self.ui.saved_cwd.clone();
                    self.files_open_at(&dir);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn workspace_state_json(&self) -> Value {
        json!({
            "last_cwd": if self.ui.saved_cwd.is_empty() { Value::Null } else { json!(self.ui.saved_cwd) },
            "last_view": if self.ui.saved_view.is_empty() { "start" } else { self.ui.saved_view.as_str() },
            "last_session": if self.ui.saved_session.is_empty() { Value::Null } else { json!(self.ui.saved_session) },
        })
    }

    /// Toggle persistent session-list grouping (`account` <-> `workspace`).
    pub(crate) fn toggle_group_by(&mut self) {
        let next = if self.ui.group_by_workspace { "account" } else { "workspace" };
        let reply = self.host_call(json!({"op": "settings.set", "group_by": next}));
        if reply["ok"] == json!(1) {
            self.sync_settings(&reply["settings"]);
            self.refresh_list();
            self.send("{\"op\":\"status\"}");
            self.ui.flash = Some(format!("Session list grouped by {}.", if self.ui.group_by_workspace { "workspace" } else { "account" }));
        } else {
            self.ui.flash = Some("Could not change session grouping.".into());
        }
        self.dirty = true;
    }

    /// Step or reset persistent text size (`delta == 0` resets to `14` px).
    pub(crate) fn step_font_px(&mut self, delta: i64) {
        let cur = self.font_px() as i64;
        let target = if delta == 0 { DEFAULT_FONT_PX } else { (cur + delta).clamp(MIN_FONT_PX, MAX_FONT_PX) };
        if target == cur {
            self.ui.flash = Some(format!("Text size is already {cur} px."));
            self.dirty = true;
            return;
        }
        let reply = self.host_call(json!({"op": "settings.set", "font_px": target}));
        if reply["ok"] == json!(1) {
            self.sync_settings(&reply["settings"]);
            self.send("{\"op\":\"status\"}");
            self.ui.flash = Some(format!("Text size: {} px.", self.font_px() as i64));
        } else {
            self.ui.flash = Some("Could not change text size.".into());
        }
        self.dirty = true;
    }

    /// True when `row` is not the open session and has finished a turn newer than the last one seen while viewing `row`.
    pub(crate) fn row_unread(&self, row: &Row) -> bool {
        row.session != self.session
            && row.finished_seq.is_some_and(|f| f > self.ui.seen_finished.get(&row.session).copied().unwrap_or(-1))
    }

    /// The product window title (`Lico <ver> (commit <sha>)`), with `[approval]` or `[finished]` when background sessions need attention.
    pub(crate) fn desired_window_title(&self) -> String {
        if self.ui.markers || !self.ui.enabled {
            return "Lico candidate A".to_string();
        }
        let show_all = !self.tabs_shown();
        let base = lico_host::ident::title();
        if self.ui.rows.iter().any(|r| (show_all || !r.tab_closed) && r.session != self.session && !r.approvals.is_empty()) {
            format!("{base} [approval]")
        } else if self.ui.rows.iter().any(|r| (show_all || !r.tab_closed) && self.row_unread(r)) {
            format!("{base} [finished]")
        } else {
            base
        }
    }

    pub(crate) fn sync_window_title(&mut self) {
        let next = self.desired_window_title();
        if next != self.ui.window_title {
            self.ui.window_title = next.clone();
            if let Some(window) = &self.window {
                window.set_title(&next);
            }
        }
    }

    fn push_list_row(&self, row: &Row, number: usize, now: u64, items: &mut Vec<ListItem>) {
        let marker = if row.session == self.session {
            ">"
        } else if !row.approvals.is_empty() {
            "!"
        } else if self.row_unread(row) {
            "\u{2022}"
        } else {
            " "
        };
        let approvals = if row.approvals.is_empty() { String::new() } else { format!(" x{}", row.approvals.len()) };
        let wt = if row.worktree_branch.is_empty() { "" } else { " (wt)" };
        let short = row.title(9);
        let digit = if number <= 9 { number.to_string() } else { " ".to_string() };
        let (state, age) = row.list_parts(now);
        items.push(ListItem::Row(row.session.clone(), format!("{marker}{digit} {short} {state}{approvals}{wt} {age}"), memrow::cell(row)));
    }

    /// The place of the active session changes when a Bot is pinned or a tab before it goes (since M29-P17 not by what a session says), while the offset of the strip is an index that does not.
    /// When its place changed the strip goes back to it if it is now before the offset, and the next draw brings it into view if it is after; a person's own scroll is left alone while the place stays.
    fn keep_the_active_tab_in_view(&mut self, place_before: Option<usize>) {
        let place = self.ui.numbered.iter().position(|id| *id == self.session);
        if place == place_before {
            return;
        }
        if let Some(at) = place {
            self.ui.tab_scroll = self.ui.tab_scroll.min(at);
            self.ui.tab_ensure_visible = true;
        }
    }

    /// The list as the host last said it: group headings and rows with their numbers; the boxes are made when it is drawn (see `draw_ui`).
    pub(crate) fn refresh_list(&mut self) {
        let now = self.clock_now();
        self.ui.seen_finished.retain(|id, _| self.ui.rows.iter().any(|r| &r.session == id));
        for row in &self.ui.rows {
            if row.session == self.session {
                if let Some(f) = row.finished_seq {
                    self.ui.seen_finished.insert(row.session.clone(), f);
                }
            }
        }
        let mut items = Vec::new();
        let place_before = self.ui.numbered.iter().position(|id| *id == self.session);
        self.ui.numbered.clear();
        let show_all = !self.tabs_shown();
        let folder = self.workspace_now(); // M29-P19: the strip holds the tabs of the folder of the left side, and the tab in front
        let shown = |r: &Row, cur: &str| (show_all || !r.tab_closed || r.session == cur) && self.row_is_here(r, folder.as_deref());
        // The place of a tab is fixed (M29-P17, the owner's answer to OD-227): the pinned Bots are the first tabs, the newest pin first (`M25-P37b`), and the others
        // stand in the order of the host's list, which is the order in which they were opened. Nothing that a session says or does moves its tab, and the groups and
        // the lines of the list keep that order too.
        let mut numbered = super::super::bot_switch::pinned_first(self.ui.rows.iter().filter(|r| shown(r, &self.session)));
        // A tab that comes back is the last one (M29-P20, the owner's answer to OD-235). The host puts it there when it hears of it; a dismissed tab that is only looked at (it is in
        // front and the host was told nothing yet) is drawn there already, so that nothing moves when the host hears.
        let (open, back): (Vec<&Row>, Vec<&Row>) = self.ui.rows.iter().filter(|r| shown(r, &self.session) && !numbered.contains(&r.session)).partition(|r| show_all || !r.tab_closed);
        numbered.extend(open.into_iter().chain(back).map(|r| r.session.clone()));
        let number_of = |row: &Row| numbered.iter().position(|id| *id == row.session).map_or(0, |at| at + 1);
        if self.ui.group_by_workspace {
            let mut roots: Vec<String> = Vec::new();
            for row in self.ui.rows.iter().filter(|r| shown(r, &self.session)) {
                let root = workspace_root(row).to_string();
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
            for root in &roots {
                items.push(ListItem::Heading(workspace_heading(root, &roots)));
                for row in self.ui.rows.iter().filter(|r| shown(r, &self.session) && workspace_root(r) == root.as_str()) {
                    self.push_list_row(row, number_of(row), now, &mut items);
                }
            }
        } else {
            let mut groups: Vec<(String, String)> = Vec::new(); // (provider, account)
            for row in self.ui.rows.iter().filter(|r| shown(r, &self.session)) {
                let key = (row.provider.clone(), row.account.clone());
                if !groups.contains(&key) {
                    groups.push(key);
                }
            }
            for (provider, account) in &groups {
                let qtag = self.ui.quotas.get(account).map(|&(w, s)| super::row::format_quota_list_tag(w, s)).unwrap_or_default();
                let named = self.ui.rows.iter().find(|r| &r.provider == provider && &r.account == account).map_or_else(|| self.label_of(account), |r| self.row_label(r));
                items.push(ListItem::Heading(match provider.as_str() {
                    "local" => "Local / this machine".to_string(),
                    "agy" if account.is_empty() => "agy".to_string(), // no account of Lico's: the program signs in by itself (one that runs on an account of agy is headed like the others)
                    _ => format!("{provider} / {named}{qtag}"),
                }));
                for row in self.ui.rows.iter().filter(|r| shown(r, &self.session) && &r.provider == provider && &r.account == account) {
                    self.push_list_row(row, number_of(row), now, &mut items);
                }
            }
        }
        self.ui.numbered = numbered;
        self.keep_the_active_tab_in_view(place_before);
        let away = self.tabs_elsewhere().map(|e| format!("{} {}", super::folder_tabs::caption(&e), e.session)).unwrap_or_default(); // the box of the strip is drawn again when what it says changes (M29-P19)
        let sig: String = items.iter().map(|i| match i { ListItem::Heading(t) => t.clone(), ListItem::Row(_, t, c) => memrow::sig(t, c) }).chain([away]).collect::<Vec<_>>().join("\n");
        if sig != self.ui.list_sig {
            self.ui.list_sig = sig;
            self.dirty = true;
        }
        self.ui.list_items = items;
        let chats = super::super::chatcard::rows_sig(&self.ui.rows, self.clock_now()); // the cards of the Chats tab follow the state and the level of every tab, which the list's own text may not say
        if chats != self.ui.mem.chat_sig {
            self.ui.mem.chat_sig = chats;
            self.dirty = true;
        }
        self.sync_window_title();
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::scroll_oracle::app;
    use super::super::{ListItem, Row};

    fn sample_row(id: &str, name: &str, finished_seq: Option<i64>) -> Row {
        Row {
            session: id.into(),
            provider: "claude".into(),
            account: "a1".into(),
            state: "running".into(),
            activity: "idle".into(),
            name: name.into(),
            finished_seq,
            ..Default::default()
        }
    }

    #[test]
    fn the_local_sessions_are_listed_under_a_heading_of_their_own_not_under_no_account() {
        let mut a = app(1.0, false);
        a.session = "s1".into();
        let mut local = sample_row("s2", "notes", None);
        (local.provider, local.account) = ("local".into(), String::new());
        a.ui.rows = vec![sample_row("s1", "front", None), local];
        a.refresh_list();
        assert!(a.ui.list_sig.contains("Local / this machine"), "{}", a.ui.list_sig);
        assert!(!a.ui.list_sig.contains("local / no account") && !a.ui.list_sig.contains("Local / no account"), "{}", a.ui.list_sig);
        assert!(a.ui.list_sig.contains("claude / "), "the others keep their heading: {}", a.ui.list_sig);
        let mut agy = sample_row("s3", "talk", None);
        (agy.provider, agy.account) = ("agy".into(), String::new());
        a.ui.rows.push(agy);
        a.refresh_list();
        assert!(a.ui.list_sig.contains("agy") && !a.ui.list_sig.contains("agy / "), "agy has a heading of its own, with no account word: {}", a.ui.list_sig);
        let mut on_account = sample_row("s4", "work", None);
        (on_account.provider, on_account.account) = ("agy".into(), "g1".into());
        a.ui.rows.push(on_account);
        a.refresh_list();
        assert!(a.ui.list_sig.contains("agy / "), "a session on an account of agy is under that account, like the others: {}", a.ui.list_sig);
    }

    #[test]
    fn background_turn_finish_marks_dot_and_title_while_echo_does_not_and_viewing_clears_both() {
        let mut a = app(1.0, false);
        a.session = "s1".into();
        a.ui.rows = vec![sample_row("s1", "front", Some(3)), sample_row("s2", "back", None)];
        a.refresh_list();
        assert!(!a.row_unread(&a.ui.rows[0]) && !a.row_unread(&a.ui.rows[1]));
        assert_eq!(a.ui.window_title, lico_host::ident::title());

        // Input echo (`>> `) in s2 leaves finished_seq unchanged (None): not marked unread.
        a.refresh_list();
        assert!(!a.row_unread(&a.ui.rows[1]));
        assert!(a.ui.list_sig.contains(" 2 back"), "{}", a.ui.list_sig);

        // Background turn finishes in s2: dot `•` and `[finished]` title appear, keeping `Lico ` prefix.
        a.ui.rows[1].finished_seq = Some(9);
        a.refresh_list();
        assert!(a.row_unread(&a.ui.rows[1]));
        assert!(a.ui.list_sig.contains("\u{2022}2 back"), "{}", a.ui.list_sig);
        assert!(a.ui.window_title.starts_with("Lico ") && a.ui.window_title.ends_with(" [finished]"), "{}", a.ui.window_title);

        // Background approval beats `[finished]` in the title and `!` in the row.
        a.ui.rows[1].approvals = vec![(1, "run: ls".into())];
        a.refresh_list();
        assert!(a.ui.list_sig.contains("!2 back"), "{}", a.ui.list_sig);
        assert!(a.ui.window_title.ends_with(" [approval]"), "{}", a.ui.window_title);

        // Viewing s2 clears its unread mark and restores the plain title once the approval is gone.
        a.ui.rows[1].approvals.clear();
        a.session = "s2".into();
        a.refresh_list();
        assert!(!a.row_unread(&a.ui.rows[1]));
        assert_eq!(a.ui.window_title, lico_host::ident::title());
    }

    #[test]
    fn workspace_grouping_rolls_worktrees_under_parent_repo_disambiguates_collisions_and_marks_scratch() {
        let mut a = app(1.0, false);
        a.ui.group_by_workspace = true;
        let mut r1 = sample_row("s1", "main", None);
        r1.cwd = "/work/team-a/service".into();
        let mut r2 = sample_row("s2", "wt-feat", None);
        r2.provider = "codex".into();
        r2.account = "a2".into();
        r2.cwd = "/work/.wt/s2".into();
        r2.worktree_repo = "/work/team-a/service".into();
        r2.worktree_branch = "feat/nav".into();
        let mut r3 = sample_row("s3", "other", None);
        r3.cwd = "/work/team-b/service".into();
        let r4 = sample_row("s4", "notes", None);
        a.ui.rows = vec![r1, r2, r3, r4];
        a.refresh_list();

        let headings: Vec<String> = a
            .ui
            .list_items
            .iter()
            .filter_map(|i| match i {
                ListItem::Heading(h) => Some(h.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            headings,
            vec!["workspace / team-a/service", "workspace / team-b/service", "workspace / (scratch)"]
        );
        assert_eq!(a.ui.numbered, vec!["s1", "s2", "s3", "s4"]);
        assert!(a.ui.list_sig.contains("wt-feat   idle (wt)"));
    }

    #[test]
    fn the_tabs_stand_in_the_order_of_the_hosts_list_whatever_a_session_says_or_does() {
        let mut a = app(1.0, false);
        let mut closed_recent = sample_row("s_closed", "closed", None);
        closed_recent.state = "disconnected".into();
        closed_recent.last_active_at = 9_999;

        let mut old_active = sample_row("s_old", "older", None);
        old_active.last_active_at = 1_000;

        let mut new_active = sample_row("s_new", "newest", None);
        new_active.last_active_at = 5_000;

        a.ui.rows = vec![closed_recent, old_active, new_active];
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_closed", "s_old", "s_new"], "the order in which they were opened, not who spoke last and not who runs (M29-P17)");
        a.ui.rows[1].last_active_at = 99_999; // the second one speaks, the third one ends
        a.ui.rows[2].state = "disconnected".into();
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_closed", "s_old", "s_new"], "no tab changes its place by itself");
        (a.ui.workbench, a.ui.menu) = (true, true); // the tabs are shown: a closed tab is none of them
        assert!(a.tabs_shown());
        a.ui.rows[1].tab_closed = true;
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_closed", "s_new"], "the ones after a closed tab come one place nearer");
        a.session = "s_old".into(); // the person looks at the dismissed one: the host was told nothing yet and still says it is dismissed, at its old place of the list
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_closed", "s_new", "s_old"], "a dismissed tab that is looked at is drawn last: no other tab moves for it (M29-P20)");
        let back = a.ui.rows.remove(1); // the host heard: the tab is open and the session is the last of its list
        a.ui.rows.push(Row { tab_closed: false, ..back });
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_closed", "s_new", "s_old"], "and it stands where it was drawn when the host says it is open again");
        a.session.clear();
        a.ui.rows[0].tab_closed = true;
        a.tab_opened_again("s_closed");
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_new", "s_old", "s_closed"], "the person opens a dismissed tab: the last place at once, before the host answers");
        a.tab_opened_again("s_new");
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_new", "s_old", "s_closed"], "a tab that is open stays where it is");
        (a.ui.workbench, a.ui.menu) = (false, false); // no tabs are shown: the lines of the list keep the order of the host
        assert!(!a.tabs_shown());
        a.ui.rows[0].tab_closed = true;
        a.tab_opened_again("s_new");
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_new", "s_old", "s_closed"], "a line of the list does not move when it is chosen");
        assert!(!a.ui.rows[0].tab_closed);
    }
    #[test]
    fn pinned_bots_are_the_first_tabs_newest_pin_first_and_the_numbers_of_the_list_follow_the_tabs() {
        let mut a = app(1.0, false);
        let mut fresh = sample_row("s_new", "newest", None);
        fresh.last_active_at = 5_000;
        let mut older = sample_row("s_old", "older", None);
        older.last_active_at = 1_000;
        let mut first_pin = sample_row("s_p1", "api bot", None);
        first_pin.cwd = "/work/api".into();
        first_pin.bot = "aaaaaaaaaaaa".into();
        first_pin.bot_pinned_at = 10;
        first_pin.last_active_at = 10;
        let mut second_pin = Row { session: "s_p2".into(), name: "web bot".into(), cwd: "/work/web".into(), bot: "bbbbbbbbbbbb".into(), bot_pinned_at: 20, last_active_at: 20, ..first_pin.clone() };
        second_pin.generation = 1;
        a.ui.rows = vec![fresh, older, first_pin, second_pin];
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_p2", "s_p1", "s_new", "s_old"], "the pinned Bots first, the newest pin first, however long ago they said something");
        let digit_of = |a: &super::super::super::App, id: &str| -> String {
            a.ui.list_items.iter().find_map(|i| match i { ListItem::Row(s, text, _) if s == id => Some(text.trim_start_matches(|c: char| !c.is_ascii_digit()).chars().next().unwrap().to_string()), _ => None }).unwrap()
        };
        assert_eq!(["s_p2", "s_p1", "s_new", "s_old"].map(|id| digit_of(&a, id)), ["1", "2", "3", "4"], "Alt+1..9 and the digits of the list say what the tabs are");
        a.ui.rows[2].bot.clear(); // let go: the tab goes back to its place in the order of opening
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_p2", "s_new", "s_old", "s_p1"]);
    }

    /// Three sessions in the order of the list (the order of opening), `active` the one in the pane, and the strip scrolled to `scroll`.
    fn strip_of_three(active: &str, scroll: usize) -> super::super::super::App {
        let mut a = app(1.0, false);
        let mut rows = Vec::new();
        for (id, at) in [("s_a", 3_000), ("s_b", 2_000), ("s_c", 1_000)] {
            let mut r = sample_row(id, id, None);
            r.last_active_at = at;
            rows.push(r);
        }
        a.ui.rows = rows;
        a.session = active.into();
        a.refresh_list();
        a.ui.tab_scroll = scroll;
        a.ui.tab_ensure_visible = false;
        a
    }

    #[test]
    fn the_active_session_that_moves_to_the_front_pulls_the_strip_back_to_it() {
        // M25-P41: the offset of the strip is an index, so a session that moves to the front left the strip scrolled past it. Since M29-P17 only a pin moves a tab there.
        let mut a = strip_of_three("s_c", 2);
        assert_eq!(a.ui.numbered, vec!["s_a", "s_b", "s_c"]);
        (a.ui.rows[2].bot, a.ui.rows[2].bot_pinned_at) = ("aaaaaaaaaaaa".into(), 10); // the active session is pinned: it is now the first tab
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_c", "s_a", "s_b"]);
        assert_eq!(a.ui.tab_scroll, 0, "the active tab is at the front and the strip must start at it");
    }

    #[test]
    fn the_active_tab_that_moves_later_is_brought_into_view_by_the_next_draw() {
        let mut a = strip_of_three("s_a", 0);
        (a.ui.rows[1].bot, a.ui.rows[1].bot_pinned_at) = ("bbbbbbbbbbbb".into(), 10); // another session is pinned: the active one is now the second tab
        a.refresh_list();
        assert_eq!(a.ui.numbered, vec!["s_b", "s_a", "s_c"]);
        assert!(a.ui.tab_ensure_visible, "the draw is told to bring the active tab into view");
    }

    #[test]
    fn a_strip_the_person_scrolled_by_hand_stays_while_the_order_does_not_change() {
        let mut a = strip_of_three("s_a", 2); // the person scrolled past the active tab with the arrows
        a.refresh_list();
        a.refresh_list();
        assert_eq!(a.ui.tab_scroll, 2, "nothing changed in the order: the person's scroll is not undone");
        assert!(!a.ui.tab_ensure_visible);
    }
}

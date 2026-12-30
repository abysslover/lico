//! In-window session folder move (`session.move`) and project migration (`project.migrate`) UI (`M37` Slice 5).
//!
//! - `Move to folder...`: asks for destination folder on the input line with `Tab` cycling `auto` / `in_place` / `renew`,
//!   then sends `session.move` asynchronously (45 s timeout) and navigates the sidebar to `<NEW>` when the active tab moved.
//! - `Migrate project...`: 2-step safe wizard (`AskDir` -> `Preview` -> `Running`) running `project.migrate` (`dry_run: true`)
//!   first, showing source -> destination, Decision Board ID & `project_dir`, handoffs + inbox rewrites, sessions,
//!   skipped sessions, and any `blocking` busy sessions clearly highlighted, with `M` to toggle mode, `Y` to confirm (90 s),
//!   and `N`/`Esc` to cancel, then navigating the sidebar to `<NEW>` and refreshing `status` & `chats`.

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::jobs::AsyncJob;
use super::panel::{Panel, Step};
use super::sidebar::paths_match;
use super::App;

pub(crate) const SESSION_MOVE_TIMEOUT_S: u64 = 45;
pub(crate) const PROJECT_MIGRATE_TIMEOUT_S: u64 = 90;
const MAX_PREVIEW_ROWS: usize = 8;

/// How session `cwd` moves are performed by the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MigrateMode { #[default] Auto, InPlace, Renew }

impl MigrateMode {
    pub(crate) fn wire(self) -> &'static str {
        match self { Self::Auto => "auto", Self::InPlace => "in_place", Self::Renew => "renew" }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto (in-place, fallback renew)",
            Self::InPlace => "in-place only",
            Self::Renew => "renew (fresh context + handoff)",
        }
    }

    /// Cycles `auto` -> `in_place` -> `renew` -> `auto` for `session.move`.
    pub(crate) fn next_session(self) -> Self {
        match self { Self::Auto => Self::InPlace, Self::InPlace => Self::Renew, Self::Renew => Self::Auto }
    }

    /// Toggles `auto` <-> `renew` for `project.migrate`.
    pub(crate) fn next_project(self) -> Self {
        match self { Self::Renew => Self::Auto, Self::Auto | Self::InPlace => Self::Renew }
    }
}

/// Which flow `Step::Migrate` is running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MigrateKind {
    Session { session: String, generation: i64, title: String, provider: String, from: String },
    Project { from: String },
}

/// Visual stage of `MigratePanel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MigrateStage { AskDir, Preview, Running }

impl MigrateStage {
    pub(crate) fn name(self) -> &'static str {
        match self { Self::AskDir => "ask_dir", Self::Preview => "preview", Self::Running => "running" }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PreviewHandoffs {
    pub copied: u64, pub skipped: u64, pub renamed: u64, pub inboxes_updated: u64, pub entries_rewritten: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreviewSession { pub session: String, pub provider: String, pub from: String, pub dir: String, pub how: String }

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreviewIssue { pub session: String, pub reason: String }

/// Structured preview returned by `project.migrate` with `dry_run: true`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DryRunPreview {
    pub ready: bool, pub already: bool, pub from: String, pub dir: String,
    pub project: Option<String>, pub project_dir: Option<String>, pub board_moved: bool,
    pub handoffs: PreviewHandoffs, pub sessions: Vec<PreviewSession>,
    pub skipped: Vec<PreviewIssue>, pub blocking: Vec<PreviewIssue>,
    pub workspace_tabs_updated: u64, pub settings_updated: bool, pub archive: String,
}

impl DryRunPreview {
    pub(crate) fn from_reply(reply: &Value, fallback_from: &str, fallback_dir: &str) -> Self {
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        let h = &reply["handoffs"];
        let handoffs = PreviewHandoffs {
            copied: h["copied"].as_u64().unwrap_or(0), skipped: h["skipped"].as_u64().unwrap_or(0),
            renamed: h["renamed"].as_u64().unwrap_or(0), inboxes_updated: h["inboxes_updated"].as_u64().unwrap_or(0),
            entries_rewritten: h["entries_rewritten"].as_u64().unwrap_or(0),
        };
        let sessions = reply["sessions"].as_array().into_iter().flatten()
            .map(|x| PreviewSession { session: s(x, "session"), provider: s(x, "provider"), from: s(x, "from"), dir: s(x, "dir"), how: s(x, "how") }).collect();
        let issues = |key: &str| reply[key].as_array().into_iter().flatten()
            .map(|it| PreviewIssue { session: s(it, "session"), reason: it["reason"].as_str().unwrap_or("unknown").to_string() }).collect::<Vec<_>>();
        let blocking = issues("blocking");
        let ready = reply["ready"].as_bool().unwrap_or_else(|| blocking.is_empty());
        Self {
            ready, already: reply["already"] == json!(true),
            from: reply["from"].as_str().unwrap_or(fallback_from).to_string(),
            dir: reply["dir"].as_str().unwrap_or(fallback_dir).to_string(),
            project: reply["project"].as_str().filter(|x| !x.is_empty()).map(str::to_string),
            project_dir: reply["project_dir"].as_str().filter(|x| !x.is_empty()).map(str::to_string),
            board_moved: reply["board_moved"] == json!(true), handoffs, sessions,
            skipped: issues("skipped"), blocking,
            workspace_tabs_updated: reply["workspace_tabs_updated"].as_u64().unwrap_or(0),
            settings_updated: reply["settings_updated"] == json!(true), archive: s(reply, "archive"),
        }
    }

    pub(crate) fn can_run(&self) -> bool { self.ready && self.blocking.is_empty() && !self.already }
}

/// Active state of `Step::Migrate`.
#[derive(Clone, Debug)]
pub struct MigratePanel {
    pub(crate) kind: MigrateKind,
    pub(crate) stage: MigrateStage,
    pub(crate) mode: MigrateMode,
    pub(crate) target_dir: String,
    pub(crate) preview: Option<DryRunPreview>,
    pub(crate) pending_req: u64,
}

fn short_id(id: &str) -> String { id.chars().take(7).collect() }

pub(crate) fn migrate_error_text(code: &str) -> String {
    match code {
        "worktree_unsupported" => "git worktree sessions are skipped".into(),
        other => lico_gui_primitives::words::clause(other),
    }
}

pub(crate) fn session_move_request(session: &str, generation: i64, dir: &str, mode: MigrateMode) -> Value {
    json!({"op": "session.move", "session": session, "generation": generation, "dir": dir, "mode": mode.wire()})
}

pub(crate) fn project_migrate_request(from: &str, dir: &str, mode: MigrateMode, dry_run: bool) -> Value {
    json!({"op": "project.migrate", "from": from, "dir": dir, "mode": mode.wire(), "dry_run": dry_run})
}

/// Formats the dry-run preview body lines shown in `MigrateStage::Preview`.
pub(crate) fn format_preview(pv: &DryRunPreview, mode: MigrateMode) -> Vec<String> {
    let mut lines = vec![format!("Source: {}", pv.from), format!("Destination: {}", pv.dir)];
    match (&pv.project, &pv.project_dir) {
        (Some(id), Some(pdir)) if !paths_match(pdir, &pv.dir) => lines.push(format!("Decision Board: {id} -> {pdir} (git root)")),
        (Some(id), pdir) => lines.push(format!("Decision Board: {id} -> {}", pdir.as_deref().unwrap_or(&pv.dir))),
        (None, _) => lines.push("Decision Board: none".into()),
    }
    lines.push(format!(
        "Handoffs: {} files to copy, {} inbox entries to rewrite ({} inboxes)",
        pv.handoffs.copied, pv.handoffs.entries_rewritten, pv.handoffs.inboxes_updated
    ));
    if pv.sessions.is_empty() {
        lines.push("Sessions: none".into());
    } else {
        lines.push(format!("Sessions ({}):", pv.sessions.len()));
        for s in pv.sessions.iter().take(MAX_PREVIEW_ROWS) {
            lines.push(format!("  {} ({}) -> {}", short_id(&s.session), s.provider, s.dir));
        }
        if pv.sessions.len() > MAX_PREVIEW_ROWS { lines.push(format!("  and {} more", pv.sessions.len() - MAX_PREVIEW_ROWS)); }
    }
    if !pv.skipped.is_empty() {
        lines.push(format!("Skipped ({}):", pv.skipped.len()));
        for sk in pv.skipped.iter().take(MAX_PREVIEW_ROWS) {
            lines.push(format!("  {} ({})", short_id(&sk.session), migrate_error_text(&sk.reason)));
        }
        if pv.skipped.len() > MAX_PREVIEW_ROWS { lines.push(format!("  and {} more", pv.skipped.len() - MAX_PREVIEW_ROWS)); }
    }
    if !pv.blocking.is_empty() || !pv.ready {
        lines.push(String::new());
        lines.push("BLOCKED — finish or close these sessions before migrating:".into());
        for b in &pv.blocking {
            lines.push(format!("  [!] {} ({})", short_id(&b.session), migrate_error_text(&b.reason)));
        }
    }
    lines.push(String::new());
    lines.push(format!("M  Session mode: {}", mode.label()));
    if pv.already {
        lines.push("Source and destination are the same folder. Nothing to migrate.".into());
    } else if pv.can_run() {
        lines.push("Y  Run migration".into());
    } else {
        lines.push("R  Re-check".into());
    }
    lines.push("N  Cancel".into());
    lines
}

/// Concise flash summary after `session.move` succeeds.
pub(crate) fn format_session_move_flash(how: &str, dir: &str) -> String {
    match how {
        "in_place" => format!("Moved to {dir} (in-place)."),
        "renewed" => format!("Moved to {dir} (renewed with handoff)."),
        "retargeted" => format!("Moved to {dir} (retargeted)."),
        "already" => format!("Already in {dir}."),
        other => format!("Moved to {dir} ({other})."),
    }
}

/// Concise flash summary after `project.migrate` (`dry_run: false`) succeeds.
pub(crate) fn format_migrate_summary(reply: &Value, fallback_dir: &str) -> String {
    let dir = reply["dir"].as_str().unwrap_or(fallback_dir);
    if reply["already"] == json!(true) {
        return format!("Project is already at {dir}.");
    }
    let mut parts: Vec<String> = Vec::new();
    if reply["board_moved"] == json!(true) { parts.push("board".into()); }
    let handoffs = reply["handoffs"]["copied"].as_u64().unwrap_or(0) + reply["handoffs"]["renamed"].as_u64().unwrap_or(0);
    if handoffs == 1 { parts.push("1 handoff".into()); } else if handoffs > 1 { parts.push(format!("{handoffs} handoffs")); }
    let sessions = reply["sessions"].as_array().map_or(0, Vec::len);
    if sessions == 1 { parts.push("1 session moved".into()); } else if sessions > 1 { parts.push(format!("{sessions} sessions moved")); }
    if parts.is_empty() { format!("Migrated project to {dir}.") } else { format!("Migrated project: {}.", parts.join(", ")) }
}

impl App {
    pub(crate) fn migrate_ref(&self) -> Option<&MigratePanel> {
        self.ui.panel.as_ref().filter(|p| p.step == Step::Migrate).and_then(|p| p.migrate.as_ref())
    }

    fn migrate_mut(&mut self) -> Option<&mut MigratePanel> {
        self.ui.panel.as_mut().filter(|p| p.step == Step::Migrate).and_then(|p| p.migrate.as_mut())
    }

    /// Why a given session row cannot be moved with `session.move` (`None`: it can).
    pub(crate) fn move_session_reason_for(r: &super::ui::Row) -> Option<&'static str> {
        if !matches!(r.provider.as_str(), "claude" | "codex" | "agy" | "local") {
            Some("not a provider session")
        } else if r.state == "exited" {
            Some("the session has ended")
        } else if !r.ssh_host.is_empty() {
            Some("this machine only")
        } else if !r.worktree_repo.is_empty() || !r.worktree_branch.is_empty() {
            Some("git worktree session cannot move")
        } else {
            None
        }
    }

    /// Why the open session cannot be moved with `session.move` (`None`: it can).
    pub(crate) fn move_session_reason(&self) -> Option<&'static str> {
        self.selected_row().map_or(Some("no session is open"), Self::move_session_reason_for)
    }

    fn migrate_default_from(&self) -> Option<String> {
        if self.ui.sidebar.ssh_host.is_some() { return None; }
        if !self.ui.sidebar.global_scope && lico_os::rooted(&self.ui.sidebar.cwd) {
            return Some(self.ui.sidebar.cwd.clone());
        }
        self.selected_row()
            .filter(|r| r.ssh_host.is_empty())
            .map(|r| if !r.worktree_repo.is_empty() { &r.worktree_repo } else { &r.cwd })
            .filter(|d| lico_os::rooted(d))
            .cloned()
    }

    /// Why `More -> Tools -> Migrate project...` cannot run right now (`None`: it can).
    pub(crate) fn migrate_project_reason(&self) -> Option<&'static str> {
        if self.ui.sidebar.ssh_host.is_some() { return Some("this machine only"); }
        self.migrate_default_from().is_none().then_some("no folder here")
    }

    /// Opens `Step::Migrate` for `session` in `mode`. Returns `true` when opened.
    /// When `prefer_existing` is true (e.g. after `folder_missing`), never prefills the missing `from` folder:
    /// prefers an existing local `sidebar.cwd`, else existing `saved_cwd`, else empty.
    pub(crate) fn open_session_move_for(&mut self, session: &str, mode: MigrateMode, prefer_existing: bool) -> bool {
        let Some(row) = self.ui.rows.iter().find(|r| r.session == session) else { return false };
        if Self::move_session_reason_for(row).is_some() {
            return false;
        }
        let (sid, generation, title, provider, from) = (
            row.session.clone(), row.generation, row.title(40).trim_end().to_string(), row.provider.clone(), row.cwd.clone(),
        );
        let existing_other = |dir: &str| {
            lico_os::rooted(dir) && !paths_match(dir, &from) && (!prefer_existing || std::path::Path::new(dir).is_dir())
        };
        let prefill = if self.ui.sidebar.ssh_host.is_none() && !self.ui.sidebar.global_scope && existing_other(&self.ui.sidebar.cwd) {
            self.ui.sidebar.cwd.clone()
        } else if prefer_existing {
            if existing_other(&self.ui.saved_cwd) { self.ui.saved_cwd.clone() } else { String::new() }
        } else {
            from.clone()
        };
        self.panel_open(Step::Migrate);
        if let Some(p) = self.ui.panel.as_mut() {
            p.migrate = Some(MigratePanel {
                kind: MigrateKind::Session { session: sid, generation, title, provider, from },
                stage: MigrateStage::AskDir, mode,
                target_dir: String::new(), preview: None, pending_req: 0,
            });
        }
        self.ed.put(&prefill);
        self.dirty = true;
        true
    }

    /// Opens `Step::Migrate` for moving the currently open session to another folder.
    pub(crate) fn open_session_move(&mut self) {
        if let Some(reason) = self.move_session_reason() {
            self.ui.flash = Some(format!("Move to folder: {reason}."));
            self.dirty = true;
            return;
        }
        let Some(session) = self.selected_row().map(|r| r.session.clone()) else { return };
        self.open_session_move_for(&session, MigrateMode::Auto, false);
    }

    /// Opens `Step::Migrate` for the current local sidebar folder (`More -> Tools -> Migrate project...`).
    pub(crate) fn open_project_migrate_here(&mut self) {
        if let Some(reason) = self.migrate_project_reason() {
            self.ui.flash = Some(format!("Migrate project: {reason}."));
            self.dirty = true;
            return;
        }
        if let Some(from) = self.migrate_default_from() { self.open_project_migrate(from); }
    }

    /// Opens `Step::Migrate` for migrating the local folder `from`.
    pub(crate) fn open_project_migrate(&mut self, from: String) {
        if !lico_os::rooted(&from) {
            self.ui.flash = Some("Migrate project: no folder here.".into());
            self.dirty = true;
            return;
        }
        self.panel_open(Step::Migrate);
        if let Some(p) = self.ui.panel.as_mut() {
            p.migrate = Some(MigratePanel {
                kind: MigrateKind::Project { from: from.clone() },
                stage: MigrateStage::AskDir, mode: MigrateMode::Auto,
                target_dir: String::new(), preview: None, pending_req: 0,
            });
        }
        self.ed.put(&from);
        self.dirty = true;
    }

    pub(crate) fn migrate_text_mode(&self) -> bool {
        self.migrate_ref().is_some_and(|m| m.stage == MigrateStage::AskDir)
    }

    pub(crate) fn migrate_view(&self, p: &Panel) -> (String, Vec<String>) {
        let Some(m) = p.migrate.as_ref() else { return (String::new(), Vec::new()) };
        match (&m.kind, m.stage) {
            (MigrateKind::Session { title, provider, from, .. }, MigrateStage::AskDir) => (
                "Move session to folder".into(),
                vec![
                    format!("Session: {title} ({provider})"),
                    format!("Current folder: {}", if from.is_empty() { "(none)" } else { from.as_str() }),
                    format!("Mode: {}   (Tab to cycle)", m.mode.label()),
                    String::new(),
                    "Type the destination folder path and press Enter.".into(),
                    "Escape cancels.".into(),
                ],
            ),
            (MigrateKind::Session { title, .. }, MigrateStage::Running) => (
                "Move session to folder".into(),
                vec![format!("Moving \"{title}\" to {}...", m.target_dir), format!("Mode: {}", m.mode.label()), "Please wait...".into()],
            ),
            (MigrateKind::Session { .. }, MigrateStage::Preview) => ("Move session to folder".into(), Vec::new()),
            (MigrateKind::Project { from }, MigrateStage::AskDir) => (
                "Migrate project".into(),
                vec![
                    format!("Source folder: {from}"),
                    format!("Session mode: {}   (Tab to toggle)", m.mode.label()),
                    String::new(),
                    "Type the destination folder path and press Enter to preview.".into(),
                    "Lico never moves or deletes files in the source folder.".into(),
                    "Escape cancels.".into(),
                ],
            ),
            (MigrateKind::Project { .. }, MigrateStage::Preview) => (
                "Migrate project: preview".into(),
                m.preview.as_ref().map_or_else(Vec::new, |pv| format_preview(pv, m.mode)),
            ),
            (MigrateKind::Project { from }, MigrateStage::Running) => {
                let lines = if m.preview.is_some() {
                    vec![format!("Migrating project: {from} -> {}...", m.target_dir), format!("Session mode: {}", m.mode.label()), "Please wait...".into()]
                } else {
                    vec![format!("Checking migration plan: {from} -> {}...", m.target_dir), "Please wait...".into()]
                };
                ("Migrate project".into(), lines)
            }
        }
    }

    fn migrate_cycle_mode(&mut self) {
        if let Some(m) = self.migrate_mut() {
            m.mode = match m.kind {
                MigrateKind::Session { .. } => m.mode.next_session(),
                MigrateKind::Project { .. } => m.mode.next_project(),
            };
            self.dirty = true;
        }
    }

    pub(crate) fn migrate_key(&mut self, event: &KeyEvent) -> bool {
        let Some(stage) = self.migrate_ref().map(|m| m.stage) else { return false };
        match stage {
            MigrateStage::AskDir => match &event.logical_key {
                Key::Named(NamedKey::Tab) if !event.repeat => { self.migrate_cycle_mode(); true }
                Key::Named(NamedKey::Escape) if !event.repeat => { self.files_ask_end(None); true }
                Key::Named(NamedKey::Enter) if !event.repeat => {
                    let text = self.ed.take().text();
                    self.preedit.clear();
                    self.migrate_submit(text.trim());
                    self.dirty = true;
                    true
                }
                _ => false,
            },
            MigrateStage::Preview => {
                if event.repeat { return true; }
                if matches!(event.logical_key, Key::Named(NamedKey::Escape)) {
                    self.files_ask_end(None);
                    return true;
                }
                match super::key_letter(event) {
                    Some('m') => self.migrate_cycle_mode(),
                    Some('y') => self.migrate_confirm_run(),
                    Some('r') => self.migrate_recheck(),
                    Some('n') => self.files_ask_end(None),
                    _ => {}
                }
                self.dirty = true;
                true
            }
            MigrateStage::Running => {
                if !event.repeat && matches!(event.logical_key, Key::Named(NamedKey::Escape)) { self.files_ask_end(None); }
                true
            }
        }
    }

    pub(crate) fn migrate_click(&mut self, line: usize) -> bool {
        let Some((stage, is_session)) = self.migrate_ref().map(|m| (m.stage, matches!(m.kind, MigrateKind::Session { .. }))) else { return false };
        match stage {
            MigrateStage::AskDir if (is_session && line == 2) || (!is_session && line == 1) => { self.migrate_cycle_mode(); true }
            MigrateStage::Preview => {
                let Some(text) = self.panel_view().and_then(|(_, body)| body.get(line).cloned()) else { return false };
                if text.starts_with("M  ") { self.migrate_cycle_mode(); true }
                else if text.starts_with("Y  ") { self.migrate_confirm_run(); true }
                else if text.starts_with("R  ") { self.migrate_recheck(); true }
                else if text.starts_with("N  ") { self.files_ask_end(None); true }
                else { false }
            }
            _ => false,
        }
    }

    pub(crate) fn migrate_submit(&mut self, text: &str) {
        let dir = text.trim();
        if dir.is_empty() || !lico_os::rooted(dir) {
            let _ = self.ed.take();
            self.ed.put(text);
            if let Some(p) = self.ui.panel.as_mut() { p.notice = "Type an absolute destination folder path.".into(); }
            return;
        }
        let Some((kind, mode)) = self.migrate_ref().map(|m| (m.kind.clone(), m.mode)) else { return };
        match kind {
            MigrateKind::Session { session, generation, .. } => {
                let req = session_move_request(&session, generation, dir, mode);
                if let Some(p) = self.ui.panel.as_mut() {
                    (p.notice, p.last_error) = (String::new(), String::new());
                    if let Some(m) = p.migrate.as_mut() { (m.target_dir, m.stage) = (dir.to_string(), MigrateStage::Running); }
                }
                let has_proxy = self.ui.proxy.is_some();
                let dir_owned = dir.to_string();
                let req_id = self.spawn_host_call(req, SESSION_MOVE_TIMEOUT_S, move |req_id| AsyncJob::SessionMove { req_id, session, dir: dir_owned });
                if has_proxy { if let Some(m) = self.migrate_mut() { m.pending_req = req_id; } }
            }
            MigrateKind::Project { from } => self.start_project_migrate(from, dir.to_string(), mode, true),
        }
    }

    fn migrate_recheck(&mut self) {
        let Some((from, dir, mode)) = self.migrate_ref().and_then(|m| match &m.kind {
            MigrateKind::Project { from } => Some((from.clone(), m.target_dir.clone(), m.mode)),
            MigrateKind::Session { .. } => None,
        }) else { return };
        if let Some(m) = self.migrate_mut() { m.preview = None; }
        self.start_project_migrate(from, dir, mode, true);
    }

    fn migrate_confirm_run(&mut self) {
        let Some((from, dir, mode, ready, already)) = self.migrate_ref().and_then(|m| {
            let MigrateKind::Project { from } = &m.kind else { return None };
            let pv = m.preview.as_ref()?;
            Some((from.clone(), m.target_dir.clone(), m.mode, pv.can_run(), pv.already))
        }) else { return };
        if already {
            if let Some(p) = self.ui.panel.as_mut() { p.notice = "Source and destination are the same folder.".into(); }
            return;
        }
        if !ready {
            if let Some(p) = self.ui.panel.as_mut() { p.notice = "Cannot migrate while blocking sessions are active.".into(); }
            return;
        }
        self.start_project_migrate(from, dir, mode, false);
    }

    fn start_project_migrate(&mut self, from: String, dir: String, mode: MigrateMode, dry_run: bool) {
        let req = project_migrate_request(&from, &dir, mode, dry_run);
        if let Some(p) = self.ui.panel.as_mut() {
            (p.notice, p.last_error) = (String::new(), String::new());
            if let Some(m) = p.migrate.as_mut() { (m.target_dir, m.stage) = (dir.clone(), MigrateStage::Running); }
        }
        let has_proxy = self.ui.proxy.is_some();
        let req_id = self.spawn_host_call(req, PROJECT_MIGRATE_TIMEOUT_S, move |req_id| AsyncJob::ProjectMigrate { req_id, dry_run, from, dir });
        if has_proxy { if let Some(m) = self.migrate_mut() { m.pending_req = req_id; } }
    }

    fn migrate_navigate_sidebar(&mut self, new_dir: &str) {
        if !self.sidebar_shown() || !lico_os::rooted(new_dir) { return; }
        self.ui.sidebar.global_scope = false;
        self.ui.sidebar.ssh_host = None;
        if self.socket.is_empty() {
            self.ui.sidebar.cwd = new_dir.to_string();
        } else {
            self.sidebar_start_dir(None, new_dir, false, false, false);
        }
    }

    fn migrate_refresh_chats(&mut self) {
        if self.ui.sidebar.tab == 1 {
            self.chats_start_fetch(0, false);
        } else if self.ui.sidebar.chats.load_count > 0 {
            self.chats_start_fetch(self.ui.sidebar.chats.page, false);
        }
    }

    pub(crate) fn on_migrate_async(&mut self, job: AsyncJob, reply: Value) {
        let has_proxy = self.ui.proxy.is_some();
        match job {
            AsyncJob::SessionMove { req_id, session, dir } => {
                let waiting = self.migrate_ref().is_some_and(|m| !has_proxy || m.pending_req == req_id);
                if has_proxy && self.migrate_ref().is_some_and(|m| m.pending_req != req_id) { return; }
                if reply["ok"] == json!(1) {
                    let new_dir = reply["dir"].as_str().unwrap_or(&dir).to_string();
                    let how = reply["how"].as_str().unwrap_or("in_place");
                    if let Some(g) = reply["generation"].as_i64() {
                        if self.session == session { self.generation = g; }
                        if let Some(row) = self.ui.rows.iter_mut().find(|r| r.session == session) { row.generation = g; }
                    }
                    if let Some(row) = self.ui.rows.iter_mut().find(|r| r.session == session) { row.cwd = new_dir.clone(); }
                    if waiting { self.panel_close(); }
                    self.ui.flash = Some(format_session_move_flash(how, &new_dir));
                    if self.session == session { self.migrate_navigate_sidebar(&new_dir); }
                    self.send("{\"op\":\"status\"}");
                    self.migrate_refresh_chats();
                } else {
                    let code = reply["error"].as_str().unwrap_or("unknown").to_string();
                    let msg = format!("Could not move session: {}.", migrate_error_text(&code));
                    if waiting {
                        let _ = self.ed.take();
                        self.ed.put(&dir);
                        if let Some(p) = self.ui.panel.as_mut() {
                            (p.last_error, p.notice) = (code, msg);
                            if let Some(m) = p.migrate.as_mut() { (m.pending_req, m.stage) = (0, MigrateStage::AskDir); }
                        }
                    } else {
                        self.ui.flash = Some(msg);
                    }
                }
                self.dirty = true;
            }
            AsyncJob::ProjectMigrate { req_id, dry_run: true, from, dir } => {
                if has_proxy && !self.migrate_ref().is_some_and(|m| m.pending_req == req_id) { return; }
                if reply["ok"] == json!(1) {
                    let pv = DryRunPreview::from_reply(&reply, &from, &dir);
                    if let Some(p) = self.ui.panel.as_mut() {
                        (p.notice, p.last_error) = (String::new(), String::new());
                        if let Some(m) = p.migrate.as_mut() {
                            (m.pending_req, m.target_dir, m.preview, m.stage) = (0, pv.dir.clone(), Some(pv), MigrateStage::Preview);
                        }
                    }
                } else {
                    let code = reply["error"].as_str().unwrap_or("unknown").to_string();
                    let _ = self.ed.take();
                    self.ed.put(&dir);
                    if let Some(p) = self.ui.panel.as_mut() {
                        p.last_error = code.clone();
                        p.notice = format!("Cannot migrate project: {}.", migrate_error_text(&code));
                        if let Some(m) = p.migrate.as_mut() { (m.pending_req, m.stage) = (0, MigrateStage::AskDir); }
                    }
                }
                self.dirty = true;
            }
            AsyncJob::ProjectMigrate { req_id, dry_run: false, from: _, dir } => {
                let waiting = self.migrate_ref().is_some_and(|m| !has_proxy || m.pending_req == req_id);
                if has_proxy && self.migrate_ref().is_some_and(|m| m.pending_req != req_id) { return; }
                if reply["ok"] == json!(1) {
                    let new_dir = reply["dir"].as_str().unwrap_or(&dir).to_string();
                    if waiting { self.panel_close(); }
                    self.ui.flash = Some(format_migrate_summary(&reply, &new_dir));
                    self.migrate_navigate_sidebar(&new_dir);
                    self.send("{\"op\":\"status\"}");
                    self.migrate_refresh_chats();
                } else {
                    let code = reply["error"].as_str().unwrap_or("unknown").to_string();
                    let msg = format!("Migration failed: {}.", migrate_error_text(&code));
                    if waiting {
                        if let Some(p) = self.ui.panel.as_mut() {
                            (p.last_error, p.notice) = (code, msg);
                            if let Some(m) = p.migrate.as_mut() {
                                m.pending_req = 0;
                                m.stage = if m.preview.is_some() { MigrateStage::Preview } else { MigrateStage::AskDir };
                            }
                        }
                    } else {
                        self.ui.flash = Some(msg);
                    }
                }
                self.dirty = true;
            }
            _ => {}
        }
    }

    pub(crate) fn migrate_json(&self) -> Value {
        let Some(m) = self.migrate_ref() else { return Value::Null };
        let kind = match &m.kind { MigrateKind::Session { .. } => "session", MigrateKind::Project { .. } => "project" };
        json!({
            "kind": kind, "stage": m.stage.name(), "mode": m.mode.wire(), "target_dir": m.target_dir,
            "ready": m.preview.as_ref().map(|pv| pv.ready),
            "blocking": m.preview.as_ref().map(|pv| pv.blocking.len()).unwrap_or(0),
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/migrate_ui_tests.rs"]
mod tests;

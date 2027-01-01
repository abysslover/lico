//! In-window Working Directory File Viewer (`M04-P04`, paged navigation `M05-P02`, unified open `M05-P03`,
//! hidden-file `.dotfiles` toggle `M06-P01`; `Host` combo-box & async SSH live in `files_host.rs`). Since `M32` it is a files window: what it shows and does is decided by `lico-gui-filelist`, a press is
//! in `files_press.rs`, the drawing in `files_paint.rs`.

use lico_gui_filelist::{following, scrolled, Facts, Order, Press, Trail};

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::controls::FileSpot;
use super::super::dirmenu::Kind as MenuKind;
use super::super::App;
use super::files_page::Land;
use super::files_render::{calc_page_size, refusal_text};
use super::Step;

pub const HOST_POPUP_MAX_VIS: usize = 12;

#[derive(Clone, Debug)]
pub struct FileItem {
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub is_html: bool,
    pub external: bool,
    pub modified: Option<i64>,
}

pub struct FilePreview {
    pub path: String,
    pub cwd: String,
    pub name: String,
    pub ssh_host: String,
    pub size: u64,
    pub mtime: Option<u64>,
    pub binary: bool,
    pub truncated: bool,
    pub text: String,
    pub saved_text: String,
    /// The person wants to see it as it is written, though it could be shown as a page.
    pub written: bool,
    /// Cached Markdown AST so resize re-layouts without re-parsing (`M33-P101`).
    pub(crate) parsed: Option<lico_markdown::Parsed>,
    /// The page (`files_page.rs`), when it is shown as one.
    pub shape: Option<lico_markdown::Page>,
    /// The rows as they are said, the line of the file each is of, and the cells they were laid out for.
    pub lines: Vec<String>,
    pub from: Vec<usize>,
    pub cols: usize,
    pub top: usize,
    /// In-place editing state (`M33-P101`); `edit_buf` is allocated lazily only when editing starts.
    pub editing: bool,
    pub dirty: bool,
    pub saving: bool,
    pub edit_top: usize,
    pub edit_buf: Option<lico_gui_editor::Editor<()>>,
    pub(crate) edit_warn_esc: bool,
    pub(crate) edit_geom: super::files_edit::EditGeom,
    pub(crate) rich_geom: super::files_rich::RichGeom,
    pub(crate) rich_stamp: u64,
}

impl FilePreview {
    pub fn editable(&self) -> bool {
        !self.binary && !self.truncated && self.ssh_host.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct PrevHostSnap {
    pub ssh_host: Option<String>,
    pub cwd: String,
    pub parent: Option<String>,
    pub entries: Vec<FileItem>,
    pub truncated: bool,
    pub cursor: usize,
}

pub struct Explorer {
    pub ssh_host: Option<String>,
    pub ssh_hosts: Vec<String>,
    pub host_popup_open: bool,
    pub host_popup_sel: usize,
    pub host_popup_top: usize,
    pub pending_req: u64,
    pub loading: Option<String>,
    pub unreachable: bool,
    pub prev_host: Option<PrevHostSnap>,
    pub cwd: String,
    pub parent: Option<String>,
    pub entries: Vec<FileItem>,
    pub truncated: bool,
    pub cursor: usize,
    /// The first entry on the screen, the order of the list, the folders visited and the last press on an entry.
    pub top: usize,
    pub order: Order,
    pub trail: Trail,
    pub press: Press,
    pub preview: Option<FilePreview>,
    pub load_count: u64,
    pub refresh_count: u64,
    pub last_opened: Option<String>,
    pub preview_from_sidebar: bool,
    /// Where the file that is being opened begins, the files a link was followed from (path, row, as written) and the heading of a file that the menu asks about.
    pub land: Option<Land>,
    pub read: Vec<(String, usize, bool)>,
    pub asked: Option<(String, String)>,
}

impl Explorer {
    pub(crate) fn new(ssh_host: Option<String>, ssh_hosts: Vec<String>, cwd: String) -> Self {
        Self {
            ssh_host,
            ssh_hosts,
            host_popup_open: false,
            host_popup_sel: 0,
            host_popup_top: 0,
            pending_req: 0,
            loading: None,
            unreachable: false,
            prev_host: None,
            cwd,
            parent: None,
            entries: Vec::new(),
            truncated: false,
            cursor: 0,
            top: 0,
            order: Order::default(),
            trail: Trail::default(),
            press: Press::default(),
            preview: None,
            load_count: 0,
            refresh_count: 0,
            last_opened: None,
            preview_from_sidebar: false,
            land: None,
            read: Vec::new(),
            asked: None,
        }
    }

    /// The listing the host sent takes the place of the one that was shown, in the order the person chose.
    pub(super) fn take_listing(&mut self, reply: &Value, dir: &str, keep_cursor: bool) {
        let stood = self.selected_entry().filter(|_| keep_cursor).map(|e| e.name.clone());
        self.cwd = reply["cwd"].as_str().unwrap_or(dir).to_string();
        self.parent = reply["parent"].as_str().map(str::to_string);
        self.entries = parse_entries(reply);
        self.truncated = reply["truncated"] == json!(true);
        self.preview = None;
        self.preview_from_sidebar = false;
        self.read.clear();
        self.unreachable = false;
        self.loading = None;
        self.load_count += 1;
        self.press.forget();
        self.arrange();
        self.cursor = if keep_cursor { self.cursor.min(self.nav_len().saturating_sub(1)) } else { 0 };
        self.top = if keep_cursor { scrolled(self.top, 0, self.nav_len(), 1) } else { 0 };
        if let Some(name) = stood {
            self.point_at(&name);
        }
    }

    pub(super) fn arrange(&mut self) {
        let order = self.order;
        let facts = |e: &FileItem| (e.kind == "dir", e.size, e.modified);
        self.entries.sort_by(|a, b| {
            let ((fa, sa, ma), (fb, sb, mb)) = (facts(a), facts(b));
            order.compare(&Facts { name: &a.name, folder: fa, size: sa, changed: ma }, &Facts { name: &b.name, folder: fb, size: sb, changed: mb })
        });
    }

    /// The list stands on the entry `name`; it stays where it is when there is none.
    pub(super) fn point_at(&mut self, name: &str) {
        if let Some(i) = self.entries.iter().position(|e| e.name == name) {
            self.cursor = i;
        }
    }

    /// The lines on the screen move so that the selected one is among them.
    pub(super) fn show_cursor(&mut self, page: usize) {
        self.top = following(self.top, self.cursor, self.nav_len(), page);
    }
}

pub(crate) fn parse_entries(reply: &Value) -> Vec<FileItem> {
    reply["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            let is_html = e["is_html"] == json!(true);
            FileItem {
                name: e["name"].as_str().unwrap_or("").to_string(),
                kind: e["kind"].as_str().unwrap_or("file").to_string(),
                size: e["size"].as_u64().unwrap_or(0),
                is_html,
                external: e["external"] == json!(true) || is_html,
                modified: e["modified"].as_i64(),
            }
        })
        .collect()
}

impl App {
    pub(crate) fn files_page_nav_state(&self) -> (bool, bool) {
        let Some(ex) = self.ui.panel.as_ref().filter(|p| p.step == Step::Files).and_then(|p| p.files.as_ref()) else {
            return (false, false);
        };
        if ex.unreachable || (ex.loading.is_some() && ex.entries.is_empty()) {
            return (false, false);
        }
        if let Some(pv) = &ex.preview {
            let ps = calc_page_size(self.ui.panel_rows);
            return (pv.top > 0, pv.top + ps < pv.lines.len());
        }
        let ps = calc_page_size(self.ui.panel_rows);
        let (_, _, page_idx, total_pages) = ex.page_window(ps);
        (page_idx > 0, page_idx + 1 < total_pages)
    }

    pub(crate) fn files_step_page(&mut self, dir: isize) {
        if self.files_host_popup_open() {
            self.move_host_popup_sel(dir.saturating_mul(HOST_POPUP_MAX_VIS as isize));
            return;
        }
        let panel_rows = self.ui.panel_rows;
        let Some(ex) = self
            .ui
            .panel
            .as_mut()
            .filter(|p| p.step == Step::Files)
            .and_then(|p| p.files.as_mut())
        else {
            return;
        };
        if let Some(pv) = ex.preview.as_mut() {
            let ps = calc_page_size(panel_rows);
            let max_top = pv.lines.len().saturating_sub(ps) as isize;
            pv.top = (pv.top as isize).saturating_add(dir.saturating_mul(ps as isize)).clamp(0, max_top) as usize;
            self.dirty = true;
            return;
        }
        let ps = calc_page_size(panel_rows);
        let max_idx = ex.nav_len().saturating_sub(1);
        let by = dir.saturating_mul(ps as isize);
        ex.top = scrolled(ex.top, by, ex.nav_len(), ps);
        ex.cursor = ex.cursor.saturating_add_signed(by).clamp(ex.top, ex.top + ps - 1).min(max_idx);
        if ex.top == 0 && dir < 0 {
            ex.cursor = 0;
        }
        self.dirty = true;
    }

    pub(crate) fn files_bar_press(&mut self, x: f32, y: f32) -> bool {
        let s = self.ui.scale.max(1.0);
        !self.files_host_popup_open() && self.ui.files_bar.press(x, y, s) && self.files_bar_drag(y)
    }

    /// The pointer moved with the button down on the bar of the list or of the file that is read. True while it is held.
    pub(crate) fn files_bar_drag(&mut self, y: f32) -> bool {
        let Some(at) = self.ui.files_bar.line_at(y) else { return false };
        let ps = calc_page_size(self.ui.panel_rows);
        if let Some(ex) = self.ui.panel.as_mut().and_then(|p| p.files.as_mut()) {
            match ex.preview.as_mut() {
                Some(pv) => pv.top = at.min(pv.lines.len().saturating_sub(ps)),
                None => ex.top = scrolled(at, 0, ex.nav_len(), ps),
            }
            self.dirty = true;
        }
        true
    }

    pub(crate) fn files_wheel(&mut self, lines: isize) -> bool {
        let is_files = self.ui.panel.as_ref().is_some_and(|p| p.step == Step::Files);
        if !is_files {
            return false;
        }
        if lines == 0 {
            return true;
        }
        let step = -lines;
        if self.files_host_popup_open() {
            self.move_host_popup_sel(step.clamp(-4, 4));
            return true;
        }
        let in_preview = self.ui.panel.as_ref().and_then(|p| p.files.as_ref()).is_some_and(|ex| ex.preview.is_some());
        if in_preview {
            if self.files_edit_wheel(lines) {
                return true;
            }
            self.files_scroll_preview(step);
        } else if let Some(ex) = self.ui.panel.as_mut().and_then(|p| p.files.as_mut()) {
            let ps = calc_page_size(self.ui.panel_rows);
            ex.top = scrolled(ex.top, step, ex.nav_len(), ps);
            self.dirty = true;
        }
        true
    }

    /// Best locally known initial folder without making any blocking RPC.
    pub(crate) fn known_initial_files_cwd(&self) -> Option<String> {
        if let Some(row) = self.selected_row().filter(|r| r.ssh_host.is_empty()) {
            if !row.worktree_repo.is_empty() {
                return Some(row.worktree_repo.clone());
            }
            if !row.cwd.is_empty() {
                return Some(row.cwd.clone());
            }
        }
        if !self.ui.saved_cwd.is_empty() {
            return Some(self.ui.saved_cwd.clone());
        }
        if let Some(row) = self.ui.rows.iter().find(|r| !r.tab_closed && r.ssh_host.is_empty() && (!r.worktree_repo.is_empty() || !r.cwd.is_empty())) {
            return Some(if !row.worktree_repo.is_empty() { row.worktree_repo.clone() } else { row.cwd.clone() });
        }
        if self.ui.sidebar.ssh_host.is_none() && !self.ui.sidebar.global_scope && !self.ui.sidebar.cwd.is_empty() {
            return Some(self.ui.sidebar.cwd.clone());
        }
        None
    }

    pub(crate) fn sidebar_start_initial(&mut self) {
        if let Some(start) = self.known_initial_files_cwd() {
            self.sidebar_start_dir(None, &start, false, false, true);
        } else {
            self.ui.sidebar.loading = Some("Loading...".into());
            self.dirty = true;
            let _ = self.spawn_host_call(json!({"op": "session.options"}), 5, |_| super::AsyncJob::InitialDir);
        }
    }

    pub(crate) fn on_initial_dir_done(&mut self, opts: Value) {
        if !self.ui.sidebar.cwd.is_empty() || self.ui.sidebar.ssh_host.is_some() {
            return;
        }
        let start = opts["last"]["cwd"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| opts["recent"].as_array().and_then(|a| a.first()).and_then(Value::as_str))
            .map(str::to_string)
            .unwrap_or_else(|| self.initial_files_cwd());
        self.sidebar_start_dir(None, &start, false, false, true);
    }

    pub(crate) fn initial_files_cwd(&self) -> String {
        if let Some(dir) = self.known_initial_files_cwd() {
            return dir;
        }
        std::env::current_dir()
            .ok()
            .and_then(|d| d.to_str().map(str::to_string))
            .unwrap_or_else(|| "/".to_string())
    }

    pub(crate) fn files_open(&mut self) {
        let remote_sel = self
            .selected_row()
            .filter(|r| !r.ssh_host.is_empty())
            .map(|r| (r.ssh_host.clone(), if r.cwd.is_empty() { "~".to_string() } else { r.cwd.clone() }));
        let start = remote_sel.as_ref().map_or_else(|| self.initial_files_cwd(), |(_, d)| d.clone());
        let init_host = remote_sel.map(|(h, _)| h);
        let ssh_hosts = self.fetch_ssh_host_aliases();
        self.panel_open(Step::Files);
        if let Some(p) = self.ui.panel.as_mut() {
            p.files = Some(Explorer::new(init_host.clone(), ssh_hosts, start.clone()));
        }
        if let Some(host) = init_host {
            self.files_start_remote_dir(&host, &start, false, start != "~", false);
        } else if !self.files_load_dir(&start, false) && start != "/" {
            let _ = self.files_load_dir("/", false);
        }
    }

    pub(crate) fn files_open_sidebar_preview(&mut self, ssh_host: Option<String>, cwd: &str, full_path: &str) {
        self.files_open_preview_from(ssh_host, cwd, full_path, true);
    }

    /// The viewer on one file; with `delegate_binary` a file that is not text goes to the system's program, without it the viewer says so (a name an agent wrote is never handed on).
    pub(crate) fn files_open_preview_from(&mut self, ssh_host: Option<String>, cwd: &str, full_path: &str, delegate_binary: bool) {
        let host_key = ssh_host.as_deref().unwrap_or("");
        let same_active = self
            .files_ref()
            .and_then(|ex| ex.preview.as_ref())
            .is_some_and(|pv| pv.path == full_path && pv.ssh_host == host_key && (pv.editing || pv.dirty));
        if same_active {
            return;
        }
        let same_parked = self
            .ui
            .files_tab
            .as_ref()
            .and_then(|ex| ex.preview.as_ref())
            .is_some_and(|pv| pv.path == full_path && pv.ssh_host == host_key && (pv.editing || pv.dirty));
        if same_parked {
            self.files_tab_activate();
            return;
        }
        let ssh_hosts = self.fetch_ssh_host_aliases();
        self.panel_open(Step::Files);
        if let Some(p) = self.ui.panel.as_mut() {
            let mut ex = Explorer::new(ssh_host.clone(), ssh_hosts, cwd.to_string());
            ex.preview_from_sidebar = true;
            p.files = Some(ex);
        }
        if let Some(host) = ssh_host {
            self.files_start_remote_preview(&host, full_path, false);
        } else if self.files_load_preview(full_path, delegate_binary) {
            let delegated_external = self
                .ui
                .panel
                .as_ref()
                .and_then(|p| p.files.as_ref())
                .is_some_and(|ex| ex.preview.is_none());
            if delegated_external {
                self.panel_close();
                self.sync_view_after_panel_close();
            }
        }
    }

    /// The viewer of a file shows it from line `n` and never past the last page.
    pub(crate) fn files_preview_to_line(&mut self, n: u32) {
        let page = calc_page_size(self.ui.panel_rows);
        if let Some(pv) = self.ui.panel.as_mut().and_then(|p| p.files.as_mut()).and_then(|ex| ex.preview.as_mut()) {
            pv.top = pv.row_at(n.max(1) as usize - 1);
            pv.hold(page);
        }
    }

    pub(crate) fn files_open_at(&mut self, dir: &str) {
        let ssh_hosts = self.fetch_ssh_host_aliases();
        self.panel_open(Step::Files);
        if let Some(p) = self.ui.panel.as_mut() {
            p.files = Some(Explorer::new(None, ssh_hosts, dir.to_string()));
        }
        if !self.files_load_dir(dir, false) {
            self.panel_close();
            self.persist_workspace(Some(""), Some("start"), None);
        }
    }

    /// The list stands on the entry `name`, on whichever page it is; it stays where it is when the folder does not show it (a hidden file).
    pub(crate) fn files_point_at(&mut self, name: &str) {
        let ps = calc_page_size(self.ui.panel_rows);
        if let Some(ex) = self.ui.panel.as_mut().and_then(|p| p.files.as_mut()) {
            ex.point_at(name);
            ex.show_cursor(ps);
        }
    }

    pub(crate) fn files_load_dir(&mut self, dir: &str, keep_cursor: bool) -> bool {
        let ssh_host = self.ui.panel.as_ref().and_then(|p| p.files.as_ref()).and_then(|ex| ex.ssh_host.clone());
        if let Some(host) = ssh_host {
            self.files_start_remote_dir(&host, dir, keep_cursor, false, false);
            return true;
        }
        let mut req = json!({"op": "folder.list", "cwd": dir});
        if self.ui.show_hidden {
            req["show_hidden"] = json!(true);
        }
        let reply = self.host_call_within(req, 2);
        let Some(p) = self.ui.panel.as_mut() else { return false };
        if reply["ok"] != json!(1) {
            let err = reply["error"].as_str().unwrap_or("unknown").to_string();
            p.last_error = err.clone();
            p.notice = refusal_text(&err);
            self.dirty = true;
            return false;
        }
        let canon = reply["cwd"].as_str().unwrap_or(dir).to_string();
        if let Some(ex) = p.files.as_mut() {
            ex.take_listing(&reply, dir, keep_cursor);
        }
        p.last_error.clear();
        p.notice.clear();
        self.persist_workspace(Some(&canon), Some("files"), None);
        self.dirty = true;
        true
    }

    pub(crate) fn files_load_preview(&mut self, path: &str, delegate_binary: bool) -> bool {
        let ssh_host = self.ui.panel.as_ref().and_then(|p| p.files.as_ref()).and_then(|ex| ex.ssh_host.clone());
        if let Some(host) = ssh_host {
            self.files_start_remote_preview(&host, path, false);
            return true;
        }
        let req = json!({"op": "folder.read", "path": path});
        let reply = self.host_call_within(req, 2);
        let max_cols = self.files_row_cols();
        let ps = calc_page_size(self.ui.panel_rows);
        if reply["ok"] == json!(1) && reply["binary"] == json!(true) && delegate_binary {
            let full = reply["path"].as_str().unwrap_or(path).to_string();
            let name = reply["name"].as_str().unwrap_or(path).to_string();
            self.open_external_target(&full, &name);
            return true;
        }
        let Some(p) = self.ui.panel.as_mut() else { return false };
        if reply["ok"] != json!(1) {
            let err = reply["error"].as_str().unwrap_or("unknown").to_string();
            p.last_error = err.clone();
            p.notice = refusal_text(&err);
            self.dirty = true;
            return false;
        }
        if let Some(ex) = p.files.as_mut() {
            ex.take_preview(&reply, path, max_cols, ps);
        }
        p.last_error.clear();
        p.notice.clear();
        self.dirty = true;
        true
    }

    /// Toggle persistent dotfile visibility (`show_hidden`, default `false`) and reload any open directory listing.
    pub(crate) fn toggle_hidden_files(&mut self) {
        let next = !self.ui.show_hidden;
        let reply = self.host_call(json!({"op": "settings.set", "show_hidden": next}));
        if reply["ok"] == json!(1) {
            self.sync_settings(&reply["settings"]);
            self.send("{\"op\":\"status\"}");
            let state_word = if self.ui.show_hidden { "shown" } else { "hidden" };
            let open_dir = self
                .ui
                .panel
                .as_ref()
                .filter(|p| p.step == Step::Files)
                .and_then(|p| p.files.as_ref())
                .filter(|ex| ex.preview.is_none() && !ex.unreachable && ex.loading.is_none())
                .map(|ex| ex.cwd.clone());
            if let Some(dir) = open_dir {
                let _ = self.files_load_dir(&dir, true);
                if let Some(p) = self.ui.panel.as_mut() {
                    p.notice = format!("Hidden files: {state_word}.");
                }
            } else {
                self.ui.flash = Some(format!("Hidden files: {state_word}."));
            }
            self.sidebar_sync_hidden_toggle();
        } else {
            self.ui.flash = Some("Could not change hidden-file setting.".into());
        }
        self.dirty = true;
    }

    /// Explicit refresh (`F5` or toolbar `Refresh`): the only way an already-opened directory or file preview re-reads disk.
    pub(crate) fn files_refresh(&mut self) {
        let Some((ssh_host, unreachable, cwd, preview_path)) = self
            .ui
            .panel
            .as_ref()
            .filter(|p| p.step == Step::Files)
            .and_then(|p| p.files.as_ref())
            .map(|ex| (ex.ssh_host.clone(), ex.unreachable, ex.cwd.clone(), ex.preview.as_ref().map(|pv| pv.path.clone())))
        else {
            return;
        };
        if let Some(p) = self.ui.panel.as_mut() {
            if let Some(ex) = p.files.as_mut() {
                ex.refresh_count += 1;
            }
        }
        if let Some(host) = ssh_host {
            let target_dir = if unreachable || cwd.is_empty() { "~" } else { cwd.as_str() };
            match preview_path {
                Some(path) if !unreachable => self.files_start_remote_preview(&host, &path, true),
                _ => self.files_start_remote_dir(&host, target_dir, !unreachable, false, true),
            }
            return;
        }
        let ok = match preview_path {
            Some(path) => self.files_load_preview(&path, false),
            None => self.files_load_dir(&cwd, true),
        };
        if ok {
            if let Some(p) = self.ui.panel.as_mut() {
                p.notice = "Refreshed.".into();
            }
        }
        self.dirty = true;
    }

    pub(crate) fn files_new_session_here(&mut self) {
        if let Some(why) = self.files_new_here_reason() {
            self.ui.flash = Some(format!("+ New here: {why}"));
            self.dirty = true;
            return;
        }
        let target = self
            .ui
            .panel
            .as_ref()
            .filter(|p| p.step == Step::Files)
            .and_then(|p| p.files.as_ref())
            .map(|ex| (ex.cwd.clone(), ex.ssh_host.clone()))
            .or_else(|| {
                self.selected_row()
                    .filter(|r| !r.cwd.is_empty())
                    .map(|r| (r.cwd.clone(), (!r.ssh_host.is_empty()).then(|| r.ssh_host.clone())))
            });
        match target {
            Some((cwd, ssh_host)) => self.form_open_at_host(cwd, ssh_host),
            None => self.form_open(),
        }
    }

    pub(crate) fn files_key(&mut self, event: &KeyEvent) -> bool {
        let is_files = self.ui.panel.as_ref().is_some_and(|p| p.step == Step::Files);
        if !is_files {
            return false;
        }
        if self.dirmenu_key(event) {
            return true;
        }
        if self.files_host_popup_open() {
            match &event.logical_key {
                Key::Named(NamedKey::Escape) if !event.repeat => self.close_files_host_popup(),
                Key::Named(NamedKey::Enter | NamedKey::Space) if !event.repeat => {
                    let sel = self.ui.panel.as_ref().and_then(|p| p.files.as_ref()).map_or(0, |ex| ex.host_popup_sel);
                    self.select_files_host_index(sel);
                }
                Key::Named(NamedKey::ArrowUp) => self.move_host_popup_sel(-1),
                Key::Named(NamedKey::ArrowDown) => self.move_host_popup_sel(1),
                Key::Named(NamedKey::PageUp) => self.move_host_popup_sel(-(HOST_POPUP_MAX_VIS as isize)),
                Key::Named(NamedKey::PageDown) => self.move_host_popup_sel(HOST_POPUP_MAX_VIS as isize),
                Key::Named(NamedKey::Home) => self.move_host_popup_sel(isize::MIN / 2),
                Key::Named(NamedKey::End) => self.move_host_popup_sel(isize::MAX / 2),
                _ if !event.repeat && crate::gui::key_letter(event) == Some('h') && !self.ui.mods.control_key() => {
                    self.close_files_host_popup();
                }
                _ => {}
            }
            return true;
        }
        if self.files_edit_active() {
            return self.files_edit_key(event);
        }
        if self.ui.mods.control_key() && !self.ui.mods.alt_key() && !self.ui.mods.shift_key() && crate::gui::key_letter(event) == Some('s') {
            if self.files_ref().and_then(|ex| ex.preview.as_ref()).is_some() {
                if !event.repeat {
                    self.files_edit_save();
                }
                return true;
            }
        }
        if self.ui.mods.control_key() && !self.ui.mods.alt_key() && !self.ui.mods.shift_key() && crate::gui::key_letter(event) == Some('h') {
            if !event.repeat {
                self.toggle_hidden_files();
            }
            return true;
        }
        if self.ui.mods.alt_key() && !self.ui.mods.control_key() && self.files_walk_key(event) {
            return true;
        }
        if self.ui.mods.control_key() || self.ui.mods.alt_key() {
            return false;
        }
        if matches!(&event.logical_key, Key::Named(NamedKey::F5)) {
            if !event.repeat {
                self.files_refresh();
            }
            return true;
        }
        let is_loading = self.ui.panel.as_ref().and_then(|p| p.files.as_ref()).is_some_and(|ex| ex.loading.is_some());
        if is_loading && matches!(&event.logical_key, Key::Named(NamedKey::Escape)) && !event.repeat {
            self.cancel_files_loading();
            return true;
        }
        let in_preview = self.ui.panel.as_ref().and_then(|p| p.files.as_ref()).is_some_and(|ex| ex.preview.is_some());
        if in_preview {
            match &event.logical_key {
                Key::Named(NamedKey::Escape | NamedKey::Backspace) if !event.repeat => {
                    if !self.files_edit_escape() {
                        self.files_leave_preview();
                    }
                }
                Key::Named(NamedKey::ArrowUp) => self.files_scroll_preview(-1),
                Key::Named(NamedKey::ArrowDown) => self.files_scroll_preview(1),
                Key::Named(NamedKey::PageUp) => self.files_step_page(-1),
                Key::Named(NamedKey::PageDown) => self.files_step_page(1),
                Key::Named(NamedKey::Home) => self.files_scroll_preview(isize::MIN / 2),
                Key::Named(NamedKey::End) => self.files_scroll_preview(isize::MAX / 2),
                _ if !event.repeat => match (&event.logical_key, crate::gui::key_letter(event)) {
                    (Key::Character(c), _) if c.as_str() == "[" => self.files_step_page(-1),
                    (Key::Character(c), _) if c.as_str() == "]" => self.files_step_page(1),
                    (_, Some('e')) => self.files_edit_toggle(),
                    (_, Some('h')) => self.toggle_files_host_popup(),
                    (_, Some('n')) => self.files_new_session_here(),
                    (_, Some('t')) => self.files_spot(FileSpot::Shape),
                    _ => {}
                },
                _ => {}
            }
            return true;
        }

        match &event.logical_key {
            Key::Named(NamedKey::Escape) if !event.repeat => {
                self.panel_close();
                self.sync_view_after_panel_close();
            }
            Key::Named(NamedKey::Backspace) if !event.repeat => {
                let is_unreach = self.ui.panel.as_ref().and_then(|p| p.files.as_ref()).is_some_and(|ex| ex.unreachable);
                if is_unreach {
                    let _ = self.restore_prev_files_host();
                } else {
                    self.files_spot(FileSpot::Up);
                }
            }
            Key::Named(NamedKey::Enter) if !event.repeat => self.files_activate(),
            Key::Named(NamedKey::Space) if !event.repeat => self.files_show_here(),
            Key::Named(NamedKey::F2) if !event.repeat => self.files_ask(MenuKind::Rename),
            Key::Named(NamedKey::Delete) if !event.repeat => self.files_ask(MenuKind::Delete),
            Key::Named(NamedKey::ArrowUp) => self.files_move_cursor(-1),
            Key::Named(NamedKey::ArrowDown) => self.files_move_cursor(1),
            Key::Named(NamedKey::PageUp) => self.files_step_page(-1),
            Key::Named(NamedKey::PageDown) => self.files_step_page(1),
            Key::Named(NamedKey::Home) => self.files_move_cursor(isize::MIN / 2),
            Key::Named(NamedKey::End) => self.files_move_cursor(isize::MAX / 2),
            _ if !event.repeat => match (&event.logical_key, crate::gui::key_letter(event)) {
                (Key::Character(c), _) if c.as_str() == "[" => self.files_step_page(-1),
                (Key::Character(c), _) if c.as_str() == "]" => self.files_step_page(1),
                (Key::Character(c), _) if c.as_str() == "." => self.toggle_hidden_files(),
                (_, Some('h')) => self.toggle_files_host_popup(),
                (_, Some('n')) => self.files_new_session_here(),
                _ => {}
            },
            _ => {}
        }
        true
    }

    fn files_move_cursor(&mut self, delta: isize) {
        let ps = calc_page_size(self.ui.panel_rows);
        if let Some(ex) = self.ui.panel.as_mut().and_then(|p| p.files.as_mut()) {
            let max_idx = ex.nav_len().saturating_sub(1) as isize;
            ex.cursor = (ex.cursor as isize).saturating_add(delta).clamp(0, max_idx) as usize;
            ex.show_cursor(ps);
            self.dirty = true;
        }
    }

    fn files_scroll_preview(&mut self, delta: isize) {
        let ps = calc_page_size(self.ui.panel_rows);
        if let Some(pv) = self.ui.panel.as_mut().and_then(|p| p.files.as_mut()).and_then(|ex| ex.preview.as_mut()) {
            let max_top = pv.lines.len().saturating_sub(ps) as isize;
            pv.top = (pv.top as isize).saturating_add(delta).clamp(0, max_top) as usize;
            self.dirty = true;
        }
    }
}

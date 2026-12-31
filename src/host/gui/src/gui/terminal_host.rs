//! Thin host adapter wiring `lico-gui-terminal` (`TermHost`, `view`, `paint`, `agy`) into `App`.

use cosmic_text::SwashCache;
use serde_json::Value;
use winit::event::{KeyEvent, MouseScrollDelta};
use winit::keyboard::{Key, NamedKey as WinitNamed};

use lico_gui_terminal::keys::{Held, Logical, NamedKey};
use lico_gui_terminal::{agy, paint, view, ScrollDelta, StartContext, TTab, TermHost, TermJob, TermState};

use super::jobs::{AsyncDone, AsyncJob};
use super::ui::icons::Icon;
use super::ui::memrow;
use super::{App, Ev};

fn map_named_key(k: WinitNamed) -> NamedKey {
    match k {
        WinitNamed::Enter => NamedKey::Enter,
        WinitNamed::Backspace => NamedKey::Backspace,
        WinitNamed::Tab => NamedKey::Tab,
        WinitNamed::Escape => NamedKey::Escape,
        WinitNamed::Space => NamedKey::Space,
        WinitNamed::ArrowUp => NamedKey::ArrowUp,
        WinitNamed::ArrowDown => NamedKey::ArrowDown,
        WinitNamed::ArrowLeft => NamedKey::ArrowLeft,
        WinitNamed::ArrowRight => NamedKey::ArrowRight,
        WinitNamed::Home => NamedKey::Home,
        WinitNamed::End => NamedKey::End,
        WinitNamed::PageUp => NamedKey::PageUp,
        WinitNamed::PageDown => NamedKey::PageDown,
        WinitNamed::Insert => NamedKey::Insert,
        WinitNamed::Delete => NamedKey::Delete,
        WinitNamed::F1 => NamedKey::F1,
        WinitNamed::F2 => NamedKey::F2,
        WinitNamed::F3 => NamedKey::F3,
        WinitNamed::F4 => NamedKey::F4,
        WinitNamed::F5 => NamedKey::F5,
        WinitNamed::F6 => NamedKey::F6,
        WinitNamed::F7 => NamedKey::F7,
        WinitNamed::F8 => NamedKey::F8,
        WinitNamed::F9 => NamedKey::F9,
        WinitNamed::F10 => NamedKey::F10,
        WinitNamed::F11 => NamedKey::F11,
        WinitNamed::F12 => NamedKey::F12,
        _ => NamedKey::Other,
    }
}

impl TermHost for App {
    fn term(&self) -> &TermState { &self.ui.terminal }
    fn term_mut(&mut self) -> &mut TermState { &mut self.ui.terminal }
    fn socket(&self) -> &str { &self.socket }
    fn spawn_call(&mut self, request: Value, timeout_s: u64, job: TermJob) {
        let _ = self.spawn_host_call(self.with_workspace(request), timeout_s, move |_| AsyncJob::Terminal(job)); // a new terminal is of the folder of the left side (M29-P19)
    }
    fn spawn_watch(&mut self, request: Value, tab: String, gen: u64) {
        let (socket, proxy) = (self.socket.clone(), self.ui.proxy.clone());
        std::thread::spawn(move || {
            let reply = lico_gui_terminal::call_watch(&socket, request);
            if let Some(proxy) = proxy {
                let _ = proxy.send_event(Ev::Async(AsyncDone { job: AsyncJob::Terminal(TermJob::Watch { tab, gen }), reply }));
            }
        });
    }
    fn copy_text(&mut self, text: String) -> bool {
        let before = self.ui.copied;
        self.copy_text(text);
        self.ui.copied > before
    }
    fn start_paste(&mut self, selection: &'static [u8]) { self.start_paste(selection); }
    fn set_flash(&mut self, msg: Option<String>) { self.ui.flash = msg; }
    fn set_dirty(&mut self) { self.dirty = true; }
    fn obscured(&self) -> bool {
        self.ui.panel.is_some() || !self.session.is_empty() || self.ui.calls.active_call.is_some()
    }
    fn overlay_open(&self) -> bool {
        self.ui.menu_open.is_some()
            || self.files_host_popup_open() || self.lang_box_open()
            || self.sidebar_host_popup_open()
            || self.sidebar_bookmarks_popup_open()
            || self.ui.sandbox.is_some()
            || self.modal_approval_row().is_some()
    }
    fn preedit(&self) -> &str { &self.preedit }
    fn on_activate(&mut self) {
        if !self.session.is_empty() {
            self.ui.terminal_return = Some(self.session.clone());
        }
        self.browser_enter("terminal");
        self.ui.browser.active = None;
        self.ui.browser.prompt = None;
    }
    fn on_drop(&mut self, clear_view: bool) {
        if clear_view {
            self.view = None;
            let back = self.ui.terminal_return.take()
                .filter(|id| self.ui.rows.iter().any(|r| r.session == *id && !r.tab_closed))
                .or_else(|| {
                    let now = self.workspace_now();
                    self.ui.rows.iter()
                        .filter(|r| !r.tab_closed && self.row_is_here(r, now.as_deref()))
                        .max_by_key(|r| r.last_active_at)
                        .map(|r| r.session.clone())
                });
            if let Some(id) = back {
                self.switch_to(&id);
                return;
            }
        }
        self.ui.composed = None;
        self.dirty = true;
    }
    fn with_pane_cue(&self, header: String, tab_id: &str) -> String { self.with_pane_cue(header, tab_id) }
}

impl App {
    fn terminal_start_context(&self) -> StartContext<'_> {
        let sb = &self.ui.sidebar;
        let row = self.selected_row();
        StartContext {
            sidebar_ssh: sb.ssh_host.as_deref(),
            sidebar_unreachable: sb.unreachable,
            sidebar_cwd: &sb.cwd,
            session_ssh: row.map(|r| r.ssh_host.as_str()),
            session_provider: row.map(|r| r.provider.as_str()),
            session_cwd: row.map(|r| r.cwd.as_str()),
            saved_cwd: &self.ui.saved_cwd,
        }
    }

    pub(crate) fn terminal_active(&self) -> bool { view::active(self) }
    pub(crate) fn page_active(&self) -> bool { self.browser_active() || self.terminal_active() }
    pub(crate) fn shown_tab(&self) -> Option<&TTab> { view::shown_tab(self) }
    pub(crate) fn terminal_open(&mut self, cwd: Option<String>) { view::open(self, cwd); }
    pub(crate) fn terminal_open_and_run(&mut self, cwd: Option<String>, command: String) { view::open_and_run(self, cwd, command); }
    pub(crate) fn terminal_open_ssh(&mut self, ssh_host: String, cwd: Option<String>) { view::open_ssh(self, ssh_host, cwd); }
    fn files_terminal_target(&self) -> Option<(Option<String>, Option<String>)> {
        let ex = self.files_ref().filter(|ex| !ex.unreachable)?;
        let dir = ex
            .preview
            .as_ref()
            .and_then(|pv| std::path::Path::new(&pv.path).parent().and_then(|p| p.to_str()).filter(|s| !s.is_empty()))
            .unwrap_or(&ex.cwd);
        let cwd = (!dir.is_empty()).then(|| dir.to_string());
        if ex.ssh_host.is_none() && cwd.is_none() {
            return None;
        }
        Some((ex.ssh_host.clone(), cwd))
    }

    fn sync_workspace_to_terminal(&mut self, ws: &str, cwd: Option<&str>, ssh_host: Option<String>) {
        if self.ui.sidebar.workspace.as_deref() == Some(ws) {
            return;
        }
        self.ui.sidebar.workspace = Some(ws.to_string());
        self.ui.sidebar.global_scope = false;
        self.ui.folder_tabs.front_wanted = None;
        if let Some(dir) = cwd {
            self.ui.sidebar.cwd = dir.to_string();
            self.ui.sidebar.ssh_host = ssh_host.clone();
            if self.sidebar_shown() && !self.socket.is_empty() {
                let fallback = ssh_host.is_some() && dir != "~";
                self.sidebar_start_dir(ssh_host, dir, false, false, fallback);
            }
        }
        self.workspace_follow();
    }

    pub(crate) fn terminal_start_target(&self) -> (Option<String>, Option<String>) { view::start_target(&self.terminal_start_context()) }
    pub(crate) fn terminal_open_here(&mut self) {
        let (host, cwd) = self.files_terminal_target().unwrap_or_else(|| self.terminal_start_target());
        if self.ui.panel.is_some() {
            self.panel_close();
        }
        match host { Some(h) => view::open_ssh(self, h, cwd), None => view::open(self, cwd) }
    }
    pub(crate) fn terminal_start_dir(&self) -> Option<String> { view::start_dir(&self.terminal_start_context()) }
    pub(crate) fn terminal_activate(&mut self, id: &str) { view::activate(self, id); }
    pub(crate) fn terminal_close_ui(&mut self, id: &str) { view::close_ui(self, id); }
    pub(crate) fn on_terminal_async(&mut self, job: TermJob, reply: Value) {
        let opened = matches!(job, TermJob::Open | TermJob::OpenAndRun { .. }) && reply["ok"] == serde_json::json!(1);
        let sync = opened.then(|| {
            (
                reply["workspace"].as_str().filter(|w| !w.is_empty()).map(str::to_string),
                reply["cwd"].as_str().filter(|c| !c.is_empty()).map(str::to_string),
                reply["ssh_host"].as_str().filter(|h| !h.is_empty()).map(str::to_string),
            )
        });
        self.note_terminal_workspaces(&reply);
        view::on_async(self, job, reply);
        if let Some((Some(ws), cwd, ssh_host)) = sync {
            self.sync_workspace_to_terminal(&ws, cwd.as_deref(), ssh_host);
        }
        self.forget_terminal_workspaces();
    }
    pub(crate) fn terminal_after_paint(&mut self) { view::after_paint(self); }

    pub(crate) fn terminal_hotkey(&mut self, event: &KeyEvent) -> bool {
        let m = &self.ui.mods;
        let held = Held { ctrl: m.control_key(), shift: m.shift_key(), alt: m.alt_key(), logo: m.super_key() };
        let logical = match &event.logical_key {
            Key::Named(n) => Logical::Named(map_named_key(*n)),
            Key::Character(c) => Logical::Char(c.as_str()),
            _ => Logical::Other,
        };
        let text = event.text.as_ref().map(|t| t.to_string());
        view::handle_key(self, logical, text.as_deref(), held, event.repeat)
    }

    pub(crate) fn terminal_commit(&mut self, text: &str) -> bool { view::commit(self, text, self.ui.sandbox.is_some()) }
    pub(crate) fn terminal_paste(&mut self, result: &Result<String, &'static str>) -> bool { view::paste(self, result) }

    pub(crate) fn terminal_wheel(&mut self, delta: &MouseScrollDelta) -> bool {
        let d = match delta {
            MouseScrollDelta::LineDelta(_, y) => ScrollDelta::LineDelta(*y),
            MouseScrollDelta::PixelDelta(p) => ScrollDelta::PixelDelta(p.y),
        };
        view::wheel(self, self.ui.mouse, d)
    }

    pub(crate) fn terminal_mouse_button(&mut self, pressed: bool) -> bool { view::mouse_button(self, self.ui.mouse, pressed) }
    pub(crate) fn terminal_drag(&mut self) { view::drag(self, self.ui.mouse); }
    pub(crate) fn terminal_header(&self) -> Option<String> { paint::header(self) }
    /// The one row under the grid. A notice of the window stands here for its time: in the header it took a second row, the grid lost one, and the program inside drew all of itself again (`M33-P10`).
    pub(crate) fn terminal_status_row(&self, cols: usize) -> String {
        let notices = self.notice_list();
        let row = if notices.is_empty() || !self.preedit.is_empty() { paint::status_row(self) } else { notices.join(" | ") };
        self.terminal_one_row(&row, cols)
    }
    /// The header in one row. What an agent did in the terminal and the key that stops it stand whole at its end: the folder and the title give way.
    pub(crate) fn terminal_header_row(&self, header: &str, cols: usize) -> String {
        let cue = self.ui.terminal.active.as_deref().and_then(|tab| self.pane_cue_text(tab)).map(|cue| format!(" | {cue}"));
        let Some((head, cue)) = cue.as_deref().and_then(|cue| Some((header.strip_suffix(cue)?, cue))) else { return self.terminal_one_row(header, cols) };
        let cue = self.terminal_one_row(cue, cols);
        let room = cols - cue.chars().map(|c| super::ui::display_cols(c.encode_utf8(&mut [0; 4]))).sum::<usize>();
        self.terminal_one_row(head, room) + &cue
    }
    /// A text of a terminal's view kept in one row of `cols` columns, as it is said to the person: a second row would take one of the grid.
    pub(crate) fn terminal_one_row(&self, text: &str, cols: usize) -> String {
        memrow::cut_cols(&lico_gui_primitives::lang::say(text), cols)
    }
    pub(crate) fn terminal_hint_items(&self) -> Vec<&'static str> { paint::hint_items() }
    /// The terminals of the strip: those of the folder shown, and the one in front (`M29-P19`).
    pub(crate) fn terminal_strip(&self) -> Vec<(String, String, bool, Icon)> { paint::strip(self).into_iter().filter(|(id, _, front, _)| self.terminal_is_here(id, *front)).collect() }

    pub(crate) fn terminal_paint(&mut self, buf: &mut [u32], width: usize, height: usize, place: (f32, f32, f32)) {
        let s = self.ui.scale.max(1.0);
        let (fp, cell_h) = (self.font_px(), self.line_h() * s);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        paint::paint(&mut self.ui.terminal, fs, swash, buf, width, height, place, s, fp, cell_h);
    }

    pub(crate) fn terminal_json(&self) -> Value {
        let mut said = paint::to_json(self);
        if self.terminal_active() {
            said["status"] = self.terminal_status_row(self.ui.fill.1).into(); // the row as it is drawn, with a notice in it
        }
        said
    }

    /// Looks for `agy` (the picture of New session is grey when it is not found).
    pub(crate) fn agy_look(&mut self) {
        let found = self.ui.provider_install.known("agy").unwrap_or_else(|| !cfg!(test) && agy::installed_here());
        if let Some(p) = self.ui.panel.as_mut() {
            p.agy = found;
        }
    }
}

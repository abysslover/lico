//! The status bar across the bottom of the window (`M14`; `M22-P04`: the row above the hint row, which is the last row, and never empty): the FULL path of what the person points at (a
//! directory or file row of the sidebar, a chat card's folder), else of the row the Files panel is on or the directory the sidebar shows, else the working directory of the active
//! session, else `lico://home` (Home has no folder); `host:path` on an ssh host. A path too long for the bar keeps its end
//! behind a leading ellipsis (the end of a path says most) and stays whole one click away: a click on the bar copies the whole text. The bar belongs to the window layer and uses
//! nothing but its state: it is drawn again only when the text it shows changes (a change of the row under the pointer, of the selection or of the session), never by a timer.

use serde_json::{json, Value};

use super::controls::{Action, Rect};
use super::sidebar::HOME_PATH;
use super::sidebar_render::tail_path;
use super::{editor, App};

/// The columns kept at the right edge of a cut path for `click: copy`.
const MARK: &str = "click: copy";
const REVEAL_LABEL: &str = "Open";

#[derive(Default)]
pub(crate) struct PathBar {
    /// The path of the row under the pointer, kept so that a change of it (and only that) asks for a new frame.
    pointed: Option<String>,
    rect: Option<Rect>,
    hint_rect: Option<Rect>,
    telem_rect: Option<Rect>,
    reveal_rect: Option<Rect>,
    cols: usize,
}

/// Returns a local filesystem path suitable for OS file-manager reveal, or `None` for virtual/remote paths.
pub(crate) fn local_reveal_path(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.starts_with("lico://") || trimmed.starts_with("local://") || trimmed.starts_with("ssh:") {
        return None;
    }
    let candidate = trimmed.split(" (local://").next().unwrap_or(trimmed).trim();
    if candidate.starts_with('/') {
        return Some(candidate.to_string());
    }
    let bytes = candidate.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/') {
        return Some(candidate.to_string());
    }
    None
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Source {
    Pointer,
    Selection,
    Session,
    Home,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::Pointer => "pointer",
            Source::Selection => "selection",
            Source::Session => "session",
            Source::Home => "home",
        }
    }
}

/// `dir/name` (or `dir`), with `host:` in front on an ssh host. A root directory does not double its slash.
pub(super) fn path_text(host: Option<&str>, dir: &str, name: Option<&str>) -> String {
    if dir.is_empty() {
        return String::new();
    }
    let base = dir.trim_end_matches('/');
    let path = match name {
        Some(n) => format!("{base}/{n}"),
        None if base.is_empty() => "/".to_string(),
        None => base.to_string(),
    };
    host.filter(|h| !h.is_empty()).map_or(path.clone(), |h| format!("{h}:{path}"))
}

fn width(text: &str) -> usize {
    text.chars().map(|c| if editor::wide(c) { 2 } else { 1 }).sum()
}

/// What the bar draws of `text` in `cols` columns: the whole text, or its end behind `…` with room left for the mark; the second value says it was cut.
pub(super) fn fit(text: &str, cols: usize) -> (String, bool) {
    if width(text) <= cols {
        return (text.to_string(), false);
    }
    (tail_path(text, cols.saturating_sub(MARK.len() + 2).max(8)), true)
}

/// The text and where it came from: the pointer first, then the selection, then the session, else Home (`lico://home`): the row is never empty.
pub(super) fn pick(pointed: Option<String>, selected: Option<String>, session: Option<String>) -> (String, Source) {
    let keep = |s: Option<String>| s.filter(|t| !t.is_empty());
    if let Some(t) = keep(pointed) {
        return (t, Source::Pointer);
    }
    if let Some(t) = keep(selected) {
        return (t, Source::Selection);
    }
    keep(session).map_or((HOME_PATH.to_string(), Source::Home), |t| (t, Source::Session))
}

impl App {
    /// The full path of the row the pointer is on: a row of the sidebar's directory list, or a chat card.
    fn path_pointed(&self) -> Option<String> {
        let sb = &self.ui.sidebar;
        match self.ui.controls.hit_at(self.ui.mouse.0 as f32, self.ui.mouse.1 as f32)? {
            Action::SidebarEntry(i) => sb.entries.get(i).map(|e| path_text(sb.ssh_host.as_deref(), &sb.cwd, Some(&e.name))),
            Action::SidebarChatEntry(key) => {
                let item = sb.chats.entry_by_key(&key)?;
                if item.global {
                    return Some(HOME_PATH.to_string());
                }
                item.cwd.as_deref().map(|cwd| path_text(item.ssh_host.as_deref(), cwd, None))
            }
            _ => None,
        }
    }

    /// The row the Files panel is on, else the directory the sidebar shows.
    fn path_selected(&self) -> Option<String> {
        if let Some(ex) = self.ui.panel.as_ref().and_then(|p| p.files.as_ref()) {
            return Some(path_text(ex.ssh_host.as_deref(), &ex.cwd, ex.selected_entry().map(|e| e.name.as_str())));
        }
        let sb = &self.ui.sidebar;
        (self.sidebar_shown() && !sb.global_scope).then(|| path_text(sb.ssh_host.as_deref(), &sb.cwd, None))
    }

    /// A Local LLM session shows its grounded `cwd` (`ssh:<host>:<dir>` or `<dir>`) alongside its endpoint, else `local://... (chat only, no folder)`.
    fn path_local_place(&self) -> Option<String> {
        if self.ui.panel.is_some() || self.page_active() {
            return None;
        }
        let row = self.ui.rows.iter().find(|r| r.session == self.session && r.provider == "local")?;
        let target = match (row.ssh_host.is_empty(), row.local_endpoint.is_empty()) {
            (false, false) => format!("local://ssh:{}/{}", row.ssh_host, row.local_endpoint),
            (false, true) => format!("local://ssh:{}", row.ssh_host),
            (true, false) => format!("local://{}", row.local_endpoint),
            (true, true) => "local://chat-only".to_string(),
        };
        if !row.cwd.is_empty() {
            let place = if row.ssh_host.is_empty() { row.cwd.clone() } else { format!("ssh:{}:{}", row.ssh_host, row.cwd) };
            return Some(format!("{place} ({target})"));
        }
        Some(format!("{target} (chat only, no folder)"))
    }

    /// Active terminal tab place (`ssh:<host>:<dir>` or local cwd, `M29-P06`).
    fn path_terminal_place(&self) -> Option<String> {
        let tab = self.shown_tab()?;
        match &tab.ssh_host {
            Some(host) => Some(format!("ssh:{host}:{}", if tab.cwd.is_empty() { "~" } else { tab.cwd.as_str() })),
            None => (!tab.cwd.is_empty()).then(|| tab.cwd.clone()),
        }
    }

    /// The working directory of the active session (none for a global session).
    fn path_session(&self) -> Option<String> {
        let row = self.ui.rows.iter().find(|r| r.session == self.session)?;
        (!row.cwd.is_empty()).then(|| path_text(Some(row.ssh_host.as_str()), &row.cwd, None))
    }

    fn path_now(&self) -> (String, Source) {
        let override_place = self.path_terminal_place().or_else(|| self.path_local_place());
        pick(self.path_pointed(), if override_place.is_some() { None } else { self.path_selected() }, override_place.or_else(|| self.path_session()))
    }

    /// The pointer moved: true when the path under it changed and the bar has to be drawn again.
    pub(crate) fn path_hover_moved(&mut self) -> bool {
        let now = self.path_pointed();
        let changed = now != self.ui.path_bar.pointed;
        self.ui.path_bar.pointed = now;
        changed
    }

    /// A click on the bar copies the whole text; the right-edge button reveals a local path in the OS file manager.
    pub(crate) fn path_click(&mut self, action: &Action) -> bool {
        match action {
            Action::PathCopy => {
                let (text, _) = self.path_now();
                if !text.is_empty() {
                    self.copy_text(text);
                }
                true
            }
            Action::PathReveal => {
                let (text, _) = self.path_now();
                if let Some(path) = local_reveal_path(&text) {
                    let is_dir = std::path::Path::new(&path).is_dir();
                    self.ui.flash = Some(super::reveal::reveal_status(&path, is_dir));
                    self.dirty = true;
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn path_bar_json(&self) -> Value {
        let (text, source) = self.path_now();
        let bar = &self.ui.path_bar;
        let (shown, cut) = fit(&text, bar.cols.max(20));
        json!({"text": text, "shown": shown, "cut": cut, "source": source.name(), "cols": bar.cols, "rect": bar.rect, "hint_rect": bar.hint_rect, "telem_rect": bar.telem_rect, "reveal_rect": bar.reveal_rect})
    }

    /// Draws the bar on the row `bar_y`; the hint row is the last row, below it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_path_bar(&mut self, buf: &mut [u32], width: usize, height: usize, bar_y: f32, lh: f32, s: f32, telem: Option<Rect>) {
        let (text, _) = self.path_now();
        let reveal = local_reveal_path(&text);
        let char_w = (self.char_w() * s).max(1.0);
        let bar = [0.0, bar_y, width as f32, (bar_y + lh).min(height as f32)];
        self.ui.path_bar.rect = Some(bar);
        self.ui.path_bar.hint_rect = Some([0.0, bar[3], width as f32, height as f32]);
        self.ui.path_bar.telem_rect = telem;
        self.ui.path_bar.reveal_rect = None;
        let (Some(fs), swash) = (self.font_system.as_mut(), self.ui.list_swash.get_or_insert_with(cosmic_text::SwashCache::new)) else {
            self.ui.path_bar.cols = (((width as f32) - 8.0 * s) / char_w).max(10.0) as usize;
            return;
        };
        let controls = &mut self.ui.controls;
        let pad_x = (6.0 * s).round();
        let gap = (6.0 * s).round();
        let btn_w = if reveal.is_some() { (controls.width(fs, REVEAL_LABEL) + 2.0 * pad_x).ceil() } else { 0.0 };
        let usable_w = if reveal.is_some() { (width as f32 - 8.0 * s - btn_w - gap).max(10.0 * char_w) } else { width as f32 - 8.0 * s };
        let cols = (usable_w / char_w).max(10.0) as usize;
        self.ui.path_bar.cols = cols;
        let (shown, cut) = fit(&text, cols);
        let right_edge = if reveal.is_some() { width as f32 - btn_w - gap - 4.0 * s } else { width as f32 };
        super::controls::fill(buf, width, height, bar, 0xFF10_151C);
        super::controls::fill(buf, width, height, [0.0, bar_y, width as f32, bar_y + 1.0], 0xFF28_3444);
        let (ink, muted) = (cosmic_text::Color::rgb(0xC8, 0xD4, 0xE2), cosmic_text::Color::rgb(0x7C, 0x8C, 0xA0));
        let own = lico_gui_primitives::lang::as_is(); // an address
        controls.text(fs, swash, buf, width, height, 4.0 * s, bar_y + s, right_edge as i32, &shown, ink);
        drop(own);
        if cut {
            let mw = controls.width(fs, MARK);
            let mx = (right_edge - mw - 6.0 * s).max(4.0 * s);
            controls.text(fs, swash, buf, width, height, mx, bar_y + s, right_edge as i32, MARK, muted);
        }
        controls.target(bar, Action::PathCopy);
        if reveal.is_some() {
            let bx1 = width as f32 - 4.0 * s;
            let bx0 = bx1 - btn_w;
            let by0 = bar_y + s.max(1.0);
            let by1 = (bar[3] - s.max(1.0)).max(by0 + 1.0);
            let btn_rect = [bx0, by0, bx1, by1];
            super::controls::fill(buf, width, height, btn_rect, 0xFF23_2E3E);
            controls.text(fs, swash, buf, width, height, bx0 + pad_x, bar_y + s, bx1 as i32, REVEAL_LABEL, ink);
            controls.target(btn_rect, Action::PathReveal);
            self.ui.path_bar.reveal_rect = Some(btn_rect);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/pathbar_tests.rs"]
mod tests;

//! In-place editing for local non-truncated UTF-8 text and Markdown files inside the `Files` preview (`M33-P101`).
//! The `lico_gui_editor::Editor<()>` buffer is allocated lazily only when editing starts (`0` extra idle RSS).

use cosmic_text::{Color, SwashCache};
use lico_gui_editor::{normalise, Editor, Move, MAX_TEXT};
use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::controls::{self, Dress, FileSpot, MdFmt};
use super::super::jobs::AsyncJob;
use super::super::scrollbar::{Place, BAR};
use super::super::{App, BACKGROUND};
use super::files_render::{calc_page_size, refusal_text, HEAD};
use super::files_ui::FilePreview;

#[path = "files_edit_geom.rs"]
mod geom;

pub(crate) use geom::{EditGeom, EditRow, RowSpans};
#[cfg(test)]
pub(super) use geom::{expanded_byte_of_raw, raw_byte_of_expanded};
pub(super) use geom::{
    byte_at_cell, cell_of_byte, cell_w, expand_tabs, raw_byte_at_x, row_of_byte, wrap_edit_rows,
    x_of_raw_byte,
};

const GUTTER_BG: u32 = 0xFF1A_222D;
pub(super) const ACTIVE_LINE_BG: u32 = 0xFF20_2B3A;
pub(super) const SEL_BG: u32 = 0xFF2A_4A7A;
pub(super) const CARET_COLOR: u32 = 0xFFE6_EDF5;
pub(super) const INK: u32 = 0xFFE0_E0E0;
pub(super) const DIM: u32 = 0xFF7D_8B9C;
pub(super) const PREEDIT_BG: u32 = 0xFF2B_3B52;
pub(super) const PREEDIT_UNDER: u32 = 0xFF6F_A8E8;
pub(super) const RULE: u32 = 0xFF35_4356;

const PLAIN_DRESS: Dress = Dress { bold: false, italic: false, large: 100 };

fn edit_refusal(pv: &FilePreview) -> &'static str {
    if pv.binary {
        "Binary file cannot be edited."
    } else if !pv.ssh_host.is_empty() {
        "Remote SSH editing is not supported yet."
    } else if pv.truncated {
        "Cannot edit truncated file (>64 KiB)."
    } else {
        "This file cannot be edited."
    }
}

fn write_error_text(code: &str) -> String {
    match code {
        "modified_externally" => "File changed on disk; not overwritten. Press F5 to reload.".into(),
        "remote_write_unsupported" => "Remote SSH editing is not supported yet.".into(),
        "too_large" => "File exceeds 64 KiB edit limit; not saved.".into(),
        "file_not_regular" => "Only regular files can be edited; not saved.".into(),
        "invalid_content" => "Invalid UTF-8 or NUL byte; not saved.".into(),
        "write_failed" => "Failed to write file to disk.".into(),
        other => refusal_text(other),
    }
}

pub(super) fn sync_dirty(pv: &mut FilePreview) {
    if let Some(ed) = pv.edit_buf.as_ref() {
        pv.dirty = ed.text() != pv.saved_text;
    } else {
        pv.dirty = pv.text != pv.saved_text;
    }
}

fn move_visual_row(ed: &mut Editor<()>, rows: &[EditRow], delta: isize, shift: bool) {
    let cur_row = row_of_byte(rows, ed.cursor());
    let target_row = (cur_row as isize + delta).clamp(0, rows.len().saturating_sub(1) as isize) as usize;
    let col = cell_of_byte(ed.text(), rows[cur_row], ed.cursor());
    let target_byte = byte_at_cell(ed.text(), rows[target_row], col);
    step_to_byte(ed, target_byte, shift);
}

pub(super) fn step_to_byte(ed: &mut Editor<()>, target: usize, shift: bool) {
    let cur = ed.cursor();
    if target == cur {
        if !shift {
            ed.clear_selection();
        }
        return;
    }
    if target < cur {
        while ed.cursor() > target {
            let before = ed.cursor();
            ed.move_cursor(shift, Move::Left);
            if ed.cursor() == before {
                break;
            }
        }
    } else {
        while ed.cursor() < target {
            let before = ed.cursor();
            ed.move_cursor(shift, Move::Right);
            if ed.cursor() == before {
                break;
            }
        }
    }
}

fn ensure_cursor_visible(pv: &mut FilePreview) {
    let Some(ed) = pv.edit_buf.as_ref() else { return };
    let cols = if pv.edit_geom.cols >= 16 { pv.edit_geom.cols } else { 80 };
    let vis = pv.edit_geom.vis_rows.max(1);
    let rows = wrap_edit_rows(ed.text(), cols);
    pv.edit_geom.total_rows = rows.len();
    let at = row_of_byte(&rows, ed.cursor());
    if at < pv.edit_top {
        pv.edit_top = at;
    } else if at >= pv.edit_top + vis {
        pv.edit_top = at + 1 - vis;
    }
    pv.edit_top = pv.edit_top.min(rows.len().saturating_sub(vis));
}

impl App {
    pub(crate) fn files_edit_active(&self) -> bool {
        self.files_ref().and_then(|ex| ex.preview.as_ref()).is_some_and(|pv| pv.editing)
    }

    pub(crate) fn files_edit_toggle(&mut self) {
        let page = calc_page_size(self.ui.panel_rows);
        let rich = {
            let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) else { return };
            if pv.editing {
                if let Some(ed) = pv.edit_buf.as_ref() {
                    pv.text = ed.text().to_string();
                }
                pv.editing = false;
                pv.edit_warn_esc = false;
                pv.edit_geom.dragging = false;
                pv.rich_geom.dragging = false;
                sync_dirty(pv);
                pv.reparse();
                pv.lay(pv.cols);
                pv.hold(page);
                let dirty = pv.dirty;
                self.preedit.clear();
                self.files_say(if dirty { "Unsaved edits kept in preview (Ctrl+S to save).".into() } else { String::new() });
                return;
            }
            if !pv.editable() {
                let msg = edit_refusal(pv).to_string();
                self.files_say(msg);
                return;
            }
            if pv.edit_buf.is_none() {
                let mut ed = Editor::default();
                ed.set(pv.text.clone());
                ed.select_all();
                ed.move_cursor(false, Move::Left);
                pv.edit_buf = Some(ed);
                pv.edit_top = 0;
            }
            pv.editing = true;
            pv.edit_warn_esc = false;
            pv.edit_geom.dragging = false;
            pv.rich_geom.dragging = false;
            if let Some(ed) = pv.edit_buf.as_ref() {
                pv.rich_stamp = ed.stamp().wrapping_sub(1);
            }
            sync_dirty(pv);
            let is_rich = pv.is_page() && !pv.written;
            if !is_rich {
                ensure_cursor_visible(pv);
            }
            is_rich
        };
        if rich {
            self.files_rich_sync();
        }
        self.preedit.clear();
        self.files_say(String::new());
    }

    /// Returns `true` when Escape was consumed by exiting edit mode or showing the dirty warning.
    pub(crate) fn files_edit_escape(&mut self) -> bool {
        let state = self.files_ref().and_then(|ex| ex.preview.as_ref()).map(|pv| (pv.editing, pv.dirty, pv.edit_warn_esc));
        match state {
            Some((true, _, _)) => {
                self.files_edit_toggle();
                true
            }
            Some((false, true, false)) => {
                if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
                    pv.edit_warn_esc = true;
                }
                self.files_say("Unsaved changes: press Ctrl+S to save or Esc again to discard.".into());
                true
            }
            _ => false,
        }
    }

    pub(crate) fn files_edit_save(&mut self) {
        let Some((editable, saving, dirty, folder, name, path, content, expected_mtime)) = self.files_mut().and_then(|ex| {
            let pv = ex.preview.as_mut()?;
            if pv.editing {
                if let Some(ed) = pv.edit_buf.as_ref() {
                    pv.text = ed.text().to_string();
                }
                sync_dirty(pv);
            }
            let folder = if !pv.cwd.is_empty() {
                pv.cwd.clone()
            } else {
                std::path::Path::new(&pv.path)
                    .parent()
                    .map_or_else(|| "/".to_string(), |d| d.to_string_lossy().into_owned())
            };
            Some((pv.editable(), pv.saving, pv.dirty, folder, pv.name.clone(), pv.path.clone(), pv.text.clone(), pv.mtime))
        }) else {
            return;
        };
        if !editable {
            let msg = self.files_ref().and_then(|ex| ex.preview.as_ref()).map_or("This file cannot be edited.", edit_refusal).to_string();
            self.files_say(msg);
            return;
        }
        if saving {
            self.files_say("Already saving...".into());
            return;
        }
        if !dirty {
            self.files_say("No unsaved changes.".into());
            return;
        }
        if content.len() > MAX_TEXT {
            self.files_say("File exceeds 64 KiB edit limit; not saved.".into());
            return;
        }
        if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
            pv.saving = true;
            pv.edit_warn_esc = false;
        }
        self.files_say("Saving...".into());
        let mut req = json!({
            "op": "folder.write",
            "folder": folder,
            "name": name,
            "content": content,
        });
        if let Some(mt) = expected_mtime {
            req["expected_mtime"] = json!(mt);
        }
        let path_owned = path.clone();
        let saved_owned = content;
        let _ = self.spawn_host_call(req, 5, move |req_id| AsyncJob::FolderWrite {
            req_id,
            path: path_owned,
            content: saved_owned,
        });
    }

    pub(crate) fn on_folder_write_done(&mut self, _req_id: u64, path: &str, saved_content: &str, reply: Value) {
        let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()).filter(|pv| pv.path == path) else { return };
        pv.saving = false;
        if reply["ok"] == json!(1) {
            if let Some(mt) = reply["mtime"].as_u64() {
                pv.mtime = Some(mt);
            }
            pv.size = reply["size"].as_u64().unwrap_or(saved_content.len() as u64);
            pv.saved_text = saved_content.to_string();
            sync_dirty(pv);
            pv.edit_warn_esc = false;
            if !pv.editing || pv.text == saved_content {
                pv.reparse();
                pv.lay(pv.cols);
            }
            let (name, size, still_dirty) = (pv.name.clone(), pv.size, pv.dirty);
            let msg = if still_dirty {
                format!("Saved {name} ({size} B); newer edits remain unsaved.")
            } else {
                format!("Saved {name} ({size} B).")
            };
            self.files_say(msg);
        } else {
            pv.dirty = true;
            let code = reply["error"].as_str().unwrap_or("write_failed");
            self.files_say(write_error_text(code));
        }
        self.dirty = true;
    }

    pub(crate) fn files_edit_commit(&mut self, text: &str) -> bool {
        if !self.files_edit_active() {
            return false;
        }
        let (clean, _) = normalise(text);
        if clean.is_empty() {
            return true;
        }
        let mut rich = false;
        if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
            if let Some(ed) = pv.edit_buf.as_mut() {
                ed.put(&clean);
            }
            sync_dirty(pv);
            pv.edit_warn_esc = false;
            rich = pv.is_page() && !pv.written;
            if !rich {
                ensure_cursor_visible(pv);
            }
        }
        if rich {
            self.files_rich_sync();
        }
        self.dirty = true;
        true
    }

    pub(crate) fn files_edit_paste(&mut self, result: &Result<String, &'static str>) -> bool {
        if !self.files_edit_active() {
            return false;
        }
        match result {
            Ok(raw) => {
                let mut rich = false;
                if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
                    let note = if let Some(ed) = pv.edit_buf.as_mut() {
                        ed.paste(raw);
                        ed.take_note()
                    } else {
                        None
                    };
                    sync_dirty(pv);
                    pv.edit_warn_esc = false;
                    rich = pv.is_page() && !pv.written;
                    if !rich {
                        ensure_cursor_visible(pv);
                    }
                    if let Some(msg) = note {
                        self.files_say(msg);
                    }
                }
                if rich {
                    self.files_rich_sync();
                }
            }
            Err("too_large") => self.files_say("Paste refused: exceeds 64 KiB edit limit.".into()),
            Err("timeout") => self.files_say("Paste: clipboard owner did not answer.".into()),
            Err(_) => self.files_say("Nothing to paste.".into()),
        }
        self.dirty = true;
        true
    }

    pub(crate) fn files_edit_wheel(&mut self, lines: isize) -> bool {
        if self.files_rich_wheel(lines) { return true; }
        let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()).filter(|pv| pv.editing) else { return false; };
        let vis = pv.edit_geom.vis_rows.max(1);
        let max_top = pv.edit_geom.total_rows.saturating_sub(vis) as isize;
        pv.edit_top = (pv.edit_top as isize).saturating_add(-lines).clamp(0, max_top) as usize;
        self.dirty = true;
        true
    }

    pub(crate) fn files_edit_key(&mut self, event: &KeyEvent) -> bool {
        if !self.files_edit_active() {
            return false;
        }
        let (ctrl, alt, shift) = (self.ui.mods.control_key(), self.ui.mods.alt_key(), self.ui.mods.shift_key());
        let letter = crate::gui::key_letter(event);
        if ctrl && !alt && !shift && letter == Some('s') {
            if !event.repeat {
                self.files_edit_save();
            }
            return true;
        }
        if matches!(&event.logical_key, Key::Named(NamedKey::Escape)) && !event.repeat {
            self.files_edit_toggle();
            return true;
        }
        if matches!(&event.logical_key, Key::Named(NamedKey::F5)) && !event.repeat {
            let dirty = self.files_ref().and_then(|ex| ex.preview.as_ref()).is_some_and(|pv| pv.dirty);
            if dirty {
                self.files_say("Save or discard edits before refreshing.".into());
            } else {
                self.files_edit_toggle();
                self.files_refresh();
            }
            return true;
        }
        if ctrl && !alt && letter == Some('v') {
            if !event.repeat {
                self.start_paste(b"CLIPBOARD");
            }
            return true;
        }
        if matches!(&event.logical_key, Key::Named(NamedKey::Insert)) && shift && !ctrl && !alt {
            if !event.repeat {
                self.start_paste(b"PRIMARY");
            }
            return true;
        }
        if ctrl && !alt && !shift && letter == Some('c') {
            if !event.repeat {
                let sel = self.files_ref().and_then(|ex| ex.preview.as_ref()).and_then(|pv| pv.edit_buf.as_ref()?.selected_text());
                if let Some(txt) = sel {
                    self.copy_text(txt);
                    self.files_say("Copied selection.".into());
                }
            }
            return true;
        }
        if ctrl && !alt && !shift && letter == Some('x') {
            if !event.repeat {
                let sel = self.files_ref().and_then(|ex| ex.preview.as_ref()).and_then(|pv| pv.edit_buf.as_ref()?.selected_text());
                if let Some(txt) = sel {
                    self.copy_text(txt);
                    let mut rich = false;
                    if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
                        if let Some(ed) = pv.edit_buf.as_mut() { ed.cut_selection(); }
                        sync_dirty(pv);
                        rich = pv.is_page() && !pv.written;
                        if !rich { ensure_cursor_visible(pv); }
                    }
                    if rich { self.files_rich_sync(); }
                    self.files_say("Cut selection.".into());
                }
            }
            return true;
        }
        if ctrl && !alt && self.files_rich_live() && !event.repeat {
            if let Some(fmt) = match (shift, letter) {
                (false, Some('b')) => Some(MdFmt::Bold),
                (false, Some('i')) => Some(MdFmt::Italic),
                (true, Some('s')) => Some(MdFmt::Strike),
                (true, Some('c')) => Some(MdFmt::Code),
                (false, Some('k')) => Some(MdFmt::Link),
                _ => None,
            } {
                self.files_rich_apply(fmt);
                return true;
            }
        }
        if alt {
            return true;
        }
        let mut note = None;
        let mut rich = false;
        let preedit_empty = self.preedit.is_empty();
        if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
            rich = pv.is_page() && !pv.written;
            let cols = if rich { pv.rich_geom.cols.max(16) } else if pv.edit_geom.cols >= 16 { pv.edit_geom.cols } else { 80 };
            let vis = (if rich { pv.rich_geom.vis_rows } else { pv.edit_geom.vis_rows }).max(1) as isize;
            if let Some(ed) = pv.edit_buf.as_mut() {
                match &event.logical_key {
                    _ if ctrl && !shift && letter == Some('a') => ed.select_all(),
                    _ if ctrl && letter == Some('z') => {
                        if !event.repeat {
                            if shift { ed.redo(); } else { ed.undo(); }
                        }
                    }
                    _ if ctrl && !shift && letter == Some('y') => {
                        if !event.repeat { ed.redo(); }
                    }
                    _ if ctrl && !shift && letter == Some('k') => { let _ = ed.kill_to_end(); }
                    Key::Named(NamedKey::Backspace) if ctrl => { let _ = ed.delete_word_back(); }
                    Key::Named(NamedKey::Backspace) => { let _ = ed.backspace(); }
                    Key::Named(NamedKey::Delete) => { let _ = ed.delete(); }
                    Key::Named(NamedKey::Enter) if !ctrl => { let _ = ed.put("\n"); }
                    Key::Named(NamedKey::Tab) if !ctrl && !shift => { let _ = ed.put("\t"); }
                    Key::Named(NamedKey::ArrowLeft) => ed.move_cursor(shift, if ctrl { Move::WordLeft } else { Move::Left }),
                    Key::Named(NamedKey::ArrowRight) => ed.move_cursor(shift, if ctrl { Move::WordRight } else { Move::Right }),
                    Key::Named(NamedKey::ArrowUp) => {
                        let rows = if rich { super::files_rich::wrap_rich_edit_rows(ed.text(), cols) } else { wrap_edit_rows(ed.text(), cols) };
                        move_visual_row(ed, &rows, -1, shift);
                    }
                    Key::Named(NamedKey::ArrowDown) => {
                        let rows = if rich { super::files_rich::wrap_rich_edit_rows(ed.text(), cols) } else { wrap_edit_rows(ed.text(), cols) };
                        move_visual_row(ed, &rows, 1, shift);
                    }
                    Key::Named(NamedKey::PageUp) => {
                        let rows = if rich { super::files_rich::wrap_rich_edit_rows(ed.text(), cols) } else { wrap_edit_rows(ed.text(), cols) };
                        move_visual_row(ed, &rows, -vis, shift);
                    }
                    Key::Named(NamedKey::PageDown) => {
                        let rows = if rich { super::files_rich::wrap_rich_edit_rows(ed.text(), cols) } else { wrap_edit_rows(ed.text(), cols) };
                        move_visual_row(ed, &rows, vis, shift);
                    }
                    Key::Named(NamedKey::Home) => {
                        let rows = if rich { super::files_rich::wrap_rich_edit_rows(ed.text(), cols) } else { wrap_edit_rows(ed.text(), cols) };
                        let target = if ctrl { 0 } else { rows[row_of_byte(&rows, ed.cursor())].start };
                        step_to_byte(ed, target, shift);
                    }
                    Key::Named(NamedKey::End) => {
                        let rows = if rich { super::files_rich::wrap_rich_edit_rows(ed.text(), cols) } else { wrap_edit_rows(ed.text(), cols) };
                        let target = if ctrl { ed.text().len() } else { rows[row_of_byte(&rows, ed.cursor())].end };
                        step_to_byte(ed, target, shift);
                    }
                    _ if !ctrl && preedit_empty => {
                        if let Some(txt) = &event.text {
                            if !txt.chars().any(char::is_control) {
                                let _ = ed.put(txt);
                            }
                        }
                    }
                    _ => {}
                }
                note = ed.take_note();
            }
            sync_dirty(pv);
            pv.edit_warn_esc = false;
            if !rich {
                ensure_cursor_visible(pv);
            }
        }
        if rich {
            self.files_rich_sync();
        }
        if let Some(msg) = note {
            self.files_say(msg);
        }
        self.dirty = true;
        true
    }

    pub(crate) fn files_edit_mouse_press(&mut self, x: f32, y: f32) -> bool {
        if self.files_rich_mouse_press(x, y) { return true; }
        let shift = self.ui.mods.shift_key();
        let cw = (self.char_w() * self.ui.scale.max(1.0)).max(1.0);
        let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()).filter(|pv| pv.editing) else {
            return false;
        };
        let Some([x0, y0, x1, y1]) = pv.edit_geom.rect else { return false };
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return false;
        }
        let rh = pv.edit_geom.row_h.max(1.0);
        let cols = pv.edit_geom.cols.max(8);
        let text_x = pv.edit_geom.text_x;
        let vis_idx = ((y - y0) / rh).floor().max(0.0) as usize;
        let row_idx = pv.edit_top + vis_idx;
        let rel_x = (x - text_x).max(0.0);
        if let Some(ed) = pv.edit_buf.as_mut() {
            let rows = wrap_edit_rows(ed.text(), cols);
            let idx = row_idx.min(rows.len().saturating_sub(1));
            let row = rows[idx];
            let target = match pv.edit_geom.row_spans.iter().find(|rs| rs.row_idx == idx && rs.start == row.start && rs.end == row.end) {
                Some(rs) => row.start + raw_byte_at_x(&ed.text()[row.start..row.end], rel_x, &rs.spans),
                None => byte_at_cell(ed.text(), row, (rel_x / cw).round() as usize),
            };
            step_to_byte(ed, target, shift);
        }
        pv.edit_geom.dragging = true;
        self.dirty = true;
        true
    }

    pub(crate) fn files_edit_mouse_drag(&mut self, x: f32, y: f32) -> bool {
        if self.files_rich_mouse_drag(x, y) { return true; }
        let cw = (self.char_w() * self.ui.scale.max(1.0)).max(1.0);
        let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()).filter(|pv| pv.editing && pv.edit_geom.dragging) else {
            return false;
        };
        let Some([_, y0, _, _]) = pv.edit_geom.rect else { return false };
        let rh = pv.edit_geom.row_h.max(1.0);
        let cols = pv.edit_geom.cols.max(8);
        let text_x = pv.edit_geom.text_x;
        let vis_idx = ((y - y0) / rh).floor().max(0.0) as usize;
        let row_idx = pv.edit_top + vis_idx;
        let rel_x = (x - text_x).max(0.0);
        if let Some(ed) = pv.edit_buf.as_mut() {
            let rows = wrap_edit_rows(ed.text(), cols);
            let idx = row_idx.min(rows.len().saturating_sub(1));
            let row = rows[idx];
            let target = match pv.edit_geom.row_spans.iter().find(|rs| rs.row_idx == idx && rs.start == row.start && rs.end == row.end) {
                Some(rs) => row.start + raw_byte_at_x(&ed.text()[row.start..row.end], rel_x, &rs.spans),
                None => byte_at_cell(ed.text(), row, (rel_x / cw).round() as usize),
            };
            step_to_byte(ed, target, true);
        }
        ensure_cursor_visible(pv);
        self.dirty = true;
        true
    }

    pub(crate) fn files_edit_mouse_release(&mut self) -> bool {
        let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()).filter(|pv| pv.editing && (pv.edit_geom.dragging || pv.rich_geom.dragging)) else { return false; };
        pv.edit_geom.dragging = false;
        pv.rich_geom.dragging = false;
        true
    }

    /// Paints the monospace in-place file editor canvas inside the preview body area.
    pub(super) fn files_edit_paint(
        &mut self,
        buf: &mut [u32],
        dims: (usize, usize, usize),
        body: (f32, f32),
        s: f32,
        spots: &mut Vec<(FileSpot, [f32; 4])>,
    ) {
        let (width, height, list_w) = dims;
        let cw = (self.char_w() * s).max(1.0);
        let line_h = self.line_range(0).map_or(self.line_h() * s, |b| (b.1 - b.0).max(1.0));
        let bar_w = BAR * s;
        let canvas_x0 = list_w as f32 + 1.0;
        let canvas_x1 = width as f32 - bar_w;
        let gutter_w = (5.0 * cw).ceil() + 8.0 * s;
        let text_x_i = (canvas_x0 + gutter_w + 6.0 * s).min(canvas_x1 - 2.0 * cw).floor();
        let text_w = (canvas_x1 - text_x_i - 6.0 * s).max(8.0 * cw);
        let cols = (text_w / cw).floor().max(8.0) as usize;
        let vis_rows = ((body.1 - body.0) / line_h).floor().max(1.0) as usize;
        let preedit = self.preedit.clone();

        let (rows, top, cursor, sel, total_rows, text) = {
            let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) else { return };
            pv.edit_geom.rect = Some([canvas_x0, body.0, canvas_x1, body.1]);
            pv.edit_geom.text_x = text_x_i;
            pv.edit_geom.row_h = line_h;
            pv.edit_geom.cols = cols;
            pv.edit_geom.vis_rows = vis_rows;
            let Some(ed) = pv.edit_buf.as_ref() else { return };
            let rows = wrap_edit_rows(ed.text(), cols);
            let total_rows = rows.len();
            pv.edit_geom.total_rows = total_rows;
            pv.edit_top = pv.edit_top.min(total_rows.saturating_sub(vis_rows));
            (rows, pv.edit_top, ed.cursor(), ed.selection_range(), total_rows, ed.text().to_string())
        };
        let cursor_row = row_of_byte(&rows, cursor);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let label_h = (controls.font_px + 4.0) * controls.scale;
        let air = s.round().max(1.0);

        // Opaque canvas + line-number gutter
        controls::fill(buf, width, height, [canvas_x0, body.0, width as f32, body.1], BACKGROUND);
        controls::fill(buf, width, height, [canvas_x0, body.0, canvas_x0 + gutter_w, body.1], GUTTER_BG);
        controls::fill(buf, width, height, [canvas_x0 + gutter_w, body.0, canvas_x0 + gutter_w + air, body.1], RULE);

        let end = (top + vis_rows).min(total_rows);
        let clip_x = (canvas_x1 - 2.0 * s) as i32;
        let mut painted_spans = Vec::with_capacity(end.saturating_sub(top));
        for (slot, row_idx) in (top..end).enumerate() {
            let row = rows[row_idx];
            let y0 = body.0 + slot as f32 * line_h;
            let y1 = (y0 + line_h).min(body.1);
            let ty = y0 + (y1 - y0 - label_h) * 0.5;
            if row_idx == cursor_row {
                controls::fill(buf, width, height, [canvas_x0 + gutter_w + air, y0, canvas_x1, y1], ACTIVE_LINE_BG);
            }
            if row.first_of_line {
                let num = format!("{:>4}", row.line_no);
                controls.draw_dressed(fs, swash, buf, width, height, (canvas_x0 + 4.0 * s).floor(), ty, (canvas_x0 + gutter_w - 4.0 * s) as i32, &num, PLAIN_DRESS, Color(DIM));
            }
            let raw_slice = &text[row.start..row.end];
            let has_preedit = row_idx == cursor_row && !preedit.is_empty();
            let (spans, line_w) = if !raw_slice.is_empty() {
                let expanded = expand_tabs(raw_slice);
                controls.dressed_glyph_spans(fs, &expanded, PLAIN_DRESS)
            } else {
                (Vec::new(), 0.0)
            };
            if let Some((sel_lo, sel_hi)) = sel {
                let (r_lo, r_hi) = (sel_lo.max(row.start), sel_hi.min(row.end));
                let spans_nl = sel_lo <= row.end && sel_hi > row.end && text.as_bytes().get(row.end) == Some(&b'\n');
                if r_lo < r_hi || spans_nl {
                    let sx0 = text_x_i + x_of_raw_byte(raw_slice, r_lo - row.start, &spans, line_w);
                    let base_x1 = if r_lo < r_hi {
                        text_x_i + x_of_raw_byte(raw_slice, r_hi - row.start, &spans, line_w)
                    } else {
                        sx0
                    };
                    let sx1 = (base_x1 + if spans_nl { 4.0 * s } else { 0.0 }).min(canvas_x1);
                    controls::fill(buf, width, height, [sx0, y0, sx1, y1], SEL_BG);
                }
            }
            if has_preedit {
                let rel_cur = cursor.saturating_sub(row.start).min(raw_slice.len());
                let before = expand_tabs(&raw_slice[..rel_cur]);
                let after = expand_tabs(&raw_slice[rel_cur..]);
                let bx = if !before.is_empty() {
                    text_x_i + controls.draw_dressed(fs, swash, buf, width, height, text_x_i, ty, clip_x, &before, PLAIN_DRESS, Color(INK))
                } else {
                    text_x_i
                };
                let pw = controls.dressed_width(fs, &preedit, PLAIN_DRESS);
                controls::fill(buf, width, height, [bx, y0, (bx + pw).min(canvas_x1), y1], PREEDIT_BG);
                controls.draw_dressed(fs, swash, buf, width, height, bx, ty, clip_x, &preedit, PLAIN_DRESS, Color(INK));
                controls::fill(buf, width, height, [bx, y1 - 2.0 * air, (bx + pw).min(canvas_x1), y1 - air], PREEDIT_UNDER);
                if !after.is_empty() {
                    controls.draw_dressed(fs, swash, buf, width, height, bx + pw, ty, clip_x, &after, PLAIN_DRESS, Color(INK));
                }
            } else {
                if !raw_slice.is_empty() {
                    let expanded = expand_tabs(raw_slice);
                    controls.draw_dressed(fs, swash, buf, width, height, text_x_i, ty, clip_x, &expanded, PLAIN_DRESS, Color(INK));
                }
                if row_idx == cursor_row {
                    let rel_cur = cursor.saturating_sub(row.start).min(raw_slice.len());
                    let cx = (text_x_i + x_of_raw_byte(raw_slice, rel_cur, &spans, line_w)).min(canvas_x1 - 2.0 * s);
                    controls::fill(buf, width, height, [cx, y0 + air, cx + (1.8 * s).ceil(), y1 - air], CARET_COLOR);
                }
            }
            painted_spans.push(RowSpans { row_idx, start: row.start, end: row.end, spans });
        }
        if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
            pv.edit_geom.row_spans = painted_spans;
        }
        // Scrollbar on the right edge
        self.ui.files_bar.draw(buf, (width, height), [canvas_x1, body.0, width as f32, body.1], Place::lines(top, vis_rows, total_rows), s);
        let _ = spots;
    }

    pub(super) fn files_edit_body_bounds(&self, list_w: usize, width: usize) -> Option<(f32, f32)> {
        let _ = (list_w, width);
        let top = self.line_range(HEAD)?.0;
        let ps = calc_page_size(self.ui.panel_rows);
        let last = self.line_range(HEAD + ps.saturating_sub(1)).map(|r| r.1).unwrap_or(top + self.line_h() * self.ui.scale.max(1.0) * ps as f32);
        Some((top, last))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/files_edit_tests.rs"]
mod tests;

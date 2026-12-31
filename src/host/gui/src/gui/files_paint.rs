//! The files window drawn over its text lines (`M32`), as the Dashboard is (`board_cards.rs`): the text stays the model for the keys, the dump and the tests. On top the buttons back, forward and up and
//! the parts of the path, under them the headings, then a line for each entry with its picture, name, size and the time it was changed, and a bar that says how far down the list is. When the window is
//! too narrow for the columns nothing is painted and the lines show as they are.

use cosmic_text::{Color, SwashCache};
use lico_gui_filelist::{changed, fit, sort_of, Column, Sort};

use super::super::board_ui::{columns, ColSpec};
use super::super::controls::{self, Action, FileSpot, Rect};
use super::super::scrollbar::{Place, BAR};
use super::super::{App, BACKGROUND};
use lico_gui_primitives::icons::{self, Icon};
use super::files_render::{calc_page_size, clip_cols, format_bytes, HEAD};

const FILL: u32 = 0xFF23_2E3E;
const LIT: u32 = 0xFF2C_4A78;
const OVER: u32 = 0xFF1D_2735;
const INK: u32 = 0xFFE0_E0E0;
const DIM: u32 = 0xFF9A_A6B4;
const OFF: u32 = 0xFF4A_5566;

/// The columns in cells: the name takes what the size and the time leave.
const COLS: [ColSpec; 3] = [ColSpec::flex(18), ColSpec::fixed(9, 11), ColSpec::fixed(15, 17)];
/// The cells the picture of an entry takes, before the columns.
const PICTURE: f32 = 3.0;

fn picture(sort: Sort) -> (Icon, u32) {
    match sort {
        Sort::Folder => (Icon::Folder, 0xFF6F_A8E8),
        Sort::Text => (Icon::TextSheet, 0xFFB8_C4D2),
        Sort::Picture => (Icon::Picture, 0xFF7F_C99A),
        Sort::Film => (Icon::Film, 0xFFC7_9AE0),
        Sort::Sound => (Icon::Sound, 0xFFE0_9AC0),
        Sort::Archive => (Icon::Box, 0xFFD9_B36C),
        Sort::Web => (Icon::Browser, 0xFFE0_A070),
        Sort::Program => (Icon::Terminal, 0xFF8E_D0D0),
        Sort::Broken => (Icon::Cross, 0xFFE0_7A6C),
        Sort::Other => (Icon::Sheet, 0xFF9A_A6B4),
    }
}

/// One line of the list, ready to be drawn.
struct Line {
    at: usize,
    y: (f32, f32),
    icon: (Icon, u32),
    name: String,
    size: String,
    changed: String,
    on: bool,
}

impl App {
    pub(crate) fn files_paint(&mut self, buf: &mut [u32], width: usize, height: usize, (list_w, bottom): (usize, f32), s: f32) {
        self.ui.toolbar_geom.files.clear();
        self.ui.files_bar.track = None; // (what is drawn below sets it again)
        if self.files_ref().is_some_and(|ex| ex.preview.is_some()) {
            return self.files_page_paint(buf, width, height, list_w, s);
        }
        let Some(ex) = self.files_ref().filter(|ex| ex.lists()) else { return };
        let cw = self.char_w() * s;
        let (x0, x1) = (list_w as f32 + 4.0 * s, width as f32 - 8.0 * s);
        let cells = ((x1 - x0) / cw).floor().max(0.0) as usize;
        let Some(spans) = columns(cells.saturating_sub(PICTURE as usize + 1), &COLS) else { return };
        let page = calc_page_size(self.ui.panel_rows);
        let (start, end, _, _) = ex.page_window(page);
        let (Some(bar), Some(head)) = (self.line_range(0), self.line_range(1)) else { return };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let name_cells = spans[0].1 - spans[0].0;
        let lines: Vec<Line> = (start..end)
            .filter_map(|i| {
                let (e, y) = (ex.entries.get(i)?, self.line_range(HEAD + i - start)?);
                Some(Line {
                    at: i,
                    y,
                    icon: picture(sort_of(&e.kind, &e.name)),
                    name: clip_cols(&e.name, name_cells.max(20)),
                    size: if e.kind == "file" { format_bytes(e.size) } else { String::new() },
                    changed: changed(e.modified, now, e.modified.map_or(0, lico_util::time::utc_offset)),
                    on: i == ex.cursor,
                })
            })
            .collect();
        let total = ex.entries.len();
        let shown = HEAD + (end - start).max(1);
        let foot = self.line_range(shown + 1);
        let more = if ex.truncated { ", the first 10000 shown" } else { "" };
        let hidden = if self.ui.show_hidden { ", hidden ones too" } else { "" };
        let count = format!("{total} {}{more}{hidden}", if total == 1 { "item" } else { "items" });
        let picked = ex.selected_entry().filter(|e| e.kind == "file").map_or_else(String::new, |e| format!("     {} ({})", clip_cols(&e.name, 40), format_bytes(e.size)));
        let can = [(FileSpot::Back, Icon::Back, ex.trail.can_back()), (FileSpot::Forward, Icon::Forward, ex.trail.can_forward()), (FileSpot::Up, Icon::Up, ex.parent.is_some())];
        let (parts, order, local) = (ex.crumbs(), ex.order, ex.ssh_host.is_none());
        let hover = self.ui.toolbar_geom.file_hover;
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let label_h = (controls.font_px + 4.0) * controls.scale;
        let (pad, air) = ((8.0 * s).round(), s.round().max(1.0));
        let line_h = bar.1 - bar.0;
        let mut spots: Vec<(FileSpot, Rect)> = Vec::new();
        let ty = |y: (f32, f32)| y.0 + (y.1 - y.0 - label_h) * 0.5;
        let veil = |buf: &mut [u32], y: (f32, f32)| controls::fill(buf, width, height, [list_w as f32 + 1.0, y.0, width as f32, y.1], BACKGROUND);

        // the ground under and beside the entries, down to the last lines of the window: a right click there is about the folder; the entries are laid over it
        spots.push((FileSpot::Ground, [list_w as f32 + 1.0, head.1, width as f32, bottom.max(head.1)]));

        // the buttons and the parts of the path
        veil(buf, bar);
        let mut x = x0;
        for (spot, icon, usable) in can {
            let r = [x, bar.0, x + (line_h * 1.3).round(), bar.1 - 2.0 * air];
            let fill = if usable && hover == Some(spot) { LIT } else { FILL };
            controls::fill(buf, width, height, r, fill);
            icons::draw(buf, width, height, icon, r, if usable { INK } else { OFF }, fill);
            if usable {
                spots.push((spot, r));
            }
            x = r[2] + 3.0 * air;
        }
        x += pad;
        let ext_label = "Open folder";
        let ext_w = if local { controls.width(fs, ext_label) + 2.0 * pad } else { 0.0 };
        let crumbs_end = if local { (x1 - ext_w - pad).max(x) } else { x1 };
        let widths: Vec<f32> = parts.iter().map(|c| controls.width(fs, &c.label) + 2.0 * pad).collect();
        let gap = 2.0 * air;
        let cut = controls.width(fs, "\u{2026}") + pad;
        let mut first = fit(&widths, gap, crumbs_end - x);
        if first > 0 {
            first = fit(&widths, gap, crumbs_end - x - cut);
            controls.text(fs, swash, buf, width, height, x, ty(bar), crumbs_end as i32, "\u{2026}", Color(DIM));
            x += cut;
        }
        for (i, part) in parts.iter().enumerate().skip(first) {
            let spot = FileSpot::Crumb(i);
            let r = [x, bar.0, (x + widths[i]).min(crumbs_end), bar.1 - 2.0 * air];
            controls::fill(buf, width, height, r, if i + 1 == parts.len() || hover == Some(spot) { LIT } else { FILL });
            let own = lico_gui_primitives::lang::as_is();
            controls.text(fs, swash, buf, width, height, r[0] + pad, ty(bar) - air, r[2] as i32, &part.label, Color(INK));
            drop(own);
            spots.push((spot, r));
            x = r[2] + gap;
        }
        if local {
            let spot = FileSpot::OpenExternal;
            let r = [(x1 - ext_w).max(crumbs_end), bar.0, x1, bar.1 - 2.0 * air];
            let fill = if hover == Some(spot) { LIT } else { FILL };
            controls::fill(buf, width, height, r, fill);
            controls.text(fs, swash, buf, width, height, r[0] + pad, ty(bar) - air, r[2] as i32, ext_label, Color(INK));
            spots.push((spot, r));
        }

        // the headings: a press orders the list by the column
        let col = |k: usize| (x0 + (PICTURE + spans[k].0 as f32) * cw, x0 + (PICTURE + spans[k].1 as f32) * cw);
        veil(buf, head);
        for (k, (words, column)) in ["Name", "Size", "Changed"].iter().zip(Column::ALL).enumerate() {
            let spot = FileSpot::Heading(k);
            let words = if order.by == column { format!("{words} {}", if order.down { "\u{2193}" } else { "\u{2191}" }) } else { words.to_string() };
            let (from, to) = col(k);
            let at = if k == 1 { to - controls.width(fs, &words) } else { from };
            controls.text(fs, swash, buf, width, height, at, ty(head), to as i32 + 1, &words, Color(if hover == Some(spot) || order.by == column { INK } else { DIM }));
            spots.push((spot, [from, head.0, to, head.1]));
        }
        controls::fill(buf, width, height, [x0, head.1 - air, x1, head.1], FILL);

        for line in &lines {
            let spot = FileSpot::Entry(line.at);
            let r = [x0, line.y.0, x1, line.y.1];
            veil(buf, line.y);
            let ground = if line.on { LIT } else if hover == Some(spot) { OVER } else { BACKGROUND };
            controls::fill(buf, width, height, r, ground);
            let more = line_h * 0.28; // a picture as high as the line is: `draw` leaves a rim inside the box it is given
            icons::draw(buf, width, height, line.icon.0, [x0, r[1] - more, x0 + PICTURE * cw, r[3] + more], line.icon.1, ground);
            let y = ty(line.y);
            let own = lico_gui_primitives::lang::as_is();
            controls.text(fs, swash, buf, width, height, col(0).0, y, col(0).1 as i32, &line.name, Color(INK));
            drop(own);
            let sx = col(1).1 - controls.width(fs, &line.size);
            controls.text(fs, swash, buf, width, height, sx, y, col(1).1 as i32 + 1, &line.size, Color(DIM));
            controls.text(fs, swash, buf, width, height, col(2).0, y, x1 as i32, &line.changed, Color(DIM));
            spots.push((spot, r));
        }
        if let (Some(from), Some(to)) = (lines.first().map(|l| l.y.0), lines.last().map(|l| l.y.1)) {
            self.ui.files_bar.draw(buf, (width, height), [width as f32 - BAR * s, from, width as f32, to], Place::lines(start, page, total), s);
        }
        if let Some(foot) = foot {
            veil(buf, foot);
            controls.text(fs, swash, buf, width, height, x0, ty(foot), x1 as i32, &format!("{count}{picked}"), Color(DIM));
        }
        for (spot, rect) in &spots {
            controls.target(*rect, Action::Files(*spot));
        }
        self.ui.toolbar_geom.files = spots;
    }
}

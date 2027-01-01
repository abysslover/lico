//! In-place rich Markdown live-preview editor and formatting toolbar (`M33-P103`).
//! Active whenever a Markdown file is shown as a page (`pv.is_page() && !pv.written`).
//! Inactive blocks render verbatim from `pv.shape.rows`; only the block containing the caret
//! swaps inline to editable source text with matching heading/quote/code chrome.

use cosmic_text::{Color, SwashCache};
use lico_gui_editor::MAX_TEXT;
use lico_gui_primitives::controls::{self, Dress, FileSpot, MdFmt, Rect};
use lico_markdown::{Ground, Ink, Page, Parsed};

use super::super::scrollbar::{Place, BAR};
use super::super::App;
use super::super::BACKGROUND;
use super::files_edit::{
    byte_at_cell, cell_w, expand_tabs, raw_byte_at_x, step_to_byte, sync_dirty, x_of_raw_byte,
    EditRow, RowSpans, ACTIVE_LINE_BG, CARET_COLOR, INK, PREEDIT_BG, PREEDIT_UNDER, RULE, SEL_BG,
};
use super::files_page::cells;
use super::files_render::HEAD;
use super::files_ui::FilePreview;

#[path = "files_rich_fmt.rs"]
mod fmt;

use fmt::*;

const TOOLBAR_BG: u32 = 0xFF19_212C;
const BTN_BG: u32 = 0xFF23_2E3E;
const BTN_ACTIVE_BG: u32 = 0xFF2C_4A78;
const BTN_HOVER_BG: u32 = 0xFF33_5485;
const BTN_OFF_BG: u32 = 0xFF1D_2632;
const OFF_INK: u32 = 0xFF60_6D7C;
const FILL: u32 = 0xFF23_2E3E;
const BESIDE: u32 = 0xFF4A_5D78;
const CODE_BG: u32 = 0xFF1A_222D;
const CODE_INK: u32 = 0xFFD9_B98C;

const TOOLBAR_GROUPS: &[&[MdFmt]] = &[
    &[MdFmt::H1, MdFmt::H2, MdFmt::H3],
    &[MdFmt::Bold, MdFmt::Italic, MdFmt::Strike, MdFmt::Code],
    &[MdFmt::Quote, MdFmt::Bullet, MdFmt::Ordered, MdFmt::Check],
    &[MdFmt::Link, MdFmt::Rule],
    &[MdFmt::Undo, MdFmt::Redo],
];

/// Display entry in the live-preview editor: either an inactive rendered row from `shape.rows`
/// or an editable wrapped source row belonging to the active caret block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RichRow {
    Rendered { shape_idx: usize, line: usize },
    Active {
        edit: EditRow,
        large: u16,
        bold: bool,
        quote_bar: bool,
        code_bg: bool,
    },
}

/// Cached layout geometry from the most recent `files_rich_paint` pass.
#[derive(Clone, Debug, Default)]
pub(crate) struct RichGeom {
    pub rect: Option<Rect>,
    pub text_x: f32,
    pub x1: f32,
    pub row_h: f32,
    pub cols: usize,
    pub vis_rows: usize,
    pub total_rows: usize,
    pub dragging: bool,
    pub rows: Vec<RichRow>,
    /// Per-shape-row visual width in pixels (fallback for proportional click mapping).
    pub rendered_w: Vec<f32>,
    /// Exact shaped glyph spans for painted `RichRow::Active` rows (`M33-P108`).
    pub row_spans: Vec<RowSpans>,
}

pub(super) fn md_ink_color(ink: Ink) -> u32 {
    match ink {
        Ink::Plain => INK,
        Ink::Head(_) => 0xFFF4_F6F8,
        Ink::Code => CODE_INK,
        Ink::Link => 0xFF6F_A8E8,
        Ink::Quote => 0xFFA9_B4C0,
        Ink::Mark => 0xFF8F_B4D8,
    }
}

fn line_chrome(line: &str, in_code_fence: bool, in_quote_block: bool) -> (u16, bool, bool, bool) {
    if in_code_fence {
        return (100, false, false, true);
    }
    if let Some((lvl, _)) = heading_prefix_level(line) {
        let large = match lvl {
            1 => 130,
            2 => 115,
            _ => 105,
        };
        return (large, true, false, false);
    }
    let quote_bar = in_quote_block || is_quote_line(line);
    (100, false, quote_bar, false)
}

fn wrap_source_line(
    text: &str,
    line_idx: usize,
    start: usize,
    end: usize,
    limit: usize,
    chrome: (u16, bool, bool, bool),
) -> Vec<RichRow> {
    let (large, bold, quote_bar, code_bg) = chrome;
    let eff_limit = if large > 100 {
        ((limit as f32) * 100.0 / large as f32).floor().max(8.0) as usize
    } else {
        limit.max(8)
    };
    let mut rows = Vec::new();
    let (mut seg_start, mut used, mut first) = (start, 0usize, true);
    for (rel, c) in text[start..end].char_indices() {
        let i = start + rel;
        let w = cell_w(c);
        if used + w > eff_limit && i > seg_start {
            rows.push(RichRow::Active {
                edit: EditRow { start: seg_start, end: i, line_no: line_idx + 1, first_of_line: first },
                large,
                bold,
                quote_bar,
                code_bg,
            });
            seg_start = i;
            used = 0;
            first = false;
        }
        used += w;
    }
    rows.push(RichRow::Active {
        edit: EditRow { start: seg_start, end, line_no: line_idx + 1, first_of_line: first },
        large,
        bold,
        quote_bar,
        code_bg,
    });
    rows
}

fn is_fence_span(lines: &[(usize, usize)], text: &str, a_start: usize, a_end: usize) -> bool {
    if a_end <= a_start {
        return false;
    }
    let first = lines.get(a_start).map_or("", |(s, e)| text[*s..*e].trim_start());
    first.starts_with("```") || first.starts_with("~~~")
}

/// Builds the merged sequence of inactive styled `shape.rows` and active editable source rows.
pub(super) fn build_rich_rows(
    text: &str,
    cursor: usize,
    parsed: Option<&Parsed>,
    shape: &Page,
    cols: usize,
) -> (Vec<RichRow>, (usize, usize)) {
    let lines = line_byte_ranges(text);
    let caret_line = line_of_byte(text, cursor).min(lines.len().saturating_sub(1));
    let (mut a_start, mut a_end) = parsed
        .and_then(|ast| ast.block_span_at(caret_line))
        .unwrap_or((caret_line, caret_line + 1));
    a_start = a_start.min(lines.len().saturating_sub(1));
    a_end = a_end.clamp(a_start + 1, lines.len());
    let in_code = is_fence_span(&lines, text, a_start, a_end);
    let in_quote = !in_code
        && lines
            .get(a_start)
            .is_some_and(|(s, e)| text[*s..*e].trim_start().starts_with('>'));

    let mut out = Vec::with_capacity(shape.rows.len() + (a_end - a_start));
    let mut active_emitted = false;
    for (idx, row) in shape.rows.iter().enumerate() {
        if row.line < a_start {
            out.push(RichRow::Rendered { shape_idx: idx, line: row.line });
        } else if row.line >= a_end {
            if !active_emitted {
                push_active_rows(&mut out, text, &lines, (a_start, a_end), cols, (in_code, in_quote));
                active_emitted = true;
            }
            out.push(RichRow::Rendered { shape_idx: idx, line: row.line });
        }
    }
    if !active_emitted {
        push_active_rows(&mut out, text, &lines, (a_start, a_end), cols, (in_code, in_quote));
    }
    (out, (a_start, a_end))
}

fn push_active_rows(
    out: &mut Vec<RichRow>,
    text: &str,
    lines: &[(usize, usize)],
    span: (usize, usize),
    cols: usize,
    flags: (bool, bool),
) {
    let (a_start, a_end) = span;
    let (in_code, in_quote) = flags;
    for line_idx in a_start..a_end {
        let (ls, le) = lines[line_idx];
        let chrome = line_chrome(&text[ls..le], in_code, in_quote);
        out.extend(wrap_source_line(text, line_idx, ls, le, cols, chrome));
    }
}

fn active_row_of_byte(rows: &[RichRow], byte: usize) -> Option<usize> {
    let mut last_match = None;
    for (idx, r) in rows.iter().enumerate() {
        if let RichRow::Active { edit, .. } = r {
            if byte >= edit.start && byte <= edit.end {
                last_match = Some(idx);
                if byte < edit.end || edit.start == edit.end {
                    return Some(idx);
                }
            }
        }
    }
    last_match
}

/// Wraps every line of `text` using the same heading `eff_limit` scaling as `files_rich_paint`.
pub(super) fn wrap_rich_edit_rows(text: &str, cols: usize) -> Vec<EditRow> {
    let lines = line_byte_ranges(text);
    let mut out = Vec::new();
    let mut in_code_fence = false;
    for (line_idx, &(ls, le)) in lines.iter().enumerate() {
        let line = &text[ls..le];
        let trimmed = line.trim_start();
        let is_fence = trimmed.starts_with("```") || trimmed.starts_with("~~~");
        let chrome = line_chrome(line, in_code_fence || is_fence, false);
        for rr in wrap_source_line(text, line_idx, ls, le, cols, chrome) {
            if let RichRow::Active { edit, .. } = rr {
                out.push(edit);
            }
        }
        if is_fence {
            in_code_fence = !in_code_fence;
        }
    }
    if out.is_empty() {
        out.push(EditRow { start: 0, end: 0, line_no: 1, first_of_line: true });
    }
    out
}

/// Maps a horizontal click offset across a rendered Markdown row to a UTF-8 byte offset on its source line.
fn byte_for_rendered_click(
    text: &str,
    line_idx: usize,
    rel_x: f32,
    rendered_w: f32,
    sub_idx: usize,
    sub_count: usize,
) -> usize {
    let lines = line_byte_ranges(text);
    let Some(&(ls, le)) = lines.get(line_idx) else { return text.len() };
    if ls == le {
        return ls;
    }
    let count = sub_count.max(1);
    let lo_frac = (sub_idx as f32 / count as f32).clamp(0.0, 1.0);
    let hi_frac = ((sub_idx + 1) as f32 / count as f32).clamp(0.0, 1.0);
    let within = if rel_x <= 0.0 {
        0.0
    } else if rendered_w <= 1.0 || rel_x >= rendered_w {
        1.0
    } else {
        (rel_x / rendered_w).clamp(0.0, 1.0)
    };
    let ratio = (lo_frac + (hi_frac - lo_frac) * within).clamp(0.0, 1.0);
    let chars: Vec<(usize, char)> = text[ls..le].char_indices().collect();
    if chars.is_empty() {
        return ls;
    }
    let idx = ((ratio * chars.len() as f32).round() as usize).min(chars.len());
    if idx == chars.len() { le } else { ls + chars[idx].0 }
}

fn ensure_rich_cursor_visible(pv: &mut FilePreview) {
    let Some(ed) = pv.edit_buf.as_ref() else { return };
    let Some(shape) = pv.shape.as_ref() else { return };
    let cols = if pv.rich_geom.cols >= 8 { pv.rich_geom.cols } else { 80 };
    let vis = pv.rich_geom.vis_rows.max(1);
    let (rows, _) = build_rich_rows(ed.text(), ed.cursor(), pv.parsed.as_ref(), shape, cols);
    pv.rich_geom.total_rows = rows.len();
    if let Some(at) = active_row_of_byte(&rows, ed.cursor()) {
        if at < pv.edit_top {
            pv.edit_top = at;
        } else if at >= pv.edit_top + vis {
            pv.edit_top = at + 1 - vis;
        }
    }
    pv.edit_top = pv.edit_top.min(rows.len().saturating_sub(vis));
    pv.rich_geom.rows = rows;
}

impl App {
    pub(super) fn files_rich_live(&self) -> bool {
        self.files_ref()
            .and_then(|ex| ex.preview.as_ref())
            .is_some_and(|pv| pv.editing && pv.is_page() && !pv.written)
    }

    /// Keeps `pv.text`, `pv.dirty`, `pv.parsed`, `pv.shape`, and `pv.edit_top` synchronized with `edit_buf`.
    pub(super) fn files_rich_sync(&mut self) {
        let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) else { return };
        if !(pv.editing && pv.is_page() && !pv.written) {
            return;
        }
        let Some(ed) = pv.edit_buf.as_ref() else { return };
        let stamp = ed.stamp();
        if stamp != pv.rich_stamp || pv.shape.is_none() {
            pv.text = ed.text().to_string();
            sync_dirty(pv);
            pv.reparse();
            pv.lay(pv.cols);
            pv.rich_stamp = stamp;
        } else {
            sync_dirty(pv);
        }
        ensure_rich_cursor_visible(pv);
    }

    /// Applies a Markdown formatting action to the active rich-mode editor buffer.
    pub(super) fn files_rich_apply(&mut self, fmt: MdFmt) {
        let applied = {
            let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) else { return };
            if !(pv.editing && pv.is_page() && !pv.written) {
                return;
            }
            let Some(ed) = pv.edit_buf.as_mut() else { return };
            let ok = match fmt {
                MdFmt::Undo => ed.undo(),
                MdFmt::Redo => ed.redo(),
                other => {
                    let Some(fe) = compute_md_fmt(ed.text(), ed.cursor(), ed.selection_range(), other) else {
                        return;
                    };
                    if ed.text().len().saturating_sub(fe.end - fe.start).saturating_add(fe.insert.len()) > MAX_TEXT {
                        false
                    } else {
                        ed.replace_and_select(fe.start, fe.end, &fe.insert, fe.sel_start, fe.sel_end)
                    }
                }
            };
            if ok {
                pv.edit_warn_esc = false;
            }
            ok
        };
        if applied {
            self.files_rich_sync();
            self.dirty = true;
        }
    }

    pub(super) fn files_rich_wheel(&mut self, lines: isize) -> bool {
        let Some(pv) = self
            .files_mut()
            .and_then(|ex| ex.preview.as_mut())
            .filter(|pv| pv.editing && pv.is_page() && !pv.written)
        else {
            return false;
        };
        let vis = pv.rich_geom.vis_rows.max(1);
        let max_top = pv.rich_geom.total_rows.saturating_sub(vis) as isize;
        pv.edit_top = (pv.edit_top as isize).saturating_add(-lines).clamp(0, max_top) as usize;
        self.dirty = true;
        true
    }

    fn rich_hit_byte(pv: &FilePreview, x: f32, y: f32, cw: f32) -> Option<usize> {
        let [x0, y0, x1, y1] = pv.rich_geom.rect?;
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return None;
        }
        let ed = pv.edit_buf.as_ref()?;
        if pv.rich_geom.rows.is_empty() {
            return Some(ed.cursor());
        }
        let rh = pv.rich_geom.row_h.max(1.0);
        let vis_idx = ((y - y0) / rh).floor().max(0.0) as usize;
        let row_idx = (pv.edit_top + vis_idx).min(pv.rich_geom.rows.len().saturating_sub(1));
        let rel_x = (x - pv.rich_geom.text_x).max(0.0);
        match &pv.rich_geom.rows[row_idx] {
            RichRow::Active { edit, large, .. } => {
                let target = match pv.rich_geom.row_spans.iter().find(|rs| rs.row_idx == row_idx && rs.start == edit.start && rs.end == edit.end) {
                    Some(rs) => edit.start + raw_byte_at_x(&ed.text()[edit.start..edit.end], rel_x, &rs.spans),
                    None => {
                        let unit = (cw * (*large as f32) / 100.0).max(1.0);
                        let col = (rel_x / unit).round() as usize;
                        byte_at_cell(ed.text(), *edit, col)
                    }
                };
                Some(target)
            }
            RichRow::Rendered { shape_idx, line } => {
                let rw = pv.rich_geom.rendered_w.get(*shape_idx).copied().unwrap_or(0.0);
                let sub_idx = pv.rich_geom.rows[..row_idx]
                    .iter()
                    .rev()
                    .take_while(|r| matches!(r, RichRow::Rendered { line: l, .. } if l == line))
                    .count();
                let sub_after = pv.rich_geom.rows[row_idx + 1..]
                    .iter()
                    .take_while(|r| matches!(r, RichRow::Rendered { line: l, .. } if l == line))
                    .count();
                let sub_count = sub_idx + 1 + sub_after;
                Some(byte_for_rendered_click(ed.text(), *line, rel_x, rw, sub_idx, sub_count))
            }
        }
    }

    pub(super) fn files_rich_mouse_press(&mut self, x: f32, y: f32) -> bool {
        let shift = self.ui.mods.shift_key();
        let cw = (self.char_w() * self.ui.scale.max(1.0)).max(1.0);
        let target = {
            let Some(pv) = self
                .files_mut()
                .and_then(|ex| ex.preview.as_mut())
                .filter(|pv| pv.editing && pv.is_page() && !pv.written)
            else {
                return false;
            };
            let Some(byte) = Self::rich_hit_byte(pv, x, y, cw) else { return false };
            if let Some(ed) = pv.edit_buf.as_mut() {
                step_to_byte(ed, byte, shift);
            }
            pv.rich_geom.dragging = true;
            byte
        };
        let _ = target;
        self.files_rich_sync();
        self.dirty = true;
        true
    }

    pub(super) fn files_rich_mouse_drag(&mut self, x: f32, y: f32) -> bool {
        let cw = (self.char_w() * self.ui.scale.max(1.0)).max(1.0);
        let moved = {
            let Some(pv) = self
                .files_mut()
                .and_then(|ex| ex.preview.as_mut())
                .filter(|pv| pv.editing && pv.is_page() && !pv.written && pv.rich_geom.dragging)
            else {
                return false;
            };
            let Some([_, y0, _, y1]) = pv.rich_geom.rect else { return false };
            let cy = y.clamp(y0, (y1 - 1.0).max(y0));
            let cx = x.clamp(pv.rich_geom.text_x, (pv.rich_geom.x1 - 1.0).max(pv.rich_geom.text_x));
            let Some(byte) = Self::rich_hit_byte(pv, cx, cy, cw) else { return false };
            if let Some(ed) = pv.edit_buf.as_mut() {
                step_to_byte(ed, byte, true);
            }
            true
        };
        if moved {
            self.files_rich_sync();
            self.dirty = true;
        }
        moved
    }

    /// Paints the Row 1 `.md` formatting toolbar. Disabled (no hit targets) when Edit slide is OFF.
    pub(super) fn files_rich_toolbar_paint(
        &mut self,
        buf: &mut [u32],
        dims: (usize, usize, usize),
        bar: (f32, f32),
        s: f32,
        editing: bool,
        hover: Option<FileSpot>,
        spots: &mut Vec<(FileSpot, Rect)>,
    ) {
        let (width, height, list_w) = dims;
        let x0 = list_w as f32 + 4.0 * s;
        let x1 = width as f32 - 8.0 * s;
        let (active_mask, can_undo, can_redo) = if editing {
            match self.files_ref().and_then(|ex| ex.preview.as_ref()).and_then(|pv| pv.edit_buf.as_ref()) {
                Some(ed) => (active_fmt_mask(ed.text(), ed.cursor()), ed.can_undo(), ed.can_redo()),
                None => (0, false, false),
            }
        } else {
            (0, false, false)
        };
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let label_h = (controls.font_px + 4.0) * controls.scale;
        let air = s.round().max(1.0);
        let pad = (6.0 * s).round();
        let gap = (3.0 * s).round();
        let sep = (7.0 * s).round();
        let y_top = bar.0 + air;
        let y_bot = bar.1 - 2.0 * air;

        controls::fill(buf, width, height, [list_w as f32 + 1.0, bar.0, width as f32, bar.1], TOOLBAR_BG);
        controls::fill(buf, width, height, [list_w as f32 + 1.0, bar.1 - air, width as f32, bar.1], RULE);

        let mut x = x0;
        for (g_idx, group) in TOOLBAR_GROUPS.iter().enumerate() {
            if g_idx > 0 {
                let tick_x = x + (sep * 0.5).floor();
                controls::fill(buf, width, height, [tick_x, y_top + 2.0 * air, tick_x + air, y_bot - 2.0 * air], RULE);
                x += sep;
            }
            for &fmt in *group {
                let dress = Dress {
                    bold: matches!(fmt, MdFmt::H1 | MdFmt::H2 | MdFmt::H3 | MdFmt::Bold),
                    italic: fmt == MdFmt::Italic,
                    large: 100,
                };
                let label = fmt.label();
                let btn_w = (controls.dressed_width(fs, label, dress) + 2.0 * pad).round();
                if x + btn_w > x1 {
                    return;
                }
                let r = [x, y_top, x + btn_w, y_bot];
                let enabled = editing
                    && match fmt {
                        MdFmt::Undo => can_undo,
                        MdFmt::Redo => can_redo,
                        _ => true,
                    };
                let lit = enabled && (active_mask & fmt_bit(fmt) != 0);
                let fill = if !enabled {
                    BTN_OFF_BG
                } else if hover == Some(FileSpot::Fmt(fmt)) {
                    BTN_HOVER_BG
                } else if lit {
                    BTN_ACTIVE_BG
                } else {
                    BTN_BG
                };
                let ink = if !enabled {
                    OFF_INK
                } else if fmt == MdFmt::Code {
                    CODE_INK
                } else {
                    INK
                };
                controls::fill(buf, width, height, r, fill);
                let ty = y_top + (y_bot - y_top - label_h) * 0.5;
                let tx = x + pad;
                let drawn_w = controls.draw_dressed(fs, swash, buf, width, height, tx, ty, r[2] as i32, label, dress, Color(ink));
                if fmt == MdFmt::Strike {
                    let mid = ((y_top + y_bot) * 0.5).round();
                    controls::fill(buf, width, height, [tx, mid, (tx + drawn_w).min(r[2]), mid + air], ink);
                }
                if editing {
                    spots.push((FileSpot::Fmt(fmt), r));
                }
                x = r[2] + gap;
            }
        }
    }

    /// Paints the in-place rich Markdown live-preview canvas inside the preview body area.
    pub(super) fn files_rich_paint(
        &mut self,
        buf: &mut [u32],
        dims: (usize, usize, usize),
        body: (f32, f32),
        s: f32,
        spots: &mut Vec<(FileSpot, Rect)>,
    ) {
        let (width, height, list_w) = dims;
        let cw = (self.char_w() * s).max(1.0);
        let line_h = self.line_range(HEAD).map_or(self.line_h() * s, |b| (b.1 - b.0).max(1.0));
        let bar_w = BAR * s;
        let canvas_x0 = list_w as f32 + 1.0;
        let text_x_i = (list_w as f32 + 4.0 * s).floor();
        let canvas_x1 = width as f32 - bar_w;
        let x1 = canvas_x1 - 6.0 * s;
        let cols = ((x1 - text_x_i).max(8.0 * cw) / cw).floor().max(8.0) as usize;
        let vis_rows = ((body.1 - body.0) / line_h).floor().max(1.0) as usize;
        let preedit = self.preedit.clone();
        let hover = self.ui.toolbar_geom.file_hover;

        // Sync AST/layout before drawing if buffer stamp moved (e.g. external test mutation).
        let need_sync = self
            .files_ref()
            .and_then(|ex| ex.preview.as_ref())
            .is_some_and(|pv| pv.edit_buf.as_ref().is_some_and(|ed| ed.stamp() != pv.rich_stamp || pv.shape.is_none()));
        if need_sync {
            if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
                if let Some(ed) = pv.edit_buf.as_ref() {
                    pv.text = ed.text().to_string();
                    pv.rich_stamp = ed.stamp();
                }
                sync_dirty(pv);
                pv.reparse();
                pv.lay(pv.cols);
            }
        }

        let (rows, top, cursor, sel, total_rows, text, shape_len) = {
            let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) else { return };
            let (Some(ed), Some(shape)) = (pv.edit_buf.as_ref(), pv.shape.as_ref()) else { return };
            let (rows, _) = build_rich_rows(ed.text(), ed.cursor(), pv.parsed.as_ref(), shape, cols);
            let total_rows = rows.len();
            pv.edit_top = pv.edit_top.min(total_rows.saturating_sub(vis_rows));
            pv.rich_geom.rect = Some([canvas_x0, body.0, canvas_x1, body.1]);
            pv.rich_geom.text_x = text_x_i;
            pv.rich_geom.x1 = x1;
            pv.rich_geom.row_h = line_h;
            pv.rich_geom.cols = cols;
            pv.rich_geom.vis_rows = vis_rows;
            pv.rich_geom.total_rows = total_rows;
            pv.rich_geom.rows = rows.clone();
            (rows, pv.edit_top, ed.cursor(), ed.selection_range(), total_rows, ed.text().to_string(), shape.rows.len())
        };
        let cursor_row = active_row_of_byte(&rows, cursor);
        let mut rendered_w = vec![0.0f32; shape_len];
        let mut painted_spans = Vec::new();

        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let label_h = (controls.font_px + 4.0) * controls.scale;
        let air = s.round().max(1.0);
        let clip_x = x1 as i32;

        controls::fill(buf, width, height, [canvas_x0, body.0, width as f32, body.1], BACKGROUND);
        let shape = self
            .ui
            .panel
            .as_ref()
            .filter(|p| p.step == super::Step::Files)
            .and_then(|p| p.files.as_ref()?.preview.as_ref()?.shape.as_ref());

        let end = (top + vis_rows).min(total_rows);
        for (slot, row_idx) in (top..end).enumerate() {
            let y0 = body.0 + slot as f32 * line_h;
            let y1 = (y0 + line_h).min(body.1);
            match &rows[row_idx] {
                RichRow::Rendered { shape_idx, .. } => {
                    let Some(row) = shape.and_then(|sh| sh.rows.get(*shape_idx)) else { continue };
                    let across = |from: usize, to: usize| [text_x_i + from as f32 * cw, y0, (text_x_i + to as f32 * cw).min(x1), y1];
                    if row.ground != Ground::Bare {
                        controls::fill(buf, width, height, across(row.from, row.to), if row.ground == Ground::Code { CODE_BG } else { FILL });
                    }
                    for bar in &row.bars {
                        let bx = text_x_i + (*bar as f32 + 0.3) * cw;
                        controls::fill(buf, width, height, [bx, y0, bx + 3.0 * air, y1], BESIDE);
                    }
                    if row.under {
                        let r = across(row.from, row.to);
                        let at = if row.pieces.is_empty() && row.ground == Ground::Bare { ((y0 + y1) * 0.5).round() } else { y1 - air };
                        controls::fill(buf, width, height, [r[0], at, r[2], at + air], RULE);
                    }
                    let unit = cw * row.large as f32 / 100.0;
                    let tall = label_h * row.large as f32 / 100.0;
                    let ty = y0 + (y1 - y0 - tall) * 0.5;
                    let (mut pen, mut cell) = (text_x_i, 0usize);
                    for p in &row.pieces {
                        let px = if cell > 0 && p.at == cell { pen } else { text_x_i + p.at as f32 * unit };
                        let dress = Dress { bold: p.style.bold, italic: p.style.italic, large: row.large };
                        let ink = md_ink_color(p.style.ink);
                        if p.style.ink == Ink::Code && row.ground == Ground::Bare {
                            let pw = controls.dressed_width(fs, &p.text, dress);
                            let rx = (px + pw).min(x1);
                            controls::fill(buf, width, height, [px - air, y0 + 2.0 * air, rx + air, y1 - 2.0 * air], CODE_BG);
                        }
                        let w = controls.draw_dressed(fs, swash, buf, width, height, px, ty, clip_x, &p.text, dress, Color(ink));
                        let r = [px, y0, (px + w).min(x1), y1];
                        if p.style.link.is_some() {
                            let thick = if p.style.link.is_some_and(|n| hover == Some(FileSpot::Link(n))) { 2.0 * air } else { air };
                            controls::fill(buf, width, height, [px, y1 - 2.0 * air, r[2], y1 - 2.0 * air + thick], ink);
                        }
                        if p.style.struck {
                            let mid = ((y0 + y1) * 0.5).round();
                            controls::fill(buf, width, height, [px, mid, r[2], mid + air], ink);
                        }
                        (pen, cell) = (px + w, p.at + p.text.chars().map(cells).sum::<usize>());
                    }
                    if let Some(slot_w) = rendered_w.get_mut(*shape_idx) {
                        *slot_w = (pen - text_x_i).max(0.0);
                    }
                }
                RichRow::Active { edit, large, bold, quote_bar, code_bg } => {
                    if *code_bg {
                        controls::fill(buf, width, height, [text_x_i, y0, x1, y1], CODE_BG);
                    } else if cursor_row == Some(row_idx) {
                        controls::fill(buf, width, height, [canvas_x0, y0, canvas_x1, y1], ACTIVE_LINE_BG);
                    }
                    if *quote_bar {
                        let bx = text_x_i + 0.3 * cw;
                        controls::fill(buf, width, height, [bx, y0, bx + 3.0 * air, y1], BESIDE);
                    }
                    let tall = label_h * (*large as f32) / 100.0;
                    let ty = y0 + (y1 - y0 - tall) * 0.5;
                    let dress = Dress { bold: *bold, italic: false, large: *large };
                    let raw = &text[edit.start..edit.end];
                    let has_preedit = cursor_row == Some(row_idx) && !preedit.is_empty();
                    let (spans, line_w) = if !raw.is_empty() {
                        let expanded = expand_tabs(raw);
                        controls.dressed_glyph_spans(fs, &expanded, dress)
                    } else {
                        (Vec::new(), 0.0)
                    };
                    if let Some((sel_lo, sel_hi)) = sel {
                        let (r_lo, r_hi) = (sel_lo.max(edit.start), sel_hi.min(edit.end));
                        let spans_nl = sel_lo <= edit.end && sel_hi > edit.end && text.as_bytes().get(edit.end) == Some(&b'\n');
                        if r_lo < r_hi || spans_nl {
                            let sx0 = text_x_i + x_of_raw_byte(raw, r_lo - edit.start, &spans, line_w);
                            let base_x1 = if r_lo < r_hi {
                                text_x_i + x_of_raw_byte(raw, r_hi - edit.start, &spans, line_w)
                            } else {
                                sx0
                            };
                            let sx1 = (base_x1 + if spans_nl { 4.0 * s } else { 0.0 }).min(canvas_x1);
                            controls::fill(buf, width, height, [sx0, y0, sx1, y1], SEL_BG);
                        }
                    }
                    let ink = if *code_bg { CODE_INK } else { INK };
                    if has_preedit {
                        let rel_cur = cursor.saturating_sub(edit.start).min(raw.len());
                        let before = expand_tabs(&raw[..rel_cur]);
                        let after = expand_tabs(&raw[rel_cur..]);
                        let bx = if !before.is_empty() {
                            text_x_i + controls.draw_dressed(fs, swash, buf, width, height, text_x_i, ty, clip_x, &before, dress, Color(ink))
                        } else {
                            text_x_i
                        };
                        let pw = controls.dressed_width(fs, &preedit, dress);
                        controls::fill(buf, width, height, [bx, y0, (bx + pw).min(canvas_x1), y1], PREEDIT_BG);
                        controls.draw_dressed(fs, swash, buf, width, height, bx, ty, clip_x, &preedit, dress, Color(INK));
                        controls::fill(buf, width, height, [bx, y1 - 2.0 * air, (bx + pw).min(canvas_x1), y1 - air], PREEDIT_UNDER);
                        if !after.is_empty() {
                            controls.draw_dressed(fs, swash, buf, width, height, bx + pw, ty, clip_x, &after, dress, Color(ink));
                        }
                    } else {
                        if !raw.is_empty() {
                            let expanded = expand_tabs(raw);
                            controls.draw_dressed(fs, swash, buf, width, height, text_x_i, ty, clip_x, &expanded, dress, Color(ink));
                        }
                        if cursor_row == Some(row_idx) {
                            let rel_cur = cursor.saturating_sub(edit.start).min(raw.len());
                            let cx = (text_x_i + x_of_raw_byte(raw, rel_cur, &spans, line_w)).min(canvas_x1 - 2.0 * s);
                            controls::fill(buf, width, height, [cx, y0 + air, cx + (1.8 * s).ceil(), y1 - air], CARET_COLOR);
                        }
                    }
                    painted_spans.push(RowSpans { row_idx, start: edit.start, end: edit.end, spans });
                }
            }
        }
        if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
            pv.rich_geom.rendered_w = rendered_w;
            pv.rich_geom.row_spans = painted_spans;
        }
        self.ui.files_bar.draw(buf, (width, height), [canvas_x1, body.0, width as f32, body.1], Place::lines(top, vis_rows, total_rows), s);
        let _ = spots;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/files_rich_tests.rs"]
mod tests;

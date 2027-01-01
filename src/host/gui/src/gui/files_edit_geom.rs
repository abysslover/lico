//! Pure wrapped-row, tab-expansion, and shaped glyph-span geometry helpers for `files_edit` and `files_rich` (`M33-P108`).

use lico_gui_editor::{hidden, wide};

const TAB_COLS: usize = 4;

/// Visual wrapped row of the file editor buffer: byte range `(start, end)` without trailing `\n`,
/// plus 1-based source line number and whether this row starts that logical line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EditRow {
    pub start: usize,
    pub end: usize,
    pub line_no: usize,
    pub first_of_line: bool,
}

/// Exact shaped glyph spans for one painted wrapped editor row (in `expand_tabs` byte coordinates).
#[derive(Clone, Debug, Default)]
pub(crate) struct RowSpans {
    pub row_idx: usize,
    pub start: usize,
    pub end: usize,
    pub spans: Vec<(usize, usize, f32, f32)>,
}

/// Last painted geometry of the editor canvas for mouse click, drag selection, and wheel clamping.
#[derive(Clone, Debug, Default)]
pub(crate) struct EditGeom {
    pub rect: Option<[f32; 4]>,
    pub text_x: f32,
    pub row_h: f32,
    pub cols: usize,
    pub vis_rows: usize,
    pub total_rows: usize,
    pub dragging: bool,
    pub row_spans: Vec<RowSpans>,
}

pub(in super::super) fn cell_w(c: char) -> usize {
    if c == '\t' {
        TAB_COLS
    } else if hidden(c) {
        0
    } else if wide(c) {
        2
    } else {
        1
    }
}

pub(in super::super) fn expand_tabs(text: &str) -> String {
    if !text.contains('\t') {
        return text.to_string();
    }
    text.replace('\t', "    ")
}

/// Converts a UTF-8 byte offset in `raw` to the corresponding byte offset in `expand_tabs(raw)`.
pub(in super::super) fn expanded_byte_of_raw(raw: &str, rel_byte: usize) -> usize {
    let limit = rel_byte.min(raw.len());
    let mut exp = 0usize;
    for (i, c) in raw.char_indices() {
        if i >= limit {
            break;
        }
        exp += if c == '\t' { TAB_COLS } else { c.len_utf8() };
    }
    exp
}

/// Converts a byte offset in `expand_tabs(raw)` back to a valid UTF-8 char boundary in `raw`,
/// snapping to the tab midpoint.
pub(in super::super) fn raw_byte_of_expanded(raw: &str, exp_byte: usize) -> usize {
    let mut exp = 0usize;
    for (i, c) in raw.char_indices() {
        let len = if c == '\t' { TAB_COLS } else { c.len_utf8() };
        if exp_byte <= exp {
            return i;
        }
        if exp_byte < exp + len {
            return if c == '\t' && exp_byte >= exp + TAB_COLS / 2 {
                i + c.len_utf8()
            } else {
                i
            };
        }
        exp += len;
    }
    raw.len()
}

/// Returns the pixel offset (relative to `text_x_i`) for `rel_byte` inside `raw` using shaped glyph spans.
pub(in super::super) fn x_of_raw_byte(raw: &str, rel_byte: usize, spans: &[(usize, usize, f32, f32)], line_w: f32) -> f32 {
    if rel_byte == 0 || raw.is_empty() || spans.is_empty() {
        return 0.0;
    }
    if rel_byte >= raw.len() {
        return line_w;
    }
    let exp = expanded_byte_of_raw(raw, rel_byte);
    for &(gs, ge, gx0, gx1) in spans {
        if exp <= gs {
            return gx0;
        }
        if exp < ge {
            let frac = (exp - gs) as f32 / (ge - gs).max(1) as f32;
            return gx0 + (gx1 - gx0) * frac;
        }
    }
    line_w
}

/// Returns the closest UTF-8 char-boundary byte offset inside `0..=raw.len()` for horizontal offset `rel_x`.
pub(in super::super) fn raw_byte_at_x(raw: &str, rel_x: f32, spans: &[(usize, usize, f32, f32)]) -> usize {
    if rel_x <= 0.0 || raw.is_empty() || spans.is_empty() {
        return 0;
    }
    for &(gs, _ge, gx0, gx1) in spans {
        let mid = (gx0 + gx1) * 0.5;
        if rel_x < mid {
            return raw_byte_of_expanded(raw, gs);
        }
    }
    raw.len()
}

/// Wraps `text` into visual rows of at most `cols` terminal cells. Always returns at least one row.
pub(in super::super) fn wrap_edit_rows(text: &str, cols: usize) -> Vec<EditRow> {
    let limit = cols.max(8);
    let mut rows = Vec::new();
    let (mut start, mut used, mut line_no, mut first_of_line) = (0usize, 0usize, 1usize, true);
    for (i, c) in text.char_indices() {
        if c == '\n' {
            rows.push(EditRow { start, end: i, line_no, first_of_line });
            start = i + 1;
            used = 0;
            line_no += 1;
            first_of_line = true;
            continue;
        }
        let w = cell_w(c);
        if used + w > limit && i > start {
            rows.push(EditRow { start, end: i, line_no, first_of_line });
            start = i;
            used = 0;
            first_of_line = false;
        }
        used += w;
    }
    rows.push(EditRow { start, end: text.len(), line_no, first_of_line });
    rows
}

pub(in super::super) fn row_of_byte(rows: &[EditRow], byte: usize) -> usize {
    rows.iter().rposition(|r| r.start <= byte).unwrap_or(0)
}

pub(in super::super) fn byte_at_cell(text: &str, row: EditRow, target_col: usize) -> usize {
    let mut col = 0usize;
    for (rel, c) in text[row.start..row.end].char_indices() {
        let w = cell_w(c);
        if target_col < col + (w + 1) / 2 {
            return row.start + rel;
        }
        col += w;
    }
    row.end
}

pub(in super::super) fn cell_of_byte(text: &str, row: EditRow, byte: usize) -> usize {
    let clamped = byte.clamp(row.start, row.end);
    text[row.start..clamped].chars().map(cell_w).sum()
}

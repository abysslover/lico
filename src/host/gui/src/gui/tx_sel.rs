//! Pure character-range selection geometry, hit-testing, extraction, and copy-flash formatting for the transcript view.

use std::ops::Range;

use cosmic_text::{Buffer, LayoutRun};

use super::block_fold::Entry;
use super::transcript::{ROLE_BLOCK_FOLDED, ROLE_TOOL_FOLDED, ROLE_TOOL_HEAD};

/// UTF-8 byte offset into the logical visible text of raw transcript line `raw`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SelPos {
    pub raw: usize,
    pub byte: usize,
}

/// Directed character selection between `anchor` (press point) and `head` (current pointer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub anchor: SelPos,
    pub head: SelPos,
}

impl TextRange {
    pub fn ordered(&self) -> (SelPos, SelPos) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn raw_span(&self) -> (usize, usize) {
        let (lo, hi) = self.ordered();
        (lo.raw, hi.raw)
    }
}

/// Layout metadata for one `cosmic_text` visual row of a transcript entry on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TxRowMeta {
    pub line_i: usize,
    pub y0: f32,
    pub y1: f32,
    pub raw: usize,
    pub role: u16,
    pub piece_base: usize,
    pub piece_len: usize,
    pub run_start: usize,
    pub run_end: usize,
    pub ox: f32,
    pub text_w: f32,
}

impl TxRowMeta {
    pub fn start_pos(&self) -> SelPos {
        SelPos { raw: self.raw, byte: self.piece_base + self.run_start }
    }

    pub fn end_pos(&self) -> SelPos {
        SelPos { raw: self.raw, byte: self.piece_base + self.run_end }
    }
}

/// Clamps `byte` downward to a valid UTF-8 character boundary within `text`.
pub fn clamp_char_boundary(text: &str, byte: usize) -> usize {
    let mut b = byte.min(text.len());
    while b > 0 && !text.is_char_boundary(b) {
        b -= 1;
    }
    b
}

/// Computes `(piece_base, piece_len)` in the logical line for each entry in `range`, handling `long_line::split` consumed spaces.
pub fn piece_bases<'a>(entries: &[Entry], range: Range<usize>, logical: impl Fn(usize, &str, u16) -> Option<&'a str>) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(range.len());
    for at in range {
        let entry = &entries[at];
        let raw = entry.0;
        let first = entries[..at].iter().rposition(|e| e.0 != raw).map_or(0, |before| before + 1);
        let full = logical(raw, &entry.2, entry.3);
        let mut offset = 0usize;
        for piece in &entries[first..at] {
            offset += piece.2.len();
            if let Some(text) = full {
                if text.get(offset..).is_some_and(|rest| rest.starts_with(' ')) {
                    offset += 1;
                }
            }
        }
        out.push((offset, entry.2.len()));
    }
    out
}

/// Screen-space geometry and slice bounds passed to `build_rows`.
#[derive(Clone, Copy, Debug)]
pub struct TxLayoutGeom {
    pub first: usize,
    pub end: usize,
    pub base: usize,
    pub ox: f32,
    pub oy: f32,
    pub text_w: f32,
}

/// Builds per-visual-run metadata for transcript lines described by `geom`.
pub fn build_rows(buffer: &Buffer, lines: &[Entry], geom: TxLayoutGeom, bases: &[(usize, usize)]) -> Vec<TxRowMeta> {
    let mut rows = Vec::new();
    for run in buffer.layout_runs() {
        if run.line_i < geom.base {
            continue;
        }
        let rel = run.line_i - geom.base;
        let idx = geom.first + rel;
        if idx >= geom.end {
            continue;
        }
        let entry = &lines[idx];
        let (piece_base, piece_len) = bases.get(rel).copied().unwrap_or((0, entry.2.len()));
        let (run_start, run_end) = run_byte_span(&run, piece_len);
        rows.push(TxRowMeta {
            line_i: run.line_i,
            y0: run.line_top + geom.oy,
            y1: run.line_top + run.line_height + geom.oy,
            raw: entry.0,
            role: entry.3,
            piece_base,
            piece_len,
            run_start,
            run_end,
            ox: geom.ox,
            text_w: geom.text_w.max(0.0),
        });
    }
    rows
}

fn run_byte_span(run: &LayoutRun<'_>, piece_len: usize) -> (usize, usize) {
    let mut lo = usize::MAX;
    let mut hi = 0usize;
    for g in run.glyphs {
        lo = lo.min(g.start);
        hi = hi.max(g.end);
    }
    if lo == usize::MAX {
        return (0, 0);
    }
    let lo = clamp_char_boundary(run.text, lo.min(piece_len));
    let hi = clamp_char_boundary(run.text, hi.min(piece_len)).max(lo);
    (lo, hi)
}

fn find_layout_run<'a>(buffer: &'a Buffer, row: &TxRowMeta) -> Option<LayoutRun<'a>> {
    buffer.layout_runs().find(|run| {
        if run.line_i != row.line_i {
            return false;
        }
        let (rs, re) = run_byte_span(run, row.piece_len);
        rs == row.run_start && re == row.run_end
    })
}

fn pick_row(rows: &[TxRowMeta], y: f32) -> &TxRowMeta {
    if let Some(hit) = rows.iter().find(|r| y >= r.y0 && y < r.y1) {
        return hit;
    }
    rows.iter()
        .min_by(|a, b| {
            let da = ((a.y0 + a.y1) * 0.5 - y).abs();
            let db = ((b.y0 + b.y1) * 0.5 - y).abs();
            da.total_cmp(&db)
        })
        .expect("rows checked non-empty")
}

/// Glyph-level hit testing with vertical clamping, right-gutter exclusion, and midpoint snapping.
pub fn hit_pos(buffer: &Buffer, rows: &[TxRowMeta], x: f32, y: f32) -> Option<SelPos> {
    let first = rows.first()?;
    let last = rows.last()?;
    if y < first.y0 {
        return Some(first.start_pos());
    }
    if y >= last.y1 {
        return Some(last.end_pos());
    }
    let row = pick_row(rows, y);
    if x <= row.ox {
        return Some(row.start_pos());
    }
    if x >= row.ox + row.text_w {
        return Some(row.end_pos());
    }
    let Some(run) = find_layout_run(buffer, row) else {
        return Some(row.start_pos());
    };
    if run.glyphs.is_empty() {
        return Some(row.start_pos());
    }
    let rel_x = x - row.ox;
    let mut byte = row.run_end;
    let mut matched = false;
    for g in run.glyphs {
        if rel_x < g.x + g.w * 0.5 {
            byte = g.start;
            matched = true;
            break;
        }
        byte = g.end;
    }
    if !matched {
        byte = row.run_end;
    }
    let clamped = clamp_char_boundary(run.text, byte.clamp(row.run_start, row.run_end));
    Some(SelPos { raw: row.raw, byte: row.piece_base + clamped })
}

/// Exact per-run highlight rectangles `(x0, y0, w, h)` covering `range`, never entering the right timestamp gutter.
pub fn highlight_rects(buffer: &Buffer, rows: &[TxRowMeta], range: TextRange, scale: f32) -> Vec<(f32, f32, f32, f32)> {
    let (lo, hi) = range.ordered();
    if lo == hi {
        return Vec::new();
    }
    let cap = 4.0 * scale.max(1.0);
    let mut rects = Vec::new();
    for row in rows {
        let row_s = row.start_pos();
        let row_e = row.end_pos();
        if hi < row_s || lo > row_e {
            continue;
        }
        if row.raw == lo.raw && row.raw == hi.raw && (hi.byte <= row_s.byte || lo.byte >= row_e.byte) {
            continue;
        }
        let ls = if lo <= row_s { row.run_start } else { lo.byte.saturating_sub(row.piece_base).clamp(row.run_start, row.run_end) };
        let le = if hi >= row_e { row.run_end } else { hi.byte.saturating_sub(row.piece_base).clamp(row.run_start, row.run_end) };
        let max_x = row.ox + row.text_w;
        let h = row.y1 - row.y0;
        if h <= 0.0 || max_x <= row.ox {
            continue;
        }
        let continues_past = hi > row_e;
        if ls == le && row_s.byte == row_e.byte {
            if continues_past {
                let w = cap.min(row.text_w);
                if w > 0.0 {
                    rects.push((row.ox, row.y0, w, h));
                }
            }
            continue;
        }
        if ls >= le {
            continue;
        }
        let Some(run) = find_layout_run(buffer, row) else { continue };
        let mut x0 = f32::MAX;
        let mut x1 = f32::MIN;
        let mut run_end_x = 0.0f32;
        for g in run.glyphs {
            run_end_x = run_end_x.max(g.x + g.w);
            if g.end > ls && g.start < le {
                x0 = x0.min(g.x);
                x1 = x1.max(g.x + g.w);
            }
        }
        if x1 <= x0 {
            continue;
        }
        let px0 = (row.ox + x0).clamp(row.ox, max_x);
        let mut px1 = (row.ox + x1).clamp(px0, max_x);
        if continues_past {
            px1 = px1.max((row.ox + run_end_x + cap).min(max_x));
        }
        if px1 > px0 {
            rects.push((px0, row.y0, px1 - px0, h));
        }
    }
    rects
}

/// Extracts exact substring across `vis` entries for `range`. Returns `(text, expanded_folded_block)`.
pub fn extract_text(vis: &[Entry], range: TextRange, logical: impl Fn(usize, &str, u16) -> String, open_block: impl Fn(usize) -> Vec<String>) -> Option<(String, bool)> {
    let (lo, hi) = range.ordered();
    if lo == hi {
        return None;
    }
    let (r0, r1) = range.raw_span();
    let picked: Vec<&Entry> = vis.iter().filter(|(raw, _, _, _)| *raw >= r0 && *raw <= r1).collect();
    if picked.is_empty() {
        return None;
    }
    let has_unfolded = picked.iter().any(|(_, _, _, r)| r & ROLE_TOOL_FOLDED == 0);
    let mut expanded_block = false;
    let mut parts = Vec::with_capacity(picked.len());
    for (raw, _, text, role) in picked {
        if has_unfolded && (role & ROLE_TOOL_FOLDED != 0) {
            continue;
        }
        if role & ROLE_BLOCK_FOLDED != 0 {
            expanded_block = true;
            parts.push(open_block(*raw).join("\n"));
            continue;
        }
        let line = logical(*raw, text, *role);
        let s = if *raw == lo.raw { clamp_char_boundary(&line, lo.byte) } else { 0 };
        let e = if *raw == hi.raw { clamp_char_boundary(&line, hi.byte) } else { line.len() };
        if e < s {
            continue;
        }
        let mut slice = &line[s..e];
        if role & ROLE_TOOL_HEAD != 0 && s == 0 {
            slice = slice.strip_prefix("\u{25be} ").unwrap_or(slice);
        }
        parts.push(slice.to_string());
    }
    let joined = parts.join("\n");
    if joined.is_empty() { None } else { Some((joined, expanded_block)) }
}

/// Formats copy feedback flash text, always beginning with `"Copied "`.
pub fn format_copy_flash(text: &str, expanded_block: bool) -> String {
    let char_count = text.chars().count();
    let line_count = text.bytes().filter(|&b| b == b'\n').count() + 1;
    let char_word = if char_count == 1 { "char" } else { "chars" };
    let mut compact = String::new();
    let mut prev_space = true;
    for c in text.chars() {
        let is_ws = c.is_whitespace();
        if is_ws {
            if !prev_space {
                compact.push(' ');
                prev_space = true;
            }
        } else {
            compact.push(c);
            prev_space = false;
        }
    }
    let trimmed = compact.trim();
    let snippet = if trimmed.chars().count() > 28 {
        let head: String = trimmed.chars().take(25).collect();
        format!("{head}...")
    } else {
        trimmed.to_string()
    };
    let suffix = if expanded_block { " (expanded block)" } else { "" };
    if line_count > 1 {
        if snippet.is_empty() {
            format!("Copied {char_count} {char_word} ({line_count} lines){suffix}")
        } else {
            format!("Copied {char_count} {char_word} ({line_count} lines): \"{snippet}\"{suffix}")
        }
    } else if snippet.is_empty() {
        format!("Copied {char_count} {char_word}{suffix}")
    } else {
        format!("Copied {char_count} {char_word}: \"{snippet}\"{suffix}")
    }
}

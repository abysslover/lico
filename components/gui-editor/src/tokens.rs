//! Atomic inline image tokens (`[image_NNNNNNNN]`) for `Editor`: exact 16-byte recognition, cursor snapping, atomic Backspace/Delete/word motion,
//! screen-point hit-testing across wrapped rows, and link-colour span tinting (`#82CAFF`, matching `filetitle::INK`).

use std::ops::Range;

use cosmic_text::{AttrsList, Color};

use crate::selection::{shown_offset, text_offset_from_shown};
use crate::{next_boundary, prev_boundary, Editor};

/// Prefix, digit count, and exact byte length of an inline image token: `[image_NNNNNNNN]`.
const PREFIX: &[u8] = b"[image_";
const DIGITS: usize = 8;
pub const TOKEN_LEN: usize = PREFIX.len() + DIGITS + 1;

/// Link ink for inline image tokens (`#82CAFF`), matching `filetitle::INK`.
pub const TOKEN_INK: Color = Color::rgb(0x82, 0xCA, 0xFF);
/// Packed ARGB for token underlines (`0xFF82_CAFF`).
pub const TOKEN_ARGB: u32 = 0xFF82_CAFF;

/// True when `text` has an exact 16-byte `[image_NNNNNNNN]` token starting at `at`.
pub fn is_token_at(text: &str, at: usize) -> bool {
    let bytes = text.as_bytes();
    if at + TOKEN_LEN > bytes.len() {
        return false;
    }
    let slice = &bytes[at..at + TOKEN_LEN];
    slice.starts_with(PREFIX) && slice[TOKEN_LEN - 1] == b']' && slice[PREFIX.len()..PREFIX.len() + DIGITS].iter().all(u8::is_ascii_digit)
}

/// Every `[image_NNNNNNNN]` byte range in `text`, in order and non-overlapping. Zero allocation when none are present.
pub fn find_tokens(text: &str) -> Vec<Range<usize>> {
    if !text.contains("[image_") {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + TOKEN_LEN <= bytes.len() {
        if is_token_at(text, i) {
            out.push(i..i + TOKEN_LEN);
            i += TOKEN_LEN;
        } else {
            i += 1;
        }
    }
    out
}

/// Token strictly containing `byte` (`r.start < byte && byte < r.end`), i.e., a cursor position inside a token that must snap out.
pub fn token_containing(text: &str, byte: usize) -> Option<Range<usize>> {
    if byte == 0 || byte >= text.len() || !text.contains("[image_") {
        return None;
    }
    let lo = byte.saturating_sub(TOKEN_LEN - 1);
    (lo..byte).find(|&start| is_token_at(text, start) && start + TOKEN_LEN > byte).map(|start| start..start + TOKEN_LEN)
}

/// Token whose character span covers `byte` (`r.start <= byte && byte < r.end`), used for glyph hit-testing.
pub fn token_at_byte(text: &str, byte: usize) -> Option<Range<usize>> {
    if byte >= text.len() || !text.contains("[image_") {
        return None;
    }
    let lo = byte.saturating_sub(TOKEN_LEN - 1);
    (lo..=byte).find(|&start| is_token_at(text, start) && start + TOKEN_LEN > byte).map(|start| start..start + TOKEN_LEN)
}

/// Token ending immediately at `byte` (`r.end == byte`), for atomic Backspace and Left navigation.
pub fn token_before(text: &str, byte: usize) -> Option<Range<usize>> {
    (byte >= TOKEN_LEN && is_token_at(text, byte - TOKEN_LEN)).then(|| (byte - TOKEN_LEN)..byte)
}

/// Token starting immediately at `byte` (`r.start == byte`), for atomic Delete and Right navigation.
pub fn token_after(text: &str, byte: usize) -> Option<Range<usize>> {
    is_token_at(text, byte).then(|| byte..(byte + TOKEN_LEN))
}

/// Snaps `byte` out of any containing token to its start (`prefer_right == false`) or end (`prefer_right == true`).
pub fn snap_cursor(text: &str, byte: usize, prefer_right: bool) -> usize {
    let byte = byte.min(text.len());
    match token_containing(text, byte) {
        Some(r) if prefer_right => r.end,
        Some(r) => r.start,
        None => byte,
    }
}

/// Snaps `byte` to the nearer boundary of any containing token (left half -> start, right half -> end).
pub(crate) fn snap_nearest(text: &str, byte: usize) -> usize {
    let byte = byte.min(text.len());
    match token_containing(text, byte) {
        Some(r) if byte - r.start >= TOKEN_LEN / 2 => r.end,
        Some(r) => r.start,
        None => byte,
    }
}

/// Atomic single-step left from `cursor`: jumps over an adjacent or containing `[image_NNNNNNNN]` token in one step.
pub(crate) fn step_left(text: &str, cursor: usize) -> usize {
    if let Some(r) = token_containing(text, cursor).or_else(|| token_before(text, cursor)) {
        return r.start;
    }
    snap_cursor(text, prev_boundary(text, cursor), false)
}

/// Atomic single-step right from `cursor`: jumps over an adjacent or containing `[image_NNNNNNNN]` token in one step.
pub(crate) fn step_right(text: &str, cursor: usize) -> usize {
    if let Some(r) = token_containing(text, cursor).or_else(|| token_after(text, cursor)) {
        return r.end;
    }
    snap_cursor(text, next_boundary(text, cursor), true)
}

/// Byte index from which `Backspace` deletes (entire preceding token if immediately after `]`, else one grapheme).
pub(crate) fn backspace_from(text: &str, cursor: usize) -> usize {
    token_before(text, cursor).map_or_else(|| prev_boundary(text, cursor), |r| r.start)
}

/// Byte index to which `Delete` deletes (entire following token if immediately before `[`, else one grapheme).
pub(crate) fn delete_to(text: &str, cursor: usize) -> usize {
    token_after(text, cursor).map_or_else(|| next_boundary(text, cursor), |r| r.end)
}

/// Tints the given byte `ranges` in `list` with `TOKEN_INK` (`#82CAFF`), preserving all existing font faces/attributes.
pub fn tint_ranges(list: AttrsList, ranges: &[Range<usize>]) -> AttrsList {
    if ranges.is_empty() {
        return list;
    }
    let mut out = AttrsList::new(&list.defaults());
    for (range, attrs) in list.spans_iter() {
        out.add_span(range.clone(), &attrs.as_attrs());
    }
    for span in ranges {
        if span.start >= span.end {
            continue;
        }
        out.add_span(span.clone(), &list.defaults().color(TOKEN_INK));
        for (range, attrs) in list.spans_iter() {
            let both = range.start.max(span.start)..range.end.min(span.end);
            if both.start < both.end {
                out.add_span(both, &attrs.as_attrs().color(TOKEN_INK));
            }
        }
    }
    out
}

/// Tints every complete `[image_NNNNNNNN]` token in `text` with `TOKEN_INK` (`#82CAFF`), preserving existing faces.
pub fn tint(list: AttrsList, text: &str) -> AttrsList {
    let ranges = find_tokens(text);
    tint_ranges(list, &ranges)
}

impl<P> Editor<P> {
    /// Returns the `[image_NNNNNNNN]` token under screen point `(x, y)` (recorded by the last `place()` call), or `None`.
    /// Works across wrapped lines, tabs, and multi-byte UTF-8 prefixes; ignores the `"> "` / `"  "` prompt gutter and whitespace past glyphs.
    pub fn token_at_point(&self, x: i32, y: i32) -> Option<String> {
        self.token_hit_at_point(x, y).map(|(token, _)| token)
    }

    /// Returns the hovered `[image_NNNNNNNN]` token and its on-row pixel bounding box `[x0, y0, x1, y1]`, or `None`.
    pub fn token_hit_at_point(&self, x: i32, y: i32) -> Option<(String, [f32; 4])> {
        let (xf, yf) = (x as f32, y as f32);
        let hit = self.row_hits.iter().find(|h| yf >= h.y0 && yf < h.y1)?;
        let &(start, end) = self.rows.get(hit.row)?;
        let slice = &self.text[start..end];
        let &(gs, _, _, _) = hit.glyphs.iter().find(|&&(gs, ge, gx0, gx1)| ge > 2 && gs >= 2 && xf >= gx0 && xf < gx1)?;
        let byte = start + text_offset_from_shown(slice, gs);
        let range = token_at_byte(&self.text, byte)?;
        let (t_lo, t_hi) = (range.start.max(start), range.end.min(end));
        let (s_lo, s_hi) = (shown_offset(slice, t_lo - start), shown_offset(slice, t_hi - start));
        let (mut x0, mut x1) = (f32::MAX, f32::MIN);
        for &(ggs, gge, gx0, gx1) in &hit.glyphs {
            if gge > s_lo && ggs < s_hi {
                x0 = x0.min(gx0);
                x1 = x1.max(gx1);
            }
        }
        let rect = if x1 > x0 { [x0, hit.y0, x1, hit.y1] } else { [xf, hit.y0, xf, hit.y1] };
        Some((self.text[range].to_string(), rect))
    }

    /// Byte ranges in `Prompt::rows[visible_row]` covered by `[image_NNNNNNNN]` tokens (including wrapped segments),
    /// accounting for the 2-byte prompt gutter, tab expansion, and any active IME `preedit` inserted at `cursor`.
    pub fn prompt_token_spans(&self, visible_row: usize, preedit: &str) -> Vec<Range<usize>> {
        let tokens = find_tokens(&self.text);
        if tokens.is_empty() {
            return Vec::new();
        }
        let row = self.first + visible_row;
        let Some(&(start, end)) = self.rows.get(row) else { return Vec::new() };
        let slice = &self.text[start..end];
        let preedit_shift = if !preedit.is_empty() && row == self.row_of(self.cursor) { preedit.len() + 2 } else { 0 };
        let mut out = Vec::new();
        for token in tokens {
            let (t_lo, t_hi) = (token.start.max(start), token.end.min(end));
            if t_lo < t_hi {
                let shift = if preedit_shift > 0 && t_lo >= self.cursor { preedit_shift } else { 0 };
                let s_lo = shown_offset(slice, t_lo - start) + shift;
                let s_hi = shown_offset(slice, t_hi - start) + shift;
                out.push(s_lo..s_hi);
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "../../../tests/components/gui-editor/unit/tokens_tests.rs"]
mod tests;

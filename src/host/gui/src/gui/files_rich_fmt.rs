//! Pure Markdown line/prefix helpers and atomic formatting transforms (`M33-P103`).

use lico_gui_primitives::controls::MdFmt;

/// Pure text replacement produced by a Markdown formatting button or shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FmtEdit {
    pub start: usize,
    pub end: usize,
    pub insert: String,
    pub sel_start: usize,
    pub sel_end: usize,
}

pub(super) fn line_byte_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            out.push((start, idx));
            start = idx + 1;
        }
    }
    out.push((start, text.len()));
    out
}

pub(super) fn line_of_byte(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].bytes().filter(|&b| b == b'\n').count()
}

fn line_span_for_range(text: &str, lo: usize, hi: usize) -> (usize, usize) {
    let first = line_of_byte(text, lo);
    let eff_hi = if hi > lo && text.as_bytes().get(hi - 1) == Some(&b'\n') { hi - 1 } else { hi };
    (first, line_of_byte(text, eff_hi))
}

pub(super) fn heading_prefix_level(line: &str) -> Option<(u8, usize)> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ') {
        Some((hashes as u8, hashes + 1))
    } else {
        None
    }
}

fn ordered_prefix_len(line: &str) -> Option<usize> {
    let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && line.as_bytes().get(digits) == Some(&b'.') && line.as_bytes().get(digits + 1) == Some(&b' ') {
        Some(digits + 2)
    } else {
        None
    }
}

fn strip_list_prefix(line: &str) -> &str {
    for p in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "* [X] ", "- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(p) {
            return rest;
        }
    }
    ordered_prefix_len(line).map_or(line, |n| &line[n..])
}

fn is_bullet_line(line: &str) -> bool {
    (line.starts_with("- ") || line.starts_with("* ") || line.starts_with("+ ")) && check_state(line).is_none()
}

fn check_state(line: &str) -> Option<bool> {
    if line.starts_with("- [ ] ") || line.starts_with("* [ ] ") {
        Some(false)
    } else if ["- [x] ", "- [X] ", "* [x] ", "* [X] "].iter().any(|p| line.starts_with(p)) {
        Some(true)
    } else {
        None
    }
}

pub(super) fn is_quote_line(line: &str) -> bool {
    line.starts_with("> ") || line == ">"
}

pub(super) fn fmt_bit(fmt: MdFmt) -> u16 {
    1u16 << MdFmt::ALL.iter().position(|x| *x == fmt).unwrap_or(0)
}

/// Returns a bitmask of which formatting buttons are active at the current caret line.
pub(super) fn active_fmt_mask(text: &str, cursor: usize) -> u16 {
    let lines = line_byte_ranges(text);
    let idx = line_of_byte(text, cursor).min(lines.len().saturating_sub(1));
    let (s, e) = lines[idx];
    let line = &text[s..e];
    let mut mask = 0u16;
    match heading_prefix_level(line).map(|(l, _)| l) {
        Some(1) => mask |= fmt_bit(MdFmt::H1),
        Some(2) => mask |= fmt_bit(MdFmt::H2),
        Some(3) => mask |= fmt_bit(MdFmt::H3),
        _ => {}
    }
    if is_quote_line(line) { mask |= fmt_bit(MdFmt::Quote); }
    if is_bullet_line(line) { mask |= fmt_bit(MdFmt::Bullet); }
    if ordered_prefix_len(line).is_some() { mask |= fmt_bit(MdFmt::Ordered); }
    if check_state(line).is_some() { mask |= fmt_bit(MdFmt::Check); }
    mask
}

fn rewrite_lines(text: &str, lo: usize, hi: usize, mut f: impl FnMut(usize, &str) -> String) -> FmtEdit {
    let lines = line_byte_ranges(text);
    let (first, last) = line_span_for_range(text, lo, hi);
    let (start, end) = (lines[first].0, lines[last].1);
    let mut out = String::with_capacity(end - start + 32);
    for (k, line_idx) in (first..=last).enumerate() {
        if k > 0 { out.push('\n'); }
        let (ls, le) = lines[line_idx];
        out.push_str(&f(k, &text[ls..le]));
    }
    let (sel_start, sel_end) = if lo == hi { (start + out.len(), start + out.len()) } else { (start, start + out.len()) };
    FmtEdit { start, end, insert: out, sel_start, sel_end }
}

fn toggle_inline_wrap(text: &str, lo: usize, hi: usize, delim: &str, star_mode: Option<bool>) -> FmtEdit {
    let dlen = delim.len();
    if lo == hi {
        return FmtEdit { start: lo, end: hi, insert: format!("{delim}{delim}"), sel_start: lo + dlen, sel_end: lo + dlen };
    }
    let sel = &text[lo..hi];
    let outside_match = match star_mode {
        Some(false) => {
            let left = text[..lo].bytes().rev().take_while(|&b| b == b'*').count();
            let right = text[hi..].bytes().take_while(|&b| b == b'*').count();
            left % 2 == 1 && right % 2 == 1
        }
        Some(true) => {
            let left = text[..lo].bytes().rev().take_while(|&b| b == b'*').count();
            let right = text[hi..].bytes().take_while(|&b| b == b'*').count();
            left >= 2 && right >= 2
        }
        None => {
            lo >= dlen
                && text.as_bytes().get(lo - dlen..lo) == Some(delim.as_bytes())
                && text.as_bytes().get(hi..hi + dlen) == Some(delim.as_bytes())
        }
    };
    if outside_match {
        return FmtEdit { start: lo - dlen, end: hi + dlen, insert: sel.to_string(), sel_start: lo - dlen, sel_end: hi - dlen };
    }
    let inside_match = if sel.len() >= 2 * dlen && sel.starts_with(delim) && sel.ends_with(delim) {
        match star_mode {
            Some(false) => {
                let left = sel.bytes().take_while(|&b| b == b'*').count();
                let right = sel.bytes().rev().take_while(|&b| b == b'*').count();
                left % 2 == 1 && right % 2 == 1
            }
            _ => true,
        }
    } else {
        false
    };
    if inside_match {
        let inner = &sel[dlen..sel.len() - dlen];
        return FmtEdit { start: lo, end: hi, insert: inner.to_string(), sel_start: lo, sel_end: lo + inner.len() };
    }
    FmtEdit { start: lo, end: hi, insert: format!("{delim}{sel}{delim}"), sel_start: lo + dlen, sel_end: hi + dlen }
}

/// Computes the atomic edit for any of the 13 text-mutating `MdFmt` actions.
/// Returns `None` for `Undo` / `Redo` (handled directly via `Editor::undo` / `redo`).
pub(super) fn compute_md_fmt(text: &str, cursor: usize, sel: Option<(usize, usize)>, fmt: MdFmt) -> Option<FmtEdit> {
    let (lo, hi) = sel.unwrap_or((cursor, cursor));
    let edit = match fmt {
        MdFmt::H1 | MdFmt::H2 | MdFmt::H3 => {
            let level = match fmt { MdFmt::H1 => 1u8, MdFmt::H2 => 2, _ => 3 };
            let prefix = "#".repeat(level as usize);
            rewrite_lines(text, lo, hi, |_, line| match heading_prefix_level(line) {
                Some((cur, n)) if cur == level => line[n..].to_string(),
                Some((_, n)) => format!("{prefix} {}", &line[n..]),
                None => format!("{prefix} {line}"),
            })
        }
        MdFmt::Bold => toggle_inline_wrap(text, lo, hi, "**", Some(true)),
        MdFmt::Italic => toggle_inline_wrap(text, lo, hi, "*", Some(false)),
        MdFmt::Strike => toggle_inline_wrap(text, lo, hi, "~~", None),
        MdFmt::Code => {
            if lo < hi && text[lo..hi].contains('\n') {
                let s = &text[lo..hi];
                if let Some(inner) = s.strip_prefix("```\n").and_then(|r| r.strip_suffix("\n```")) {
                    FmtEdit { start: lo, end: hi, insert: inner.to_string(), sel_start: lo, sel_end: lo + inner.len() }
                } else {
                    FmtEdit { start: lo, end: hi, insert: format!("```\n{s}\n```"), sel_start: lo + 4, sel_end: lo + 4 + s.len() }
                }
            } else {
                toggle_inline_wrap(text, lo, hi, "`", None)
            }
        }
        MdFmt::Quote => {
            let lines = line_byte_ranges(text);
            let (first, last) = line_span_for_range(text, lo, hi);
            let all_quoted = (first..=last).all(|i| is_quote_line(&text[lines[i].0..lines[i].1]));
            rewrite_lines(text, lo, hi, |_, line| {
                if all_quoted {
                    line.strip_prefix("> ").or_else(|| line.strip_prefix('>')).unwrap_or(line).to_string()
                } else {
                    format!("> {line}")
                }
            })
        }
        MdFmt::Bullet => {
            let lines = line_byte_ranges(text);
            let (first, last) = line_span_for_range(text, lo, hi);
            let all_bullet = (first..=last).all(|i| is_bullet_line(&text[lines[i].0..lines[i].1]));
            rewrite_lines(text, lo, hi, |_, line| {
                if all_bullet { strip_list_prefix(line).to_string() } else { format!("- {}", strip_list_prefix(line)) }
            })
        }
        MdFmt::Ordered => {
            let lines = line_byte_ranges(text);
            let (first, last) = line_span_for_range(text, lo, hi);
            let all_ord = (first..=last).all(|i| ordered_prefix_len(&text[lines[i].0..lines[i].1]).is_some());
            rewrite_lines(text, lo, hi, |k, line| {
                if all_ord { strip_list_prefix(line).to_string() } else { format!("{}. {}", k + 1, strip_list_prefix(line)) }
            })
        }
        MdFmt::Check => rewrite_lines(text, lo, hi, |_, line| match check_state(line) {
            Some(false) => format!("- [x] {}", strip_list_prefix(line)),
            Some(true) => strip_list_prefix(line).to_string(),
            None => format!("- [ ] {}", strip_list_prefix(line)),
        }),
        MdFmt::Link => {
            if lo < hi {
                let s = &text[lo..hi];
                let url_start = lo + 1 + s.len() + 2;
                FmtEdit { start: lo, end: hi, insert: format!("[{s}](url)"), sel_start: url_start, sel_end: url_start + 3 }
            } else {
                FmtEdit { start: lo, end: hi, insert: "[text](url)".to_string(), sel_start: lo + 1, sel_end: lo + 5 }
            }
        }
        MdFmt::Rule => {
            let lines = line_byte_ranges(text);
            let last = line_span_for_range(text, lo, hi).1;
            let at = lines[last].1;
            let cur_empty = lines[last].0 == lines[last].1;
            let lead = if cur_empty && last == 0 { "" } else if cur_empty { "\n" } else { "\n\n" };
            let tail = if text[at..].starts_with("\n\n") { "" } else { "\n" };
            let insert = format!("{lead}---{tail}");
            let caret = at + insert.len();
            FmtEdit { start: at, end: at, insert, sel_start: caret, sel_end: caret }
        }
        MdFmt::Undo | MdFmt::Redo => return None,
    };
    Some(edit)
}

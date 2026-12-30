//! Collapsible per-invocation tool, shell command, and patch cards in session transcripts (`M09-P01`).
//!
//! By default (`!show_events` and outside synthetic Call Room views), each contiguous `ROLE_BOX`
//! invocation (`[tool] ...`, `$ ...`, `[patch] ...` + output / error lines) folds into a 1-line
//! clickable summary pill (`▸ ...`). A stationary mouse click on a collapsed pill expands it to
//! `▾ ...` + full body, and a stationary click on an expanded card folds it back up while leaving
//! mouse drag-selection and auto-copy intact.

use std::collections::HashSet;

use crate::transcript::{
    ROLE_BOX, ROLE_BOX_BOT, ROLE_BOX_TOP, ROLE_ERR_ROW, ROLE_TOOL_FOLDED, ROLE_TOOL_HEAD,
    STYLE_EXIT_ERR, STYLE_TOOL_FOLD, STYLE_TOOL_HEAD,
};

pub const MAX_EXPANDED: usize = 512;
pub const PILL_HEAD_CHARS: usize = 84;

pub fn clip_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else {
        let kept: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}\u{2026}", kept.trim_end())
    }
}

pub fn format_folded_pill(head_text: &str, span_len: usize, has_err: bool) -> String {
    let head = clip_chars(head_text.trim(), PILL_HEAD_CHARS);
    if has_err {
        if span_len > 1 {
            format!("\u{25b8} {head}  / error ({span_len} lines)")
        } else {
            format!("\u{25b8} {head}  / error")
        }
    } else if span_len > 1 {
        format!("\u{25b8} {head}  / {span_len} lines")
    } else {
        format!("\u{25b8} {head}")
    }
}

fn find_box_end(entries: &[(usize, i64, String, u16)], start: usize) -> usize {
    let mut end = start;
    while end + 1 < entries.len()
        && (entries[end].3 & ROLE_BOX_BOT == 0)
        && (entries[end + 1].3 & ROLE_BOX != 0)
        && (entries[end + 1].3 & ROLE_BOX_TOP == 0)
    {
        end += 1;
    }
    end
}

pub fn apply(
    entries: Vec<(usize, i64, String, u16)>,
    expanded: &HashSet<(String, i64)>,
    session: &str,
) -> Vec<(usize, i64, String, u16)> {
    let mut out = Vec::with_capacity(entries.len());
    let mut i = 0usize;
    while i < entries.len() {
        if entries[i].3 & ROLE_BOX == 0 {
            out.push(entries[i].clone());
            i += 1;
            continue;
        }
        let end = find_box_end(&entries, i);
        let (head_raw, head_seq, ref head_text, head_role) = entries[i];
        let span = &entries[i..=end];
        let has_err = span.iter().any(|e| e.3 & ROLE_ERR_ROW != 0);
        if expanded.contains(&(session.to_string(), head_seq)) {
            let exp_head = format!("\u{25be} {head_text}");
            let mut r = if head_role & ROLE_ERR_ROW != 0 {
                STYLE_EXIT_ERR | ROLE_ERR_ROW
            } else {
                STYLE_TOOL_HEAD
            } | ROLE_BOX | ROLE_BOX_TOP | ROLE_TOOL_HEAD;
            if i == end {
                r |= ROLE_BOX_BOT;
            }
            out.push((head_raw, head_seq, exp_head, r));
            for item in &entries[i + 1..=end] {
                out.push(item.clone());
            }
        } else {
            let pill = format_folded_pill(head_text, span.len(), has_err);
            let style = if has_err {
                STYLE_EXIT_ERR | ROLE_ERR_ROW
            } else {
                STYLE_TOOL_FOLD
            };
            out.push((
                head_raw,
                head_seq,
                pill,
                style | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT | ROLE_TOOL_FOLDED,
            ));
        }
        i = end + 1;
    }
    out
}

pub fn card_head_seq_for_raw(entries: &[(usize, i64, String, u16)], raw_idx: usize) -> Option<i64> {
    let pos = entries.iter().position(|e| e.0 == raw_idx && (e.3 & ROLE_BOX != 0))?;
    let mut start = pos;
    while start > 0
        && (entries[start].3 & ROLE_BOX_TOP == 0)
        && (entries[start - 1].3 & ROLE_BOX != 0)
        && (entries[start - 1].3 & ROLE_BOX_BOT == 0)
    {
        start -= 1;
    }
    Some(entries[start].1)
}

#[cfg(test)]
#[path = "../../../tests/components/gui-transcript/unit/tool_fold__tests.rs"]
mod tests;

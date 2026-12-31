//! Find in conversation (`Ctrl+F`) and search across all sessions (`Ctrl+Shift+F`) in `lico gui` (M02-P06, S03; SR-01, SR-02).
//!
//! No index stays resident in the window or the host: queries ask the host's streaming `session.search` operation on demand, and closing the bar with `Esc`
//! releases the query and match list capacity immediately while leaving the session draft untouched.

use std::ops::Range;

use cosmic_text::{AttrsList, Color};
use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::{clean, App};

const MAX_QUERY: usize = 256;
const GUI_SEARCH_LIMIT: usize = 200;

/// Subtle row band for the active `Ctrl+F` match line and other matching lines.
pub(crate) const MATCH_ROW_ACTIVE: u32 = 0xFF3E_3012;
pub(crate) const MATCH_ROW_OTHER: u32 = 0xFF26_2012;
/// High-contrast amber keyword highlight pills (automatically mapped to yellow highlighter in Light theme via `theme::tone`).
pub(crate) const KEYWORD_BG_ACTIVE: u32 = 0xFF8A_6010;
pub(crate) const KEYWORD_BG: u32 = 0xFF6A_4C12;
/// Warm cream-gold foreground for highlighted keywords (maps to deep espresso in Light theme).
pub(crate) const KEYWORD_INK: Color = Color::rgb(0xFF, 0xF3, 0xC4);

fn fold_char(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Normalizes a search query into non-empty highlight terms (`split_words = true` for `find.words`, `false` for `Ctrl+F` substring search).
pub(crate) fn highlight_terms(query: &str, split_words: bool) -> Vec<String> {
    if query.is_empty() {
        return Vec::new();
    }
    if !split_words {
        return vec![query.to_string()];
    }
    if let Ok(parsed) = lico_search::bot_find::Terms::parse(query) {
        return parsed.words().to_vec();
    }
    let mut out = Vec::new();
    for w in query.split_whitespace() {
        let folded: String = w.chars().map(fold_char).collect();
        if !folded.is_empty() && !out.contains(&folded) {
            out.push(folded);
        }
    }
    out
}

/// Returns sorted, merged, non-overlapping UTF-8 byte ranges in `text` matching any term in `terms` (case-insensitive, Unicode/Korean safe).
pub(crate) fn match_ranges(text: &str, terms: &[String]) -> Vec<Range<usize>> {
    if text.is_empty() || terms.is_empty() {
        return Vec::new();
    }
    let mut raw: Vec<Range<usize>> = Vec::new();
    if text.is_ascii() {
        let hay = text.to_ascii_lowercase();
        for term in terms {
            if term.is_empty() || !term.is_ascii() {
                continue;
            }
            let needle = term.to_ascii_lowercase();
            let nlen = needle.len();
            let mut from = 0;
            while from + nlen <= hay.len() {
                let Some(pos) = hay[from..].find(&needle) else { break };
                let start = from + pos;
                raw.push(start..(start + nlen));
                from = start + nlen;
            }
        }
    } else {
        let mut folded: Vec<char> = Vec::new();
        let mut starts: Vec<usize> = Vec::new();
        for (byte_i, ch) in text.char_indices() {
            starts.push(byte_i);
            folded.push(fold_char(ch));
        }
        starts.push(text.len());
        for term in terms {
            let needle: Vec<char> = term.chars().map(fold_char).collect();
            let nlen = needle.len();
            if nlen == 0 || nlen > folded.len() {
                continue;
            }
            let mut i = 0;
            while i + nlen <= folded.len() {
                if folded[i..i + nlen] == needle[..] {
                    raw.push(starts[i]..starts[i + nlen]);
                    i += nlen;
                } else {
                    i += 1;
                }
            }
        }
    }
    if raw.len() <= 1 {
        return raw;
    }
    raw.sort_unstable_by(|a, b| a.start.cmp(&b.start).then(a.end.cmp(&b.end)));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(raw.len());
    for r in raw {
        if let Some(last) = merged.last_mut().filter(|last| r.start <= last.end) {
            last.end = last.end.max(r.end);
        } else {
            merged.push(r);
        }
    }
    merged
}

/// Overlays `color` onto every byte range in `ranges`, preserving existing font faces and attributes.
pub(crate) fn tint_match_ranges(list: AttrsList, ranges: &[Range<usize>], color: Color) -> AttrsList {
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
        out.add_span(span.clone(), &list.defaults().color(color));
        for (range, attrs) in list.spans_iter() {
            let both = range.start.max(span.start)..range.end.min(span.end);
            if both.start < both.end {
                out.add_span(both, &attrs.as_attrs().color(color));
            }
        }
    }
    out
}

/// Computes merged horizontal pixel intervals `(x0, x1)` for glyphs overlapping `ranges`.
pub(crate) fn span_x_boxes(glyphs: impl IntoIterator<Item = (usize, usize, f32, f32)>, ranges: &[Range<usize>]) -> Vec<(f32, f32)> {
    if ranges.is_empty() {
        return Vec::new();
    }
    let glyph_vec: Vec<(usize, usize, f32, f32)> = glyphs.into_iter().collect();
    let mut boxes: Vec<(f32, f32)> = Vec::new();
    for r in ranges {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for &(gs, ge, gx0, gx1) in &glyph_vec {
            if ge > r.start && gs < r.end {
                lo = lo.min(gx0);
                hi = hi.max(gx1);
            }
        }
        if hi > lo {
            if let Some(last) = boxes.last_mut().filter(|last| lo <= last.1 + 1.0) {
                last.1 = last.1.max(hi);
            } else {
                boxes.push((lo, hi));
            }
        }
    }
    boxes
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub session: String,
    pub name: String,
    pub seq: i64,
    pub text: String,
}

#[derive(Default)]
pub struct SearchBar {
    pub open: bool,
    pub scope_all: bool,
    pub query: String,
    pub matches: Vec<Hit>,
    pub index: usize,
    pub total: usize,
    pub pending_jump: Option<(String, i64)>,
    pub pending_req: u64,
    pub pending_jump_req: u64,
}

impl SearchBar {
    pub fn line_kind(&self, open_session: &str, seq: i64) -> Option<bool> {
        if !self.open || self.matches.is_empty() {
            return None;
        }
        if let Some(cur) = self.matches.get(self.index) {
            if cur.session == open_session && cur.seq == seq {
                return Some(true);
            }
        }
        if self.matches.iter().any(|h| h.session == open_session && h.seq == seq) {
            Some(false)
        } else {
            None
        }
    }
}

impl App {
    pub(crate) fn open_search(&mut self, scope_all: bool) {
        let effective_all = scope_all || self.session.is_empty();
        let scope_changed = self.ui.search.open && self.ui.search.scope_all != effective_all;
        self.ui.search.open = true;
        self.ui.search.scope_all = effective_all;
        if scope_changed && !self.ui.search.query.is_empty() {
            self.run_search();
        }
        self.dirty = true;
    }

    pub(crate) fn search_close(&mut self) {
        if !self.ui.search.open && self.ui.search.matches.capacity() == 0 && self.ui.search.query.capacity() == 0 {
            return;
        }
        self.ui.search = SearchBar::default();
        lico_util::heap::trim_heap();
        self.dirty = true;
    }

    pub(crate) fn search_put(&mut self, text: &str) {
        let mut added = false;
        for c in text.chars() {
            if !c.is_control() && !lico_util::shape::dropped(c as u32) && self.ui.search.query.chars().count() < MAX_QUERY {
                self.ui.search.query.push(c);
                added = true;
            }
        }
        if added {
            self.run_search();
        }
        self.dirty = true;
    }

    pub(crate) fn run_search(&mut self) {
        let q = self.ui.search.query.clone();
        if q.is_empty() {
            self.ui.search.matches = Vec::new();
            self.ui.search.index = 0;
            self.ui.search.total = 0;
            self.ui.search.pending_jump = None;
            self.dirty = true;
            return;
        }
        if self.socket.is_empty() {
            self.dirty = true;
            return;
        }
        let scope_all = self.ui.search.scope_all;
        let mut req = json!({"op": "session.search", "query": q, "limit": GUI_SEARCH_LIMIT});
        if !scope_all && !self.session.is_empty() {
            req["session"] = json!(self.session);
        }
        let has_proxy = self.ui.proxy.is_some();
        let req_id = self.spawn_host_call(req, 5, move |req_id| super::super::jobs::AsyncJob::Search { req_id, scope_all });
        if has_proxy {
            self.ui.search.pending_req = req_id;
        }
        self.dirty = true;
    }

    pub(crate) fn on_search_done(&mut self, req_id: u64, scope_all: bool, reply: Value) {
        if !self.ui.search.open || (self.ui.proxy.is_some() && self.ui.search.pending_req != req_id) {
            return;
        }
        self.ui.search.pending_req = 0;
        if reply["ok"] == json!(1) {
            let hits: Vec<Hit> = reply["matches"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| {
                    Some(Hit {
                        session: m["session"].as_str()?.to_string(),
                        name: clean(m["name"].as_str().unwrap_or("")),
                        seq: m["seq"].as_i64()?,
                        text: clean(m["text"].as_str().unwrap_or("")),
                    })
                })
                .collect();
            self.ui.search.total = reply["total"].as_u64().unwrap_or(hits.len() as u64) as usize;
            // Start on the newest match in a conversation search, or the first match in all-sessions search.
            self.ui.search.index = if !scope_all && !hits.is_empty() { hits.len() - 1 } else { 0 };
            self.ui.search.matches = hits;
            if !self.ui.search.matches.is_empty() {
                self.jump_to_current_hit();
            }
        }
        self.dirty = true;
    }

    pub(crate) fn search_step(&mut self, delta: isize) {
        let len = self.ui.search.matches.len();
        if len == 0 {
            if !self.ui.search.query.is_empty() {
                self.run_search();
            }
            return;
        }
        let next = (self.ui.search.index as isize + delta).rem_euclid(len as isize) as usize;
        self.ui.search.index = next;
        self.jump_to_current_hit();
        self.dirty = true;
    }

    pub(crate) fn jump_to_current_hit(&mut self) {
        let Some(hit) = self.ui.search.matches.get(self.ui.search.index).cloned() else { return };
        if hit.session != self.session {
            self.ui.search.pending_jump = Some((hit.session.clone(), hit.seq));
            self.switch_to(&hit.session);
        } else {
            self.ui.search.pending_jump = None;
            self.jump_to_seq_in_open_session(hit.seq);
        }
    }

    pub(crate) fn apply_pending_search_jump(&mut self) {
        let Some((target, seq)) = self.ui.search.pending_jump.clone() else { return };
        if target == self.session {
            self.ui.search.pending_jump = None;
            self.jump_to_seq_in_open_session(seq);
        }
    }

    pub(crate) fn jump_to_seq_in_open_session(&mut self, seq: i64) {
        let already = self.view.as_ref().is_some_and(|v| v.lines.iter().any(|(s, _)| *s == seq));
        if !already && !self.socket.is_empty() && !self.session.is_empty() {
            let session = self.session.clone();
            let req = json!({"op": "history", "session": session, "before": seq.saturating_add(25), "limit": 80});
            let has_proxy = self.ui.proxy.is_some();
            let req_id = self.spawn_host_call(req, 5, move |req_id| super::super::jobs::AsyncJob::SearchJump { req_id, session, seq });
            if has_proxy {
                self.ui.search.pending_jump_req = req_id;
            }
            self.dirty = true;
            return;
        }
        self.scroll_to_seq(seq);
    }

    pub(crate) fn on_search_jump_done(&mut self, req_id: u64, session: String, seq: i64, reply: Value) {
        if self.session != session || (self.ui.proxy.is_some() && self.ui.search.pending_jump_req != req_id) {
            return;
        }
        self.ui.search.pending_jump_req = 0;
        if reply["ok"] == json!(1) {
            let entries: Vec<(i64, String)> = reply["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| Some((e[0].as_i64()?, clean(e[1].as_str()?))))
                .collect();
            if !entries.is_empty() {
                self.ui.oldest_known = reply["oldest"].as_i64().unwrap_or(0);
                self.ui.history_pending = false;
                if entries.last().is_some_and(|(last_seq, _)| *last_seq < self.cursor) { self.newest_aside(); } else { self.ui.behind = false; }
                if let Some(view) = self.view.as_mut() {
                    view.lines = entries.into_iter().collect();
                }
            }
        }
        self.scroll_to_seq(seq);
    }

    fn scroll_to_seq(&mut self, seq: i64) {
        if let Some(view) = self.view.as_ref() {
            let len = view.lines.len();
            if let Some(pos) = view.lines.iter().position(|(s, _)| *s == seq) {
                let target_end = (pos + 4).min(len);
                (self.ui.scroll, self.ui.scroll_cut) = (len.saturating_sub(target_end), 0);
            }
        }
        self.dirty = true;
    }

    /// Key handling for `Ctrl+F` / `Ctrl+Shift+F` and for the open search bar; true when taken.
    pub(crate) fn search_key(&mut self, event: &KeyEvent) -> bool {
        if self.ui.panel.is_some() {
            return false;
        }
        let (ctrl, shift, alt) = (self.ui.mods.control_key(), self.ui.mods.shift_key(), self.ui.mods.alt_key());
        let letter = super::super::key_letter(event);
        if ctrl && !alt && letter == Some('f') {
            if !event.repeat {
                if shift {
                    self.open_search(true);
                } else if self.session.is_empty() {
                    self.open_search(true);
                } else {
                    self.open_search(false);
                }
            }
            return true;
        }
        if !self.ui.search.open {
            return false;
        }
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.search_close();
                true
            }
            Key::Named(NamedKey::Tab) if !ctrl && !alt => {
                if !self.session.is_empty() {
                    self.ui.search.scope_all = !self.ui.search.scope_all;
                    self.run_search();
                }
                true
            }
            Key::Named(NamedKey::Enter) | Key::Named(NamedKey::F3) => {
                self.search_step(if shift { -1 } else { 1 });
                true
            }
            Key::Named(NamedKey::ArrowDown) if !ctrl && !alt => {
                self.search_step(1);
                true
            }
            Key::Named(NamedKey::ArrowUp) if !ctrl && !alt => {
                self.search_step(-1);
                true
            }
            Key::Named(NamedKey::Backspace) if !ctrl && !alt => {
                if self.ui.search.query.pop().is_some() {
                    self.run_search();
                }
                self.dirty = true;
                true
            }
            _ if ctrl && !shift && !alt && letter == Some('u') => {
                if !self.ui.search.query.is_empty() {
                    self.ui.search.query.clear();
                    self.run_search();
                }
                true
            }
            Key::Named(NamedKey::PageUp | NamedKey::PageDown | NamedKey::End) => false,
            _ if ctrl && shift && !alt && letter == Some('c') => false,
            _ if ctrl || alt => true,
            _ => {
                let typed = event.text.as_deref().filter(|t| !t.is_empty()).or_else(|| match &event.logical_key {
                    Key::Character(c) => Some(c.as_str()),
                    Key::Named(NamedKey::Space) => Some(" "),
                    _ => None,
                });
                if let Some(t) = typed {
                    self.search_put(t);
                }
                true
            }
        }
    }

    pub(crate) fn search_bar_line(&self) -> Option<String> {
        if !self.ui.search.open {
            return None;
        }
        let scope = if self.ui.search.scope_all { "Search all sessions" } else { "Find in conversation" };
        let count = if self.ui.search.query.is_empty() {
            "type to search".to_string()
        } else if self.ui.search.matches.is_empty() {
            "0 matches".to_string()
        } else {
            let cur = &self.ui.search.matches[self.ui.search.index];
            let suffix = if self.ui.search.total > self.ui.search.matches.len() {
                format!(" (first {} of {})", self.ui.search.matches.len(), self.ui.search.total)
            } else {
                String::new()
            };
            if self.ui.search.scope_all {
                format!("{} / {}{}  [{} #{}]", self.ui.search.index + 1, self.ui.search.matches.len(), suffix, cur.name, cur.seq)
            } else {
                format!("{} / {}{}", self.ui.search.index + 1, self.ui.search.matches.len(), suffix)
            }
        };
        let tab_hint = if self.session.is_empty() { "" } else { "   Tab: scope" };
        Some(format!("{scope}: {}_   ({count})   Enter/Shift+Enter: next/prev{tab_hint}   Esc: close", self.ui.search.query))
    }

    /// Returns `Some(true)` for the active match line in `session`, `Some(false)` for another match in `session`, else `None`.
    #[cfg(test)]
    pub(crate) fn search_line_kind(&self, seq: i64) -> Option<bool> {
        self.ui.search.line_kind(&self.session, seq)
    }

    pub(crate) fn search_json(&self) -> Value {
        if !self.ui.search.open {
            return Value::Null;
        }
        let current = self.ui.search.matches.get(self.ui.search.index).map(|h| json!({"session": h.session, "name": h.name, "seq": h.seq, "text": h.text}));
        json!({
            "open": true,
            "scope": if self.ui.search.scope_all { "all" } else { "session" },
            "query": self.ui.search.query,
            "count": self.ui.search.matches.len(),
            "total": self.ui.search.total,
            "index": self.ui.search.index,
            "current": current,
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/search_tests.rs"]
mod tests;

//! `M33-P15`: the Call tab is always there (the owner's words of 2026-12-27): one tab before the box at the right end of the tab row, also while no session talks with another, so that anybody sees that
//! sessions can be called by name. This file has what stands in it beside the messages: the page of no call (`HOME`: how to call, and whom), the column at the left (the calls, and who is in the one that
//! is open), the start of a call from the names in the first message, and the switch of the telephone icon.

use std::collections::VecDeque;

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};

use super::controls::{self, Action, Rect};
use super::jobs::AsyncJob;
use super::sidebar_render::clip_cols;
use super::ui::Row;
use super::App;
use lico_gui_primitives::lang;

/// What stands in the place of the id of a call while the page of no call is open.
pub(crate) const HOME: &str = "call-home";

/// The width of the column, and the least width of the room beside it, in units of the scale: a narrower window has no column.
const COLUMN: f32 = 212.0;
const LEAST_BESIDE: f32 = 420.0;

/// What a name may be followed by and still be that name: the postpositions a Korean sentence puts after it.
const AFTER_A_NAME: [&str; 15] = ["에게서", "한테서", "에게", "한테", "으로", "로", "님", "야", "아", "은", "는", "이", "가", "을", "를"];

/// One line of the column.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    /// The heading of what follows.
    Head(&'static str),
    /// The way to the page of no call.
    New { shown: bool },
    /// A call: its id, its names, whether it runs, and whether it is the open one.
    Call { id: String, title: String, active: bool, shown: bool },
    /// A session, what it is and does, and whether it is in the open call (a press goes to it) or can be called (a press writes its name).
    Session { id: String, name: String, about: String, inside: bool },
    /// So many more that have no room.
    More(usize),
}

/// The sessions whose `@name` (or `@` and the start of the id) is in `text`, in the order they are named. The longest name that fits is the one that is meant.
pub(crate) fn named_in(text: &str, sessions: &[(String, String)]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut before: Option<char> = None;
    for (at, ch) in text.char_indices() {
        let begins = before.is_none_or(|c| c.is_whitespace() || "([<{,:;\"'".contains(c));
        before = Some(ch);
        if ch != '@' || !begins {
            continue;
        }
        let rest = &text[at + 1..];
        let fits = |name: &str| -> bool {
            let quoted = rest.strip_prefix('"').and_then(|r| r.split_once('"')).is_some_and(|(inner, _)| inner.trim().to_lowercase() == name.to_lowercase());
            let bare = rest.get(..name.len()).filter(|head| head.to_lowercase() == name.to_lowercase()).is_some_and(|_| {
                let tail = &rest[name.len()..];
                let word = &tail[..tail.find(|c: char| !(c.is_alphanumeric() || "-_.".contains(c))).unwrap_or(tail.len())];
                let word = word.trim_end_matches('.'); // (the end of a sentence)
                word.is_empty() || AFTER_A_NAME.contains(&word)
            });
            quoted || bare
        };
        let best = sessions.iter().filter(|(id, name)| (!name.trim().is_empty() && fits(name.trim())) || fits(&id[..id.len().min(7)])).max_by_key(|(_, name)| name.len());
        if let Some((id, _)) = best.filter(|(id, _)| !found.contains(id)) {
            found.push(id.clone());
        }
    }
    found
}

/// What the page of no call says.
fn guide(any: bool) -> VecDeque<(i64, String)> {
    let mut said = vec![
        "Here sessions talk with one another, and you talk with them.",
        "",
        "Write @ in the box below and choose a name: what you write goes to that session.",
        "The answer comes back to the conversation you were in, and both stand here.",
        "With two names (@one @two ...) these two talk with each other.",
        "",
        "A press on a name at the left writes it for you.",
    ];
    if !any {
        said.extend(["", "No session has talked with another yet."]);
    }
    said.into_iter().enumerate().map(|(i, line)| (i as i64 + 1, if line.is_empty() { " ".to_string() } else { lang::say(line).into_owned() })).collect()
}

fn doing(row: &Row) -> &'static str {
    match row.state.as_str() {
        "running" if row.holds_a_turn() => "working",
        "running" => "idle",
        _ => "not running",
    }
}

impl App {
    /// Whether the Call tab stands in the tab row: unless the person hid it, and always while a call is in front.
    pub(crate) fn call_tab_shown(&self) -> bool {
        !self.ui.calls.hidden || self.active_call_open()
    }

    /// A press on the Call tab: the call of the conversation in front, the one that runs or the newest; the page of no call when it has none.
    pub(crate) fn open_call_page(&mut self) {
        if self.ui.calls.active_call.is_some() {
            self.panel_close();
            self.dirty = true;
            return;
        }
        let id = self.ui.sidebar.calls.room_of(&self.session).map_or(HOME.to_string(), |c| c.call_id.clone());
        self.open_call_tab(&id);
    }

    pub(crate) fn toggle_call_tab(&mut self) {
        let shown = self.ui.calls.hidden;
        let reply = self.host_call(json!({"op": "settings.set", "call_tab": shown}));
        let kept = reply["ok"] == json!(1);
        self.ui.calls.hidden = !shown;
        if let Some(id) = self.ui.calls.active_call.clone().filter(|_| !shown) {
            self.close_call_tab(&id);
        }
        let said = if shown { "The Relay tab is shown" } else { "The Relay tab is hidden" };
        self.ui.flash = Some(if kept { format!("{said}.") } else { format!("{said} (not kept: the host did not answer).") });
        self.dirty = true;
    }

    pub(crate) fn call_home_lines(&self) -> VecDeque<(i64, String)> {
        let _language = lang::scoped(self.ui.language);
        guide(!self.ui.sidebar.calls.summaries.is_empty())
    }

    /// The sessions that can be called: those of the agents whose program runs, the one used last first.
    fn callable(&self) -> Vec<&Row> {
        let mut rows: Vec<&Row> = self.ui.rows.iter().filter(|r| r.state == "running" && matches!(r.provider.as_str(), "claude" | "codex" | "agy")).collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.last_active_at));
        rows
    }

    /// The lines of the column, no more than `most`: the calls take at most half when there is more to show.
    pub(crate) fn call_column_lines(&self, most: usize) -> Vec<Line> {
        let Some(open) = self.ui.calls.active_call.as_deref() else { return Vec::new() };
        let home = open == HOME;
        let mut calls: Vec<_> = self.ui.sidebar.calls.summaries.iter().collect();
        calls.sort_by_key(|c| std::cmp::Reverse((c.active, c.updated_at)));
        let session = |r: &Row, inside: bool| Line::Session { id: r.session.clone(), name: r.name(), about: format!("{} / {}", r.provider, doing(r)), inside };
        let mut below = Vec::new();
        if home {
            below.push(Line::Head("Who can be reached"));
            below.extend(self.callable().into_iter().map(|r| session(r, false)));
        } else if let Some(c) = calls.iter().find(|c| c.call_id == open) {
            below.push(Line::Head("In this relay"));
            for (id, label, provider) in [(&c.session_a, &c.label_a, &c.provider_a), (&c.session_b, &c.label_b, &c.provider_b)] {
                let gone = || Line::Session { id: id.clone(), name: label.clone(), about: format!("{provider} / not here any more"), inside: true };
                below.push(self.ui.rows.iter().find(|r| &r.session == id).map_or_else(gone, |r| session(r, true)));
            }
        }
        let rows = |l: &Line| if matches!(l, Line::Session { .. }) { 2 } else { 1 };
        let wanted: usize = below.iter().map(rows).sum::<usize>() + 1;
        let room = most.saturating_sub(2).saturating_sub(wanted.min(most / 2)); // (the heading, the way to a new one)
        let mut out = vec![Line::Head("Relays"), Line::New { shown: home }];
        let fit = if calls.len() > room { room.saturating_sub(1) } else { calls.len() };
        out.extend(calls.iter().take(fit).map(|c| Line::Call { id: c.call_id.clone(), title: c.title.clone(), active: c.active, shown: c.call_id == open }));
        if calls.len() > fit {
            out.push(Line::More(calls.len() - fit));
        }
        let mut left = most.saturating_sub(out.len() + 1);
        for (at, line) in below.iter().enumerate() {
            let last = at + 1 == below.len();
            if rows(line) + usize::from(!last) > left {
                out.push(Line::More(below.len() - at));
                break;
            }
            left -= rows(line);
            out.push(line.clone());
        }
        out
    }

    /// The width of the column of the Call tab, none while no call is in front or the window is narrow.
    pub(crate) fn call_column_w(&self, main_w: usize, s: f32) -> usize {
        if self.active_call_open() && main_w as f32 >= (COLUMN + LEAST_BESIDE) * s { (COLUMN * s) as usize } else { 0 }
    }

    /// The column, from the end of the left side (`x0`) to where the messages begin (`x1`).
    pub(crate) fn draw_call_column(&mut self, buf: &mut [u32], width: usize, height: usize, [x0, y0, x1, y1]: Rect) {
        self.ui.calls.column.clear();
        if x1 <= x0 {
            return;
        }
        let s = self.ui.scale.max(1.0);
        let lh = self.line_h() * s;
        let lines = self.call_column_lines(((y1 - y0 - 6.0 * s) / lh) as usize);
        let cols = ((x1 - x0 - 20.0 * s) / (self.char_w() * s)) as usize;
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        controls::fill(buf, width, height, [x0, y0, x1, y1], 0xFF12_1A22);
        controls::fill(buf, width, height, [x1 - 1.0, y0, x1, y1], 0xFF2B_3646);
        controls.target([x0, y0, x1, y1], Action::ModalBackdrop); // (a press beside the lines is no press on the messages)
        let (ink, teal, muted) = (Color::rgb(0xEC, 0xF1, 0xF8), Color::rgb(0x64, 0xE2, 0xCB), Color::rgb(0x98, 0xA8, 0xBA));
        let mut y = y0 + 4.0 * s;
        for line in lines {
            let tall = if matches!(line, Line::Session { .. }) { 2.0 * lh } else { lh };
            let r = [x0 + 2.0 * s, y, x1 - 3.0 * s, y + tall];
            let end = r[2] as i32;
            match &line {
                Line::Head(text) => {
                    if y > y0 + 5.0 * s {
                        controls::fill(buf, width, height, [r[0], y, r[2], y + 1.0], 0xFF2B_3646);
                    }
                    controls.text(fs, swash, buf, width, height, r[0] + 4.0 * s, y, end, text, muted);
                }
                Line::New { shown } => controls.row(fs, swash, buf, width, height, r, "+ New relay", *shown, teal, Action::CallTab(HOME.into())),
                Line::More(n) => {
                    controls.text(fs, swash, buf, width, height, r[0] + 4.0 * s, y, end, &format!("and {n} more"), muted);
                }
                Line::Call { id, title, active, shown } => {
                    let _own = lang::as_is();
                    let text = clip_cols(&format!("{}{title}", if *active { "\u{25cf} " } else { "" }), cols);
                    controls.row(fs, swash, buf, width, height, r, &text, *shown, if *active { teal } else { ink }, Action::CallTab(id.clone()));
                }
                Line::Session { id, name, about, inside } => {
                    controls::fill(buf, width, height, [r[0], r[1] + s, r[2], r[3] - s], 0xFF18_2430);
                    let named = clip_cols(name, cols);
                    {
                        let _own = lang::as_is();
                        controls.text(fs, swash, buf, width, height, r[0] + 6.0 * s, y, end, &if *inside { named } else { format!("@{named}") }, ink);
                    }
                    controls.text(fs, swash, buf, width, height, r[0] + 6.0 * s, y + lh, end, about, muted);
                    controls.target(r, if *inside { Action::CallJumpSession(id.clone()) } else { Action::CallName(id.clone()) });
                }
            }
            self.ui.calls.column.push((line, r));
            y += tall;
        }
    }

    /// A press on a session that can be called: its `@name` goes into the box.
    pub(crate) fn write_call_name(&mut self, session: &str) {
        let Some(row) = self.ui.rows.iter().find(|r| r.session == session) else { return };
        let token = super::mention_popup::format_insert_token(&row.name, session);
        let gap = if self.ed.text().is_empty() || self.ed.text().ends_with(char::is_whitespace) { "" } else { " " };
        self.ed.put(&format!("{gap}{token} "));
        self.dirty = true;
    }

    /// The two sessions of a call that begins with `text` on the page of no call: the two that are named, or the conversation the person came from and the one that is named. Err: what to do instead.
    pub(crate) fn who_is_called(&self, text: &str) -> Result<(String, String), &'static str> {
        let sessions: Vec<(String, String)> = self.callable().iter().map(|r| (r.session.clone(), r.name())).collect();
        let named = named_in(text, &sessions);
        match named.as_slice() {
            [] => Err("Nobody is named yet: write @ and choose a name."),
            [one] => {
                let from = &self.ui.calls.came_from;
                let there = from != one && sessions.iter().any(|(id, _)| id == from);
                if there { Ok((from.clone(), one.clone())) } else { Err("Name a second session as well (@one @two ...): a relay is between two.") }
            }
            [one, two] => Ok((one.clone(), two.clone())),
            _ => Err("Name two sessions: a relay is between two."),
        }
    }

    /// What was written on the page of no call begins the call of the two that are meant, and is said in it.
    pub(crate) fn begin_call_with(&mut self) {
        let (from, to) = match self.who_is_called(self.ed.text()) {
            Ok(two) => two,
            Err(why) => {
                self.ui.flash = Some(why.into());
                self.dirty = true;
                return;
            }
        };
        if let Some(text) = self.ed.prepare_send(HOME) {
            let _ = self.spawn_host_call(json!({"op": "call.start", "from": from, "to": to}), 8, move |_| AsyncJob::CallStart { text });
        }
        self.dirty = true;
    }

    /// The host has the call: it opens, and what was written is said in it.
    pub(crate) fn call_begun(&mut self, text: String, reply: &Value) {
        let Some(id) = reply["call"]["call_id"].as_str().map(str::to_string).filter(|_| reply["ok"] == json!(1)) else {
            if self.ui.calls.active_call.as_deref() == Some(HOME) && self.ed.is_empty() {
                self.ed.put(&text);
            }
            self.ui.flash = Some(format!("Not sent to the Relay Room: {}.", lico_gui_primitives::words::clause(reply["error"].as_str().unwrap_or("refused"))));
            self.dirty = true;
            return;
        };
        if self.ui.calls.active_call.as_deref() == Some(HOME) {
            self.open_call_tab(&id);
        }
        self.send_call_say(&id, text);
        self.send("{\"op\":\"status\"}");
    }

    pub(crate) fn call_column_json(&self) -> Value {
        let line = |(line, rect): &(Line, Rect)| match line {
            Line::Head(text) => json!({"kind": "head", "text": text, "rect": rect}),
            Line::New { shown } => json!({"kind": "new", "shown": shown, "rect": rect}),
            Line::Call { id, title, active, shown } => json!({"kind": "call", "call_id": id, "title": title, "active": active, "shown": shown, "rect": rect}),
            Line::Session { id, name, about, inside } => json!({"kind": "session", "session": id, "name": name, "about": about, "inside": inside, "rect": rect}),
            Line::More(n) => json!({"kind": "more", "count": n, "rect": rect}),
        };
        self.ui.calls.column.iter().map(line).collect()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/call_column_tests.rs"]
mod tests;

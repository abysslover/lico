//! The way back to the newest words (`M31-P07y`, the owner's report of 2026-12-26: after reading far up, the end of the conversation must be there at once). A window that reads far up lets its
//! newest lines go to keep what it holds small; before this they were asked for again from the host at the end of the way back. Now the newest ones are put aside in a queue that goes on taking
//! what arrives and lets its oldest go, so that the end is shown from the window's own memory. A line under the conversation says that the person looks at older words, with a button to the end.

use std::collections::VecDeque;

use cosmic_text::Color;
use serde_json::{json, Value};

use super::controls::{self, Rect};
use super::App;

/// How many of the newest lines are put aside: more than any screen shows, the lines of the tools between them included.
pub(super) const KEPT: usize = 2000;
const SAYS: &str = "Older words are shown.";
const LABEL: &str = "Newest words (End)";
const FILL: u32 = 0xFF1F_4E5A;

type Lines = VecDeque<(i64, String)>;

#[derive(Default)]
pub struct Newest {
    lines: Lines,
    /// Where the button stood in the last frame.
    button: Option<Rect>,
}

impl Newest {
    /// Takes one more line and lets the oldest go.
    fn add(&mut self, line: (i64, String)) {
        self.lines.push_back(line);
        while self.lines.len() > KEPT {
            self.lines.pop_front();
        }
    }
}

impl App {
    /// The window is about to hold a part that does not end at the newest line: the newest ones are put aside (they are there already when it has not held them for a while).
    pub(crate) fn newest_aside(&mut self) {
        if self.ui.behind {
            return;
        }
        self.ui.behind = true;
        let lines = self.view.as_ref().map(|v| &v.lines);
        self.ui.newest.lines = lines.map_or_else(Lines::new, |l| l.iter().skip(l.len().saturating_sub(KEPT)).cloned().collect());
    }

    /// A line arrived while the newest ones are aside. False when they are not: the line is the view's.
    pub(crate) fn newest_add(&mut self, seq: i64, text: &str) -> bool {
        if self.ui.behind {
            self.ui.newest.add((seq, text.to_string()));
            self.cursor = seq;
        }
        self.ui.behind
    }

    /// The person is at the end again: the newest lines are what the window holds.
    pub(crate) fn newest_back(&mut self) {
        if !std::mem::take(&mut self.ui.behind) {
            return;
        }
        let lines = std::mem::take(&mut self.ui.newest.lines);
        if let Some(view) = self.view.as_mut() {
            view.lines = lines;
        }
        (self.ui.oldest_known, self.ui.ask_mark, self.ui.history_pending) = (-1, None, false); // what is above the first of them is asked for as in a conversation just opened
    }

    /// Whether a page of older lines goes above the first line held. One that was asked for before the newest lines came back (or before the first line held was let go) does not: put there, it would
    /// leave out what lies between, and nothing would ask for that again. The place it was asked for is in the reply; a host of before says none.
    pub(crate) fn page_fits(&mut self, page: &Value) -> bool {
        let Some(asked) = page["before"].as_i64() else { return true };
        let fits = self.view.as_ref().and_then(|v| v.lines.front()).map_or(true, |first| first.0 == asked);
        if !fits && self.ui.history_before == asked {
            (self.ui.history_pending, self.ui.ask_mark) = (false, None); // no other is on its way
        }
        fits
    }

    /// The host sends the last lines again: they take the place of what is held, or of what is aside while the person reads far up.
    pub(crate) fn newest_afresh(&mut self) {
        if self.ui.behind {
            self.ui.newest.lines.clear();
        } else if let Some(view) = self.view.as_mut() {
            view.lines.clear();
        }
    }

    /// Goes to the end of the conversation, however far up the person is.
    pub(crate) fn to_newest(&mut self) {
        self.scroll_by(-(self.ui.scroll as isize));
    }

    /// The line under the conversation while older words are shown.
    pub(crate) fn newest_line(&self) -> Option<String> {
        (self.looks_back() || self.ui.behind).then(|| SAYS.to_string())
    }

    /// How many rows the conversation has while older words are shown: the line that says so takes one, unless it or the line of the working program is there already.
    pub(crate) fn rows_looking_back(&self) -> usize {
        let rows = self.ui.fill.0;
        if rows > 1 && self.status_line(false).is_none() { rows - 1 } else { rows }
    }

    /// The button on that line (`row`: its top and bottom).
    pub(crate) fn draw_newest(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32, row: Option<(f32, f32)>) {
        self.ui.newest.button = None;
        let Some((top, bottom)) = row.filter(|_| !self.page_active() && !self.active_call_open() && self.newest_line().is_some()) else { return };
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        let controls = &mut self.ui.controls;
        let left = list_w as f32 + 4.0 * s;
        let (words, wide) = (left + controls.width(fs, SAYS), controls.width(fs, LABEL) + 16.0 * s);
        let r = super::turn_stop::place([left, top, width as f32, bottom], words, wide, s);
        controls::fill(buf, width, height, r, FILL);
        controls.text(fs, swash, buf, width, height, r[0] + 8.0 * s, r[1], r[2] as i32, LABEL, Color::rgb(0xE0, 0xFA, 0xF4));
        self.ui.newest.button = Some(r);
    }

    /// A press on the button. True when it was one.
    pub(crate) fn newest_press(&mut self, x: f32, y: f32) -> bool {
        let on = self.ui.newest.button.is_some_and(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
        if on {
            self.to_newest();
        }
        on
    }

    pub(crate) fn newest_json(&self) -> Value {
        json!({"kept": self.ui.newest.lines.len(), "button": self.ui.newest.button})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/newest_tests.rs"]
mod tests;

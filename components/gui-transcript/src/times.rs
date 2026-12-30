//! When each line of the shown conversation was written (`M24-P11a`): the window's side of the host's `stamps` request. Nothing is drawn here (the gutter is `M24-P11b`'s); this keeps
//! the runs the host answered with, for the session that is shown, and the range of line numbers they answer for, and says what to ask next. The host keeps the times, not the
//! lines (the protocol's lines are `[sequence, text]`), so the window asks for them on their own: one request at a time, **the lines on the screen first** and at once (`M25-P33`: a frame that
//! shows lines whose times are not known wakes the loop, `request_fast_times`), then about once a second the newest lines first and whatever else the view holds and does not know yet.

use cosmic_text::{Color, FontSystem, SwashCache};
use lico_core::stamps::Stamps;
use lico_gui_primitives::controls::Controls;
use lico_gui_primitives::theme::tone;
use lico_gui_primitives::BACKGROUND;
use serde_json::{json, Value};

use crate::blocks::{stamp_form, starts_block, Form};
use crate::TranscriptHost;

/// The most lines one request spans. The host answers at most 2,048 runs, and a span of this many lines holds at most this many runs and the one that covers its start, so an answer is never cut.
pub const SPAN: i64 = 2000;
/// Ticks (seconds) an answer is awaited before the same request goes out again (an older host never answers).
const RETRY_TICKS: u64 = 10;

/// Target buffer geometry for gutter clearing and timestamp rendering.
#[derive(Clone, Copy)]
pub struct GutterArea {
    pub width: usize,
    pub height: usize,
    pub gutter: usize,
    pub col_px: f32,
    pub top_y: i32,
    pub hint_y: i32,
}

/// Shared cosmic-text font state and cached control renderer for gutter painting.
pub struct GutterPainter<'a> {
    pub controls: &'a mut Controls,
    pub fs: &'a mut FontSystem,
    pub swash: &'a mut SwashCache,
}

#[derive(Default)]
pub struct Times {
    session: String,
    stamps: Stamps,
    lo: i64,
    hi: i64,                          // the lines `lo` up to `hi` (not included) have their runs here; one piece, never two
    pending: Option<(i64, i64, u64)>, // the request that is awaited: from, until, the tick it went out at
    asked: u64,
    answered: u64,
    pub gutter: usize,                // the pixels the last frame kept for the gutter (0: none), for the dump
    pub form: Option<Form>,           // the form of the times of the last frame, for the dump
    rows: Vec<(f32, f32, String)>,    // what the last frame drew in it: the top and bottom of the line and the text of its time
    approx_below: Option<i64>,        // the lines below this number have a time the host estimated from its log files, not one it recorded (`M25-P10`); None: nobody said (an older host)
    screen: Option<(i64, i64)>,       // the lines the last frame showed, the first and one past the last (`M25-P33`): what is asked for first
    pub fast: u64,                    // the requests that a frame asked for at once, not the tick of a second (`M25-P33`), for the dump
}

impl Times {
    /// The second the line `seq` was written at, when the answers cover it and a run begins at or before it.
    pub fn at(&self, seq: i64) -> Option<u64> {
        if seq < self.lo || seq >= self.hi {
            return None;
        }
        self.stamps.at(seq)
    }

    /// The time of the line `seq` and whether it is an estimate (`M25-P10`): the lines below the first one the host recorded a time for are.
    pub fn marked(&self, seq: i64) -> Option<(u64, bool)> {
        Some((self.at(seq)?, seq >= 0 && self.approx_below.is_some_and(|below| seq < below))) // (a line below zero is one of an agy conversation's own store, which has its times)
    }

    /// The same, with the lines below `seq` taken as estimates.
    pub fn below(mut self, seq: i64) -> Times {
        self.approx_below = Some(seq);
        self
    }

    /// A `Times` that knows `[lo, hi)` of the session `session` with `runs`, for the tests of what is drawn from it.
    pub fn seeded(session: &str, lo: i64, hi: i64, runs: &[(i64, u64)]) -> Times {
        let mut stamps = Stamps::new();
        stamps.merge(runs);
        Times { session: session.to_string(), stamps, lo, hi, ..Times::default() }
    }

    /// The next request for the session `session` whose view holds the lines `have` (the first and one past the last), at tick `now`, or None: nothing is missing, or an answer is awaited.
    /// **The lines on the screen come first** (`M25-P33`): when the last frame showed lines outside the known range, a screen near the known piece extends it toward the screen, and a screen far from it
    /// (more than half a span away) starts the piece again around the screen, so that the answer is one request, not one tick for every span of the gap. When the screen is known the old order goes on: a view
    /// that the known range neither overlaps nor adjoins (another session, or a part of the same one with a gap between) starts again, what was known is let go so that the range stays one piece.
    pub fn next(&mut self, session: &str, have: Option<(i64, i64)>, now: u64) -> Option<String> {
        let (first, end) = have.filter(|h| h.0 < h.1)?;
        if self.pending.is_some_and(|p| now.saturating_sub(p.2) < RETRY_TICKS && self.session == session) {
            return None;
        }
        let fresh = self.session != session || self.lo >= self.hi;
        let wanted = self.screen.map(|(a, b)| (a.max(first), b.min(end))).filter(|&(a, b)| a < b && (fresh || a < self.lo || b > self.hi));
        let range = if let Some((a, b)) = wanted {
            let gap = if fresh { i64::MAX } else if b > self.hi { b - self.hi } else { self.lo - a };
            if gap > SPAN / 2 {
                self.restart(session);
                let from = (a - SPAN / 4).max(first);
                (from, end.min(from + SPAN))
            } else if b > self.hi {
                (self.hi, end.min(self.hi + SPAN))
            } else {
                (first.max(self.lo - SPAN), self.lo)
            }
        } else if fresh || end < self.lo || first > self.hi {
            self.restart(session);
            ((end - SPAN).max(first), end)
        } else if end > self.hi {
            (self.hi, end.min(self.hi + SPAN))
        } else if first < self.lo {
            (first.max(self.lo - SPAN), self.lo)
        } else {
            return None;
        };
        self.pending = Some((range.0, range.1, now));
        self.asked += 1;
        Some(json!({"op": "stamps", "session": session, "from": range.0, "until": range.1}).to_string())
    }

    /// Lets go of what was known and starts again for `session`; what the dump counts and the last frame drew stay.
    fn restart(&mut self, session: &str) {
        *self = Times { session: session.to_string(), asked: self.asked, answered: self.answered, gutter: self.gutter, form: self.form, rows: std::mem::take(&mut self.rows), screen: self.screen, fast: self.fast, ..Times::default() };
    }

    /// Takes in what the last frame showed: `screen` is the first and one past the last line on it (None: nothing, or no gutter). True when some of it is outside the known range,
    /// so that the times of the screen are to be asked for now.
    pub fn look_at(&mut self, screen: Option<(i64, i64)>) -> bool {
        self.screen = screen;
        screen.is_some_and(|(a, b)| self.lo >= self.hi || a < self.lo || b > self.hi)
    }

    /// Takes in an answer, when it is the one that is awaited (the same session and range); true then. An entry that is not `[sequence, seconds]` is skipped.
    pub fn on_reply(&mut self, value: &Value) -> bool {
        let Some((from, until, _)) = self.pending else { return false };
        if value["session"].as_str() != Some(self.session.as_str()) || value["from"].as_i64() != Some(from) || value["until"].as_i64() != Some(until) {
            return false;
        }
        let runs_of = |list: &Value| list.as_array().into_iter().flatten().filter_map(|run| Some((run[0].as_i64()?, run[1].as_u64()?))).collect::<Vec<(i64, u64)>>();
        self.stamps.merge(&runs_of(&value["approx"])); // (the estimate first: a recorded run of the same line replaces it)
        self.stamps.merge_signed(&runs_of(&value["stamps"]));
        if let Some(first) = value.get("exact_from") {
            self.approx_below = if first.is_null() { Some(i64::MAX) } else { first.as_i64().or(self.approx_below) }; // (null: nothing was recorded, every time is an estimate)
        }
        if self.lo >= self.hi {
            (self.lo, self.hi) = (from, until);
        } else if from == self.hi {
            self.hi = until;
        } else if until == self.lo {
            self.lo = from;
        }
        self.pending = None;
        self.answered += 1;
        true
    }

    /// What the state dump says, for the tests: the session, the range, the number of runs, the time of the first and of the newest line known, the last run, and the requests.
    pub fn json(&self) -> Value {
        json!({
            "session": self.session, "lo": self.lo, "hi": self.hi, "runs": self.stamps.len(), "first": self.at(self.lo), "newest": self.at(self.hi - 1),
            "last_run": self.stamps.last().map(|(seq, secs)| json!([seq, secs])), "approx_below": self.approx_below, "asked": self.asked, "answered": self.answered, "pending": self.pending.is_some(),
            "fast": self.fast, "screen": self.screen.map(|(a, b)| json!([a, b])), "gutter": self.gutter, "form": self.form.map_or("none", Form::word), "drawn": self.rows.iter().map(|r| json!([r.0, r.1, r.2])).collect::<Vec<_>>(),
        })
    }

    /// Draws the times of the lines on the screen (the gutter of each was cleared before the text) in the form the gutter was kept for (`blocks::Form::of_gutter`) and remembers what it drew, for the dump. `gutter` 0 draws nothing.
    pub fn paint(
        &mut self,
        painter: &mut GutterPainter<'_>,
        buf: &mut [u32],
        area: GutterArea,
        hit: &[(f32, f32, usize, u16)],
        seq_of: &dyn Fn(usize) -> Option<i64>,
        host: &dyn TranscriptHost,
    ) {
        self.gutter = area.gutter;
        self.form = if area.gutter == 0 { None } else { Form::of_gutter(area.gutter, area.col_px) };
        let screen = if self.form.is_some() { screen_of(hit, seq_of) } else { None };
        if self.look_at(screen) {
            host.request_fast_times(); // lines whose times are not known are on the screen: ask for them now, not at the next tick
        }
        self.rows = match self.form {
            None => Vec::new(),
            Some(form) => stamp_rows(hit, seq_of, &|seq| self.marked(seq), &|secs| stamp_form(form, secs, lico_util::time::utc_offset(secs as i64))),
        };
        gutter_draw(painter, buf, area, &self.rows);
    }
}

/// The first and one past the last sequence number among the lines on the screen (`hit` is `(top, bottom, raw index, role)`), None when none of them has one.
pub fn screen_of(hit: &[(f32, f32, usize, u16)], seq_of: &dyn Fn(usize) -> Option<i64>) -> Option<(i64, i64)> {
    let seqs: Vec<i64> = hit.iter().filter_map(|h| seq_of(h.2)).collect();
    Some((*seqs.iter().min()?, seqs.iter().max()?.saturating_add(1)))
}

/// The lines of the screen that carry a time: the top and bottom of the first line of every block and of the first line on the screen, with the text of its time, for the
/// lines whose time is known. `hit` is the lines on the screen as `(top, bottom, raw index, role)`; `seq_of` says the sequence number of a raw index and `text_of` writes a time.
pub fn stamp_rows(hit: &[(f32, f32, usize, u16)], seq_of: &dyn Fn(usize) -> Option<i64>, at: &dyn Fn(i64) -> Option<(u64, bool)>, text_of: &dyn Fn(u64) -> String) -> Vec<(f32, f32, String)> {
    let mut previous = None;
    let mut rows = Vec::new();
    for &(top, bottom, raw, role) in hit {
        if starts_block(previous, role) {
            if let Some((secs, approx)) = seq_of(raw).and_then(at) {
                rows.push((top, bottom, if approx { format!("~{}", text_of(secs)) } else { text_of(secs) })); // (an estimate has its mark in front, `gutter_draw` puts it in the free column)
            }
        }
        previous = Some(role);
    }
    rows
}

/// Clears the gutter of every line on the screen (the part of the window that is `gutter` pixels from the right edge) to the window's background: the rows that a scroll step kept
/// carry the last frame's times, and the ones that are drawn now go over a clean ground.
pub fn gutter_clear(buf: &mut [u32], area: GutterArea, hit: &[(f32, f32, usize, u16)]) {
    let left = area.width.saturating_sub(area.gutter);
    for &(y0, y1, _, _) in hit {
        let (from, to) = ((y0.floor() as i32).max(area.top_y).max(0), (y1.ceil() as i32).min(area.hint_y).min(area.height as i32)); // whole rows that the line touches, inside the text area
        for y in from..to {
            buf[y as usize * area.width + left..(y as usize + 1) * area.width].fill(tone(BACKGROUND));
        }
    }
}

/// Draws the times of `rows` at the left of the gutter, one column in; the `~` of an estimate stands in the column before, the one every gutter keeps free (so the time does not move).
pub fn gutter_draw(painter: &mut GutterPainter<'_>, buf: &mut [u32], area: GutterArea, rows: &[(f32, f32, String)]) {
    let (x, label_h, ink) = (
        (area.width.saturating_sub(area.gutter)) as f32 + area.col_px,
        (painter.controls.font_px + 4.0) * painter.controls.scale,
        Color::rgb(0x7A, 0x84, 0x96),
    );
    for (y0, _, text) in rows.iter().filter(|r| r.0 >= area.top_y as f32 && r.0 + label_h <= area.hint_y as f32) {
        match text.strip_prefix('~') {
            Some(time) => {
                painter.controls.text(painter.fs, painter.swash, buf, area.width, area.height, x - area.col_px, *y0, area.width as i32, "~", ink);
                painter.controls.text(painter.fs, painter.swash, buf, area.width, area.height, x, *y0, area.width as i32, time, ink);
            }
            None => {
                painter.controls.text(painter.fs, painter.swash, buf, area.width, area.height, x, *y0, area.width as i32, text, ink);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/components/gui-transcript/unit/times_tests.rs"]
mod tests;

//! The scroll bar of the conversation (`M31-P07n`): how far up the person looks in all that was said, at the right edge beside the lines. The window holds only a part of a long
//! conversation; what lies above that part is estimated from the numbers of its lines, so that the bar does not say "this is the beginning" when it is not. A press on the bar goes there and a
//! drag follows the pointer; what is not held yet is asked for as with the wheel (`scroll_rows.rs`). The box to write in is not part of it: it stands below the lines and never moves.

use serde_json::{json, Value};

use super::controls::{self, Rect};
use super::App;

/// The bar's width and the width that takes a press, in logical pixels: the column at the right of the times that is always free, and a little more for the hand.
pub(super) const BAR: f32 = 6.0;
pub(super) const GRAB: f32 = 14.0;
/// The shortest thumb, in logical pixels: a long conversation still leaves something to take hold of.
pub(super) const THUMB_MIN: f32 = 32.0;
pub(super) const TRACK_TONE: u32 = 0xFF1C_232C;
pub(super) const THUMB_TONE: u32 = 0xFF55_6272;
pub(super) const THUMB_HELD_TONE: u32 = 0xFF8A_9BB0;

/// Where the screen is among the entries: how many are above it, on it and below it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub above: f32,
    pub shown: f32,
    pub below: f32,
}

impl Place {
    fn hidden(&self) -> f32 {
        self.above + self.below
    }

    /// The thumb inside the track: its top and bottom. None when everything is on the screen.
    pub(crate) fn thumb(&self, top: f32, bottom: f32, least: f32) -> Option<(f32, f32)> {
        let room = bottom - top;
        if self.hidden() < 1.0 || room < least * 2.0 {
            return None;
        }
        let tall = (room * self.shown / (self.hidden() + self.shown)).max(least);
        let y = top + (room - tall) * self.above / self.hidden();
        Some((y, y + tall))
    }

    /// How many entries are below the screen when the thumb's top is at `y`.
    pub(crate) fn below_at(&self, y: f32, top: f32, bottom: f32, tall: f32) -> f32 {
        let room = (bottom - top - tall).max(1.0);
        self.hidden() * (1.0 - ((y - top) / room).clamp(0.0, 1.0))
    }
}

#[derive(Default)]
pub struct State {
    /// What the last frame laid out: the first entry on the screen, one past the last, and how many entries end at the bottom of the screen.
    pub(crate) laid: (usize, usize, usize),
    /// The blank rows above the box in the last frame: how many the estimate asked for, and how many it took.
    pub(crate) blank: (usize, usize),
    place: Place,
    track: Option<Rect>,
    thumb: Rect,
    /// While the button is down on the bar: how far below the thumb's top the pointer took it.
    held: Option<f32>,
    /// Where the person put the thumb, while what lies there is still being read.
    pub(crate) want: Option<f32>,
}

impl App {
    fn chat_bar_place(&self) -> Option<Place> {
        let lines = &self.view.as_ref()?.lines;
        let (first_seq, last_seq) = (lines.front()?.0, lines.back()?.0);
        let (first, end, ended) = self.ui.chat_bar.laid;
        let all = if self.looks_back() { self.visible_transcript_lines(lines.len()).len() } else { ended };
        let unread = (first_seq - if self.ui.oldest_known == -1 { 0 } else { self.ui.oldest_known }).max(0) as f32; // the numbers above the first line held (-1: the host has not said yet which is the first, and 0 is taken)
        let each = all as f32 / ((last_seq - first_seq) as f32 + 1.0).max(1.0); // how many entries one number has been so far
        Some(Place { above: first as f32 + unread * each, shown: (end - first) as f32, below: all.saturating_sub(end) as f32 })
    }

    /// Draws the line that sets the box to write in off from what was said, and the bar over a clean strip (a frame that kept rows of the last one kept its strip too), from the top of the lines to the box.
    pub(crate) fn draw_chat_bar(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32, (top, bottom, box_top): (f32, f32, f32)) {
        self.ui.chat_bar.track = None;
        if self.full_panel_view().is_some() || self.page_active() || self.session.is_empty() && !self.active_call_open() {
            self.ui.chat_bar.held = None;
            return;
        }
        let edge = width as f32;
        let line = box_top.ceil() + 1.0; // (clear of the last row above it, whose place is a fraction of a pixel lower than the box says)
        controls::fill(buf, width, height, [list_w as f32, line, edge, line + s.round().max(1.0)], super::ui::statusline::RULE_TONE);
        let bar = BAR.min(if self.ui.times.gutter > 0 { BAR } else { 4.0 }) * s; // without the times only the margin is free
        controls::fill(buf, width, height, [edge - bar, top, edge, bottom], super::BACKGROUND);
        let Some(place) = self.chat_bar_place() else { return };
        self.ui.chat_bar.place = place;
        let Some((y0, y1)) = place.thumb(top, bottom, THUMB_MIN * s) else { return };
        let state = &mut self.ui.chat_bar;
        (state.track, state.thumb) = (Some([edge - bar, top, edge, bottom]), [edge - bar, y0, edge, y1]);
        let tone = if state.held.is_some() { THUMB_HELD_TONE } else { THUMB_TONE };
        controls::fill(buf, width, height, [edge - bar, top, edge, bottom], TRACK_TONE);
        controls::fill(buf, width, height, [edge - bar, y0, edge, y1], tone);
    }

    /// A press on the bar: on the thumb it is taken where it is, beside it the thumb comes to the pointer. True when the press was the bar's.
    pub(crate) fn chat_bar_press(&mut self, x: f32, y: f32) -> bool {
        let s = self.ui.scale.max(1.0);
        let state = &mut self.ui.chat_bar;
        let Some(track) = state.track.filter(|t| x >= t[2] - GRAB * s && y >= t[1] && y < t[3]) else { return false };
        let [_, y0, _, y1] = state.thumb;
        state.held = Some(if (y0..y1).contains(&y) { y - y0 } else { (y1 - y0) / 2.0 });
        self.chat_bar_go(y, track);
        true
    }

    /// The pointer moved with the button down on the bar. True while the bar is held.
    pub(crate) fn chat_bar_drag(&mut self, y: f32) -> bool {
        if self.ui.chat_bar.held.is_none() {
            return false;
        }
        if let Some(track) = self.ui.chat_bar.track {
            self.chat_bar_go(y, track);
        }
        true
    }

    /// The button went up. True when it had held the bar.
    pub(crate) fn chat_bar_release(&mut self) -> bool {
        let held = self.ui.chat_bar.held.take().is_some();
        self.dirty |= held;
        held
    }

    fn chat_bar_go(&mut self, y: f32, track: Rect) {
        let state = &self.ui.chat_bar;
        let [_, y0, _, y1] = state.thumb;
        let want = state.place.below_at(y - state.held.unwrap_or(0.0), track[1], track[3], y1 - y0);
        let step = want.round() as isize - state.place.below as isize;
        let before = (self.ui.scroll, self.ui.scroll_cut);
        if step != 0 {
            self.scroll_entries(step);
            self.dirty = true;
        }
        self.ui.chat_bar.want = (self.ui.history_pending || (self.ui.scroll, self.ui.scroll_cut) != before).then_some(y);
    }

    /// After a frame: the thumb was put at a place that was not read yet, and more has arrived. The screen goes on toward it until it is there or nothing is left to read.
    pub(crate) fn chat_bar_follow(&mut self) {
        if let (Some(y), Some(track), false) = (self.ui.chat_bar.want, self.ui.chat_bar.track, self.ui.history_pending) {
            self.chat_bar_go(y, track);
        }
    }

    pub(crate) fn chat_bar_json(&self) -> Value {
        let state = &self.ui.chat_bar;
        json!({"track": state.track, "thumb": state.track.map(|_| state.thumb), "above": state.place.above, "shown": state.place.shown, "below": state.place.below, "held": state.held.is_some()})
    }
}

#[cfg(test)]
#[path = "chatbar_tests.rs"]
mod tests;

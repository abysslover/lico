//! The scroll bar of the conversation (`M31-P07n`): how far up the person looks in all that was said, at the right edge beside the lines. The window holds only a part of a long
//! conversation; what lies above that part is estimated from the numbers of its lines, so that the bar does not say "this is the beginning" when it is not. A press on the bar goes there and a
//! drag follows the pointer (`scrollbar.rs`); what is not held yet is asked for as with the wheel (`scroll_rows.rs`). The box to write in is not part of it: it stands below the lines and never moves.

use serde_json::Value;

use super::controls;
use super::scrollbar::{Bar, Place, BAR};
use super::App;

#[derive(Default)]
pub struct State {
    /// What the last frame laid out: the first entry on the screen, one past the last, and how many entries end at the bottom of the screen.
    pub(crate) laid: (usize, usize, usize),
    /// The blank rows above the box in the last frame: how many the estimate asked for, and how many it took.
    pub(crate) blank: (usize, usize),
    pub(crate) bar: Bar,
    /// Where the person put the thumb's top, while what lies there is still being read.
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
        if self.full_panel_view().is_some() || self.page_active() || self.session.is_empty() && !self.active_call_open() {
            return self.ui.chat_bar.bar.hide();
        }
        let edge = width as f32;
        let line = box_top.ceil() + 1.0; // (clear of the last row above it, whose place is a fraction of a pixel lower than the box says)
        controls::fill(buf, width, height, [list_w as f32, line, edge, line + s.round().max(1.0)], super::ui::statusline::RULE_TONE);
        let track = [edge - if self.ui.times.gutter > 0 { BAR } else { 4.0 } * s, top, edge, bottom]; // (without the times only the margin is free)
        controls::fill(buf, width, height, track, super::BACKGROUND);
        match self.chat_bar_place() {
            Some(place) => self.ui.chat_bar.bar.draw(buf, (width, height), track, place, s),
            None => self.ui.chat_bar.bar.hide(),
        }
    }

    pub(crate) fn chat_bar_press(&mut self, x: f32, y: f32) -> bool {
        let s = self.ui.scale.max(1.0);
        self.ui.chat_bar.bar.press(x, y, s) && self.chat_bar_drag(y)
    }

    /// The pointer moved with the button down on the bar. True while the bar is held.
    pub(crate) fn chat_bar_drag(&mut self, y: f32) -> bool {
        let bar = &self.ui.chat_bar.bar;
        if let Some(top) = bar.pulled(y) {
            self.chat_bar_go(top);
            return true;
        }
        bar.held.is_some()
    }

    /// The thumb's top goes to `top`.
    fn chat_bar_go(&mut self, top: f32) {
        let bar = &self.ui.chat_bar.bar;
        let below = bar.place.hidden() - bar.above_at(top);
        let step = below.round() as isize - bar.place.below as isize;
        let before = (self.ui.scroll, self.ui.scroll_cut);
        if step != 0 {
            self.scroll_entries(step);
            self.dirty = true;
        }
        self.ui.chat_bar.want = (self.ui.history_pending || (self.ui.scroll, self.ui.scroll_cut) != before).then_some(top);
    }

    /// After a frame: the thumb was put at a place that was not read yet, and more has arrived. The screen goes on toward it until it is there or nothing is left to read.
    pub(crate) fn chat_bar_follow(&mut self) {
        if let (Some(top), true, false) = (self.ui.chat_bar.want, self.ui.chat_bar.bar.track.is_some(), self.ui.history_pending) {
            self.chat_bar_go(top);
        }
    }

    pub(crate) fn chat_bar_json(&self) -> Value {
        self.ui.chat_bar.bar.json()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/chatbar_tests.rs"]
mod tests;

//! The one scroll bar of the window (`M33-P50`; the owner's words of 2026-12-29: every bar can be taken and dragged, and all of them behave the same and as one expects). The conversation, a decision
//! card, the list of files and a file that is read have this bar and no other: one width, one place to take it, one shortest thumb and one set of colours. A press on the thumb holds it where it is,
//! a press beside it brings its middle to the pointer, a drag follows the pointer to the two ends and never past them, and the thumb is lighter while it can be taken and lighter still while it is held.
//! What a place on the bar means is said by whoever draws it (`Place`), and moving there is its own work.

use serde_json::{json, Value};
use winit::event::MouseScrollDelta;

use super::controls::{self, Action, Rect};
use super::App;

/// The bar's width in logical pixels, and how far beside it a press still takes it: a little more for the hand.
pub(super) const BAR: f32 = 6.0;
const SLACK: (f32, f32) = (8.0, 4.0);
/// The shortest thumb, in logical pixels, and the most of its track that this may be: a long text still leaves something to take hold of, and in a low one it still has a way to go.
const THUMB_MIN: f32 = 32.0;
const THUMB_PART: f32 = 0.4;
const TRACK_TONE: u32 = 0xFF1C_232C;
const THUMB_TONE: u32 = 0xFF55_6272;
const THUMB_OVER_TONE: u32 = 0xFF6E_7D90;
const THUMB_HELD_TONE: u32 = 0xFF8A_9BB0;

/// Where the screen is among the entries: how many are above it, on it and below it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Place {
    pub above: f32,
    pub shown: f32,
    pub below: f32,
}

impl Place {
    /// `page` of `total` lines are on the screen, and `at` are above them.
    pub(crate) fn lines(at: usize, page: usize, total: usize) -> Place {
        Place { above: at as f32, shown: page as f32, below: total.saturating_sub(at + page) as f32 }
    }

    pub(crate) fn hidden(&self) -> f32 {
        self.above + self.below
    }

    /// The thumb inside the track: its top and bottom. None when everything is on the screen.
    pub(crate) fn thumb(&self, top: f32, bottom: f32, least: f32) -> Option<(f32, f32)> {
        let room = bottom - top;
        if self.hidden() < 1.0 || room <= 0.0 {
            return None;
        }
        let tall = (room * self.shown / (self.hidden() + self.shown)).max(least.min(room * THUMB_PART));
        let y = top + (room - tall) * self.above / self.hidden();
        Some((y, y + tall))
    }
}

/// A bar on the screen, from the last frame.
#[derive(Default)]
pub(crate) struct Bar {
    pub place: Place,
    pub track: Option<Rect>,
    pub thumb: Rect,
    /// While the button is down on it: how far below the thumb's top the pointer took it.
    pub held: Option<f32>,
    over: bool,
}

impl Bar {
    /// Draws the bar in `track` for `place`; nothing when all is on the screen, and then it is not held any more.
    pub(crate) fn draw(&mut self, buf: &mut [u32], (width, height): (usize, usize), track: Rect, place: Place, s: f32) {
        let Some((y0, y1)) = place.thumb(track[1], track[3], THUMB_MIN * s) else { return self.hide() };
        (self.place, self.track, self.thumb) = (place, Some(track), [track[0], y0, track[2], y1]);
        controls::fill(buf, width, height, track, TRACK_TONE);
        controls::fill(buf, width, height, self.thumb, if self.held.is_some() { THUMB_HELD_TONE } else if self.over { THUMB_OVER_TONE } else { THUMB_TONE });
    }

    pub(crate) fn hide(&mut self) {
        (self.track, self.held, self.over) = (None, None, false);
    }

    fn meets(&self, x: f32, y: f32, s: f32) -> bool {
        self.track.is_some_and(|t| x >= t[0] - SLACK.0 * s && x < t[2] + SLACK.1 * s && y >= t[1] && y < t[3])
    }

    /// A press at a place: on the thumb it is taken where it is, beside it the thumb comes to the pointer. True when the press was the bar's.
    pub(crate) fn press(&mut self, x: f32, y: f32, s: f32) -> bool {
        let on = self.meets(x, y, s);
        if on {
            let [_, y0, _, y1] = self.thumb;
            self.held = Some(if (y0..y1).contains(&y) { y - y0 } else { (y1 - y0) / 2.0 });
        }
        on
    }

    /// Where the thumb's top belongs with the pointer at `y`, while it is held.
    pub(crate) fn pulled(&self, y: f32) -> Option<f32> {
        self.track.and(self.held).map(|held| y - held)
    }

    /// How many entries are above the screen when the thumb's top is at `y`.
    pub(crate) fn above_at(&self, y: f32) -> f32 {
        let Some([_, top, _, bottom]) = self.track else { return self.place.above };
        let room = (bottom - top - (self.thumb[3] - self.thumb[1])).max(1.0);
        self.place.hidden() * ((y - top) / room).clamp(0.0, 1.0)
    }

    /// The line at the top of the screen for the pointer at `y`, while the bar is held.
    pub(crate) fn line_at(&self, y: f32) -> Option<usize> {
        self.pulled(y).map(|top| self.above_at(top).round() as usize)
    }

    /// The button went up. True when it had held the bar.
    pub(crate) fn release(&mut self) -> bool {
        self.held.take().is_some()
    }

    /// The pointer is at a place (none: it left the window). True when the thumb looks different now.
    fn hover(&mut self, at: Option<(f32, f32)>, s: f32) -> bool {
        let over = at.is_some_and(|(x, y)| self.meets(x, y, s));
        std::mem::replace(&mut self.over, over) != over
    }

    pub(crate) fn json(&self) -> Value {
        json!({"track": self.track, "thumb": self.track.map(|_| self.thumb), "above": self.place.above, "shown": self.place.shown, "below": self.place.below, "held": self.held.is_some()})
    }
}

impl App {
    /// How many lines a turn of the wheel is: three for a notch, up is more than 0. What a touch pad says of less than a line is kept for the next turn the same way, so that a slow finger moves the text too.
    pub(crate) fn wheel_lines(&mut self, delta: &MouseScrollDelta) -> isize {
        let far = match delta {
            MouseScrollDelta::LineDelta(_, y) => f64::from(*y) * 3.0,
            MouseScrollDelta::PixelDelta(p) => p.y / f64::from(self.line_h() * self.ui.scale.max(1.0)),
        };
        let rest = if self.ui.wheel_rest * far > 0.0 { self.ui.wheel_rest } else { 0.0 };
        let lines = (rest + far).trunc();
        self.ui.wheel_rest = rest + far - lines;
        lines as isize
    }

    /// The pointer moved, or left the window: the thumb under it is lighter. True when something is to be drawn again.
    pub(crate) fn bars_hover(&mut self, at: Option<(f32, f32)>) -> bool {
        let s = self.ui.scale.max(1.0);
        let [text, choices] = &mut self.ui.over.bars;
        [&mut self.ui.chat_bar.bar, &mut self.ui.files_bar, text, choices].into_iter().fold(false, |changed, bar| bar.hover(at, s) | changed)
    }

    /// A press on a bar of what lies over the conversation or takes its place: a card, or the files. `hit` is what else the press would be on: a bar is only under what belongs to it. True when the press was the bar's.
    pub(crate) fn panel_bar_press(&mut self, hit: &Option<Action>, x: f32, y: f32) -> bool {
        match hit {
            None => self.card_bar_press(x, y) || self.files_bar_press(x, y),
            Some(Action::ModalBackdrop | Action::OverChat(_)) => self.card_bar_press(x, y),
            Some(Action::Files(_)) => self.files_bar_press(x, y),
            _ => false,
        }
    }

    /// The pointer moved with the button down on a bar. True while one is held.
    pub(crate) fn bars_drag(&mut self, y: f32) -> bool {
        self.card_bar_drag(y) || self.files_bar_drag(y) || self.chat_bar_drag(y)
    }

    /// The button went up. True when it had held a bar.
    pub(crate) fn bars_release(&mut self) -> bool {
        let [text, choices] = &mut self.ui.over.bars;
        let held = [&mut self.ui.chat_bar.bar, &mut self.ui.files_bar, text, choices].into_iter().fold(false, |held, bar| bar.release() | held);
        self.dirty |= held;
        held
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/scrollbar_tests.rs"]
mod tests;

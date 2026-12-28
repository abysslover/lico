//! `M33-P36`: a decision card longer than the window is scrolled (the owner's words of 2026-12-28: a long decision can be read to its end with a scroll bar). What is asked, the background and the
//! choices with all that speaks for and against them are one text that is never cut; the way back above it and the note with `Send` under it stand still. The wheel, Page Up, Page Down, the arrows
//! and the bar at the right edge move the text, over the conversation and in the Dashboard alike.

use serde_json::{json, Value};

use super::board_ui::Look;
use super::chatbar::{Place, BAR, GRAB, THUMB_HELD_TONE, THUMB_MIN, THUMB_TONE, TRACK_TONE};
use super::controls::{self, Rect};
use super::dashboard_ui::{Dashboard, Line, Row};
use super::App;

/// How many lines an arrow moves the text by when what it goes to is not in sight.
const STEP: usize = 3;

/// A card as the window shows it: its lines in sight, and which part of the whole they are.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    /// All lines of the card: `head` lines that stand still, `total` that are scrolled, and those under them, which stand still too.
    all: Vec<Line>,
    head: usize,
    total: usize,
    /// How many of the scrolled lines are in sight, and how many are above them.
    page: usize,
    at: usize,
}

impl Sheet {
    /// The lines `head`, `text` and `foot` in `rows` rows, scrolled by `at` lines or as far as it goes; at least `least` lines of the text are shown.
    pub(super) fn new((head, text, foot): (Vec<Line>, Vec<Line>, Vec<Line>), rows: usize, least: usize, at: usize) -> Sheet {
        let (top, total) = (head.len(), text.len());
        let page = rows.saturating_sub(top + foot.len()).max(least).min(total);
        Sheet { all: head.into_iter().chain(text).chain(foot).collect(), head: top, total, page, at: at.min(total - page) }
    }

    /// The number in the whole card of the line `shown` of those in sight.
    pub(crate) fn whole(&self, shown: usize) -> usize {
        match shown {
            i if i < self.head => i,
            i if i < self.head + self.page => i + self.at,
            i => i + self.total - self.page,
        }
    }

    /// Where the line `whole` of the card stands among those in sight, if it is.
    pub(crate) fn shown(&self, whole: usize) -> Option<usize> {
        (0..self.all.len() - self.total + self.page).find(|i| self.whole(*i) == whole)
    }

    pub(crate) fn lines(&self) -> Vec<Line> {
        let end = self.head + self.total;
        [&self.all[..self.head], &self.all[self.head + self.at..self.head + self.at + self.page], &self.all[end..]].concat()
    }

    pub(super) fn focus(&mut self, line: Option<usize>, tab: usize) {
        if let Some(line) = line.and_then(|at| self.all.get_mut(at)) {
            line.look.focus(tab);
        }
    }

    /// The choice whose first line is above the lines in sight while its further ones begin them, and the line in sight they begin at: they stand in its box.
    pub(crate) fn above(&self) -> Option<(usize, Look)> {
        let from = self.head + self.at;
        self.all[self.head..].get(self.at).filter(|l| self.at > 0 && matches!(l.look, Look::More(_)))?;
        self.all[self.head..from].iter().rev().find(|l| !matches!(l.look, Look::More(_))).filter(|l| matches!(l.look, Look::Radio { .. })).map(|l| (self.head, l.look.clone()))
    }

    /// How far the text has to be scrolled so that the line `whole` is in sight with the further lines of its choice, or as many of them as fit.
    fn reach(&self, whole: usize) -> usize {
        let Some(line) = whole.checked_sub(self.head).filter(|l| *l < self.total) else { return self.at };
        let more = self.all[whole + 1..].iter().take_while(|l| matches!(l.row, Row::Part(_))).count();
        self.at.max((line + more + 1).saturating_sub(self.page)).min(line)
    }

    fn rows(&self) -> Vec<(String, Row)> {
        self.all.iter().map(|l| (l.text.clone(), l.row.clone())).collect()
    }

    fn place(&self) -> Place {
        Place { above: self.at as f32, shown: self.page as f32, below: (self.total - self.page - self.at) as f32 }
    }
}

/// The bar of the card on the screen, from the last frame.
#[derive(Default)]
pub(crate) struct Bar {
    place: Place,
    track: Option<Rect>,
    thumb: Rect,
    /// While the button is down on it: how far below the thumb's top the pointer took it.
    held: Option<f32>,
}

impl App {
    /// The room at the right of a card that its bar takes.
    pub(crate) fn card_bar_room(s: f32) -> f32 {
        (2.0 * BAR * s).ceil()
    }

    /// The card that is open, over the conversation or in the Dashboard.
    pub(crate) fn card_sheet(&self) -> Option<Sheet> {
        let d = self.dashboard_ref().filter(|d| d.solo || d.expanded.is_some())?;
        Some(self.sheet_of(d, &|id| self.session_word(id)))
    }

    pub(super) fn sheet_of(&self, d: &Dashboard, name: &dyn Fn(&str) -> String) -> Sheet {
        d.card_sheet(self.clock_now(), name, if d.solo { self.ui.over.size } else { (self.ui.panel_rows, self.ui.panel_cols) })
    }

    fn card_scroll_to(&mut self, at: usize) {
        let Some(most) = self.card_sheet().map(|c| c.total - c.page) else { return };
        if let Some(d) = self.dashboard_mut() {
            d.scroll = at.min(most);
        }
        self.dirty = true;
    }

    /// The text moves until the line `whole` is in sight.
    pub(super) fn card_bring(&mut self, card: &Sheet, whole: usize) {
        self.card_scroll_to(card.reach(whole));
    }

    /// The wheel over an open card: `lines` up (more than 0) or down. True when a card is open: what lies behind it does not move.
    pub(crate) fn card_wheel(&mut self, lines: isize) -> bool {
        let Some(card) = self.card_sheet() else { return false };
        self.card_scroll_to(card.at.saturating_add_signed(-lines));
        true
    }

    /// Page Down and Page Up: a page less one line, so that the eye finds where it was.
    pub(super) fn card_page(&mut self, down: bool) {
        let Some(card) = self.card_sheet() else { return };
        let step = card.page.saturating_sub(1).max(1);
        self.card_scroll_to(if down { card.at + step } else { card.at.saturating_sub(step) });
    }

    /// Down and Up in an open card: to the next line that can be pressed when it is in sight, else the text moves until it is, so that nothing is passed unread.
    pub(super) fn card_arrow(&mut self, down: bool) {
        let (Some(card), Some(focus)) = (self.card_sheet(), self.dashboard_ref().map(|d| d.focus)) else { return };
        let stops = Dashboard::stops(&card.rows());
        let to = match (down, focus) {
            (true, None) => stops.first().copied(),
            (true, Some(f)) => stops.iter().copied().find(|s| *s > f),
            (false, f) => f.and_then(|f| stops.iter().copied().rev().find(|s| *s < f)),
        };
        let (first, end) = (card.head, card.head + card.total);
        // a line that stands still is always in sight: from the text the end (or the beginning) of the text comes before it
        let far = match to {
            Some(t) if t >= first && t < end => (t >= first + card.at + card.page && down) || (t < first + card.at && !down),
            Some(t) if t >= end => down && focus.is_none_or(|f| f < end) && card.at + card.page < card.total,
            _ => !down && focus.is_some_and(|f| f >= first && f < end) && card.at > 0,
        };
        if far {
            return self.card_scroll_to(if down { card.at + STEP } else { card.at.saturating_sub(STEP) });
        }
        if let Some(d) = self.dashboard_mut() {
            d.focus = to.or(focus.filter(|_| down));
            d.scroll = to.map_or(card.at, |t| card.reach(t));
        }
    }

    /// Draws the bar of an open card whose text goes on, at the right of `right` beside the lines of `ranges`.
    pub(crate) fn draw_card_bar(&mut self, buf: &mut [u32], (width, height): (usize, usize), right: f32, ranges: &[Option<(f32, f32)>], s: f32) {
        self.ui.over.bar.track = None;
        let drawn = self.card_sheet().and_then(|card| {
            let mut rows = ranges.get(card.head..card.head + card.page)?.iter().flatten();
            let (top, first_end) = *rows.next()?;
            let bottom = rows.last().map_or(first_end, |r| r.1);
            let thumb = card.place().thumb(top, bottom, (THUMB_MIN * s).min((bottom - top) * 0.4))?;
            Some((card.place(), [right, top, right + (BAR * s).round(), bottom], thumb))
        });
        let bar = &mut self.ui.over.bar;
        let Some((place, track, (y0, y1))) = drawn else {
            bar.held = None;
            return;
        };
        (bar.place, bar.track, bar.thumb) = (place, Some(track), [track[0], y0, track[2], y1]);
        controls::fill(buf, width, height, track, TRACK_TONE);
        controls::fill(buf, width, height, bar.thumb, if bar.held.is_some() { THUMB_HELD_TONE } else { THUMB_TONE });
    }

    /// A press on the bar: on the thumb it is taken where it is, beside it the thumb comes to the pointer. True when the press was the bar's.
    pub(crate) fn card_bar_press(&mut self, x: f32, y: f32) -> bool {
        let slack = (GRAB - BAR) * 0.5 * self.ui.scale.max(1.0);
        if self.card_sheet().is_none() {
            return false;
        }
        let bar = &mut self.ui.over.bar;
        if !bar.track.is_some_and(|t| x >= t[0] - slack && x < t[2] + slack && y >= t[1] && y < t[3]) {
            return false;
        }
        let [_, y0, _, y1] = bar.thumb;
        bar.held = Some(if (y0..y1).contains(&y) { y - y0 } else { (y1 - y0) / 2.0 });
        self.card_bar_drag(y)
    }

    /// The pointer moved with the button down on the bar. True while the bar is held.
    pub(crate) fn card_bar_drag(&mut self, y: f32) -> bool {
        let bar = &self.ui.over.bar;
        let (Some(held), Some(track)) = (bar.held, bar.track) else { return false };
        let below = bar.place.below_at(y - held, track[1], track[3], bar.thumb[3] - bar.thumb[1]);
        self.card_scroll_to((bar.place.above + bar.place.below - below).round().max(0.0) as usize);
        true
    }

    /// The button went up. True when it had held the bar.
    pub(crate) fn card_bar_release(&mut self) -> bool {
        let held = self.ui.over.bar.held.take().is_some();
        self.dirty |= held;
        held
    }

    /// The text of the open card in the window's dump: the lines above, in sight and below, and where the bar was drawn.
    pub(crate) fn card_scroll_json(&self) -> Value {
        let Some(card) = self.card_sheet() else { return Value::Null };
        let bar = &self.ui.over.bar;
        json!({"above": card.at, "shown": card.page, "below": card.total - card.page - card.at, "track": bar.track, "thumb": bar.track.map(|_| bar.thumb)})
    }
}

#[cfg(test)]
#[path = "cardscroll_tests.rs"]
mod tests;

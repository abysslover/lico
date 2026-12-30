//! `M33-P36`: a decision card longer than the window is scrolled (the owner's words of 2026-12-28: a long decision can be read to its end with a scroll bar). Nothing of it is ever cut.
//! `M33-P50`: the background and the choices are two areas with a bar each (the owner's words of 2026-12-29: a long background pushed the choices out of the window; its height is fixed, it is scrolled
//! in its own area, and the choices are always there on the first page). The choices get the lines they need and the background what they leave, never less than a few lines; only when the choices
//! alone are too many for the window are they scrolled too. What is asked above them and the note with `Send` under them stand still, over the conversation and in the Dashboard alike. The heights
//! are the card's and do not change while it is scrolled.

use serde_json::{json, Value};

use super::board_ui::Look;
use super::controls;
use super::dashboard_ui::{Dashboard, Line, Row};
use super::scrollbar::{Place, BAR};
use super::App;

/// How many lines an arrow moves the choices by when what it goes to is not in sight.
const STEP: usize = 3;
/// The lines of the background and of the choices that are shown at least, however low the window is.
const LEAST: (usize, usize) = (6, 3);
/// The line above and under an area that is scrolled.
const RULE: u32 = 0xFF35_4356;
/// The two areas.
pub(super) const TEXT: usize = 0;
pub(super) const CHOICES: usize = 1;

/// A part of a card that is scrolled by itself: its first line in the card, how many it has, how many of them are in sight and how many are above those.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Area {
    from: usize,
    total: usize,
    page: usize,
    at: usize,
}

impl Area {
    fn new(from: usize, total: usize, page: usize, at: usize) -> Area {
        Area { from, total, page, at: at.min(total - page) }
    }

    fn most(&self) -> usize {
        self.total - self.page
    }

    fn has(&self, whole: usize) -> bool {
        (self.from..self.from + self.total).contains(&whole)
    }
}

/// A card as the window shows it: its lines, and which of them are in sight.
#[derive(Clone, Debug, Default)]
pub(crate) struct Sheet {
    /// All lines of the card: those that stand still above the background, the background, an empty one, the choices, and those that stand still under them.
    all: Vec<Line>,
    areas: [Area; 2],
}

impl Sheet {
    /// The four parts of a card in `rows` rows, the background and the choices scrolled by `at` lines or as far as they go.
    pub(super) fn new([head, text, choices, foot]: [Vec<Line>; 4], rows: usize, at: [usize; 2]) -> Sheet {
        let (top, t, c) = (head.len(), text.len(), choices.len());
        let gap = (t > 0 && c > 0).then(|| Line { text: " ".into(), row: Row::Nothing, look: Look::Plain });
        let between = usize::from(gap.is_some());
        let room = rows.saturating_sub(top + between + foot.len());
        let least = LEAST.0.min(room.saturating_sub(LEAST.1)).max(2);
        let shown = room.saturating_sub(c).max(least).min(t);
        let areas = [Area::new(top, t, shown, at[TEXT]), Area::new(top + t + between, c, room.saturating_sub(shown).max(LEAST.1).min(c), at[CHOICES])];
        Sheet { all: head.into_iter().chain(text).chain(gap).chain(choices).chain(foot).collect(), areas }
    }

    /// The number in the whole card of the line `shown` of those in sight.
    pub(crate) fn whole(&self, shown: usize) -> usize {
        let mut line = shown;
        for a in &self.areas {
            if line < a.from {
                break;
            }
            if line < a.from + a.page {
                return line + a.at;
            }
            line += a.most();
        }
        line
    }

    fn in_sight(&self) -> usize {
        self.all.len() - self.areas.iter().map(Area::most).sum::<usize>()
    }

    /// Where the line `whole` of the card stands among those in sight, if it is.
    pub(crate) fn shown(&self, whole: usize) -> Option<usize> {
        (0..self.in_sight()).find(|i| self.whole(*i) == whole)
    }

    pub(crate) fn lines(&self) -> Vec<Line> {
        (0..self.in_sight()).map(|i| self.all[self.whole(i)].clone()).collect()
    }

    /// The first line of an area among those in sight.
    fn first(&self, area: usize) -> usize {
        self.areas[area].from - if area == CHOICES { self.areas[TEXT].most() } else { 0 }
    }

    pub(super) fn focus(&mut self, line: Option<usize>, tab: usize) {
        if let Some(line) = line.and_then(|at| self.all.get_mut(at)) {
            line.look.focus(tab);
        }
    }

    /// The choice whose first line is above the choices in sight while its further ones begin them, and the line in sight they begin at: they stand in its box.
    pub(crate) fn above(&self) -> Option<(usize, Look)> {
        let a = self.areas[CHOICES];
        let from = a.from + a.at;
        self.all.get(from).filter(|l| a.at > 0 && matches!(l.look, Look::More(_)))?;
        self.all[a.from..from].iter().rev().find(|l| !matches!(l.look, Look::More(_))).filter(|l| matches!(l.look, Look::Radio { .. })).map(|l| (self.first(CHOICES), l.look.clone()))
    }

    /// How far the choices have to be scrolled so that the line `whole` is in sight with the further lines of its choice, or as many of them as fit.
    fn reach(&self, whole: usize) -> usize {
        let a = self.areas[CHOICES];
        if !a.has(whole) {
            return a.at;
        }
        let line = whole - a.from;
        let more = self.all[whole + 1..].iter().take_while(|l| matches!(l.row, Row::Part(_))).count();
        a.at.max((line + more + 1).saturating_sub(a.page)).min(line)
    }

    fn rows(&self) -> Vec<(String, Row)> {
        self.all.iter().map(|l| (l.text.clone(), l.row.clone())).collect()
    }

    fn place(&self, area: usize) -> Place {
        let a = self.areas[area];
        Place::lines(a.at, a.page, a.total)
    }
}

impl App {
    /// The room at the right of a card that its bars take.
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

    fn card_scroll_to(&mut self, area: usize, at: usize) {
        let Some(most) = self.card_sheet().map(|c| c.areas[area].most()) else { return };
        if let Some(d) = self.dashboard_mut() {
            d.scroll[area] = at.min(most);
        }
        self.dirty = true;
    }

    /// The choices move until the line `whole` is in sight.
    pub(super) fn card_bring(&mut self, card: &Sheet, whole: usize) {
        self.card_scroll_to(CHOICES, card.reach(whole));
    }

    /// The choices move until the option `id` is in sight.
    pub(super) fn card_bring_choice(&mut self, id: &str) {
        let Some(card) = self.card_sheet() else { return };
        if let Some(whole) = card.rows().iter().position(|(_, row)| matches!(row, Row::Option(of) if of == id)) {
            self.card_bring(&card, whole);
        }
    }

    /// The area the wheel moves: the one that goes on; when both do, the one the pointer is on (what stands still belongs to the area beside it).
    fn card_area(&self, card: &Sheet) -> usize {
        match card.areas.map(|a| a.most() > 0) {
            [true, true] => usize::from(self.ui.over.choices_top.is_some_and(|y| self.ui.mouse.1 as f32 >= y)),
            [_, choices] => usize::from(choices),
        }
    }

    /// The wheel over an open card: `lines` up (more than 0) or down. True when a card is open: what lies behind it does not move.
    pub(crate) fn card_wheel(&mut self, lines: isize) -> bool {
        let Some(card) = self.card_sheet() else { return false };
        let area = self.card_area(&card);
        self.card_scroll_to(area, card.areas[area].at.saturating_add_signed(-lines));
        true
    }

    /// Page Down and Page Up: a page less one line, so that the eye finds where it was; the background to its end, then the choices when they go on, and back the same way.
    pub(super) fn card_page(&mut self, down: bool) {
        let Some(card) = self.card_sheet() else { return };
        let goes = |a: &Area| if down { a.at < a.most() } else { a.at > 0 };
        let order = if down { [TEXT, CHOICES] } else { [CHOICES, TEXT] };
        let Some(area) = order.into_iter().find(|k| goes(&card.areas[*k])) else { return };
        let (at, step) = (card.areas[area].at, card.areas[area].page.saturating_sub(1).max(1));
        self.card_scroll_to(area, if down { at + step } else { at.saturating_sub(step) });
    }

    /// Down and Up in an open card: to the next line that can be pressed. The choices that go on move until it is in sight, so that none of them is passed unread.
    pub(super) fn card_arrow(&mut self, down: bool) {
        let (Some(card), Some(focus)) = (self.card_sheet(), self.dashboard_ref().map(|d| d.focus)) else { return };
        let stops = Dashboard::stops(&card.rows());
        let to = match (down, focus) {
            (true, None) => stops.first().copied(),
            (true, Some(f)) => stops.iter().copied().find(|s| *s > f),
            (false, f) => f.and_then(|f| stops.iter().copied().rev().find(|s| *s < f)),
        };
        let a = card.areas[CHOICES];
        let (first, end) = (a.from, a.from + a.total);
        // a line that stands still is always in sight: from the choices their end (or their beginning) comes before it
        let far = match to {
            Some(t) if a.has(t) => (t >= first + a.at + a.page && down) || (t < first + a.at && !down),
            Some(t) if t >= end => down && focus.is_none_or(|f| f < end) && a.at < a.most(),
            _ => !down && focus.is_some_and(|f| a.has(f)) && a.at > 0,
        };
        if far {
            return self.card_scroll_to(CHOICES, if down { a.at + STEP } else { a.at.saturating_sub(STEP) });
        }
        if let Some(d) = self.dashboard_mut() {
            d.focus = to.or(focus.filter(|_| down));
            d.scroll[CHOICES] = to.map_or(a.at, |t| card.reach(t));
        }
    }

    /// Draws the bars of an open card at `right`, each beside the lines of its area among `ranges`, and a thin line from `left` above and under an area that is scrolled.
    pub(crate) fn draw_card_bars(&mut self, buf: &mut [u32], (width, height): (usize, usize), (left, right): (f32, f32), ranges: &[Option<(f32, f32)>], s: f32) {
        let card = self.card_sheet().unwrap_or_default();
        let over = &mut self.ui.over;
        over.choices_top = None;
        for (k, a) in card.areas.iter().enumerate() {
            let first = card.first(k);
            let seen: Vec<(f32, f32)> = ranges.iter().skip(first).take(a.page).copied().flatten().collect();
            let (Some(top), Some(bottom)) = (seen.first().map(|r| r.0), seen.last().map(|r| r.1)) else {
                over.bars[k].hide();
                continue;
            };
            if k == CHOICES {
                over.choices_top = Some(top);
            }
            over.bars[k].draw(buf, (width, height), [right, top, right + (BAR * s).round(), bottom], card.place(k), s);
            if a.most() == 0 {
                continue;
            }
            for beside in [first.checked_sub(1), Some(first + a.page)] {
                let Some((y0, y1)) = beside.and_then(|i| ranges.get(i).copied().flatten()) else { continue }; // (an empty line)
                let y = ((y0 + y1) * 0.5).round();
                controls::fill(buf, width, height, [left, y, right + (BAR * s).round(), y + s.round().max(1.0)], RULE);
            }
        }
    }

    /// A press on a bar of the card. True when the press was the bar's.
    pub(crate) fn card_bar_press(&mut self, x: f32, y: f32) -> bool {
        let s = self.ui.scale.max(1.0);
        self.card_sheet().is_some() && self.ui.over.bars.iter_mut().any(|bar| bar.press(x, y, s)) && self.card_bar_drag(y)
    }

    /// The pointer moved with the button down on a bar. True while one is held.
    pub(crate) fn card_bar_drag(&mut self, y: f32) -> bool {
        let Some((area, at)) = self.ui.over.bars.iter().enumerate().find_map(|(k, bar)| Some((k, bar.line_at(y)?))) else { return false };
        self.card_scroll_to(area, at);
        true
    }

    /// The background of the open card in the window's dump, and its choices: the lines above, in sight and below, and where the bar was drawn.
    pub(crate) fn card_scroll_json(&self) -> Value {
        let Some(card) = self.card_sheet() else { return Value::Null };
        let one = |k: usize| {
            let (a, bar) = (card.areas[k], &self.ui.over.bars[k]);
            json!({"above": a.at, "shown": a.page, "below": a.most() - a.at, "track": bar.track, "thumb": bar.track.map(|_| bar.thumb)})
        };
        let mut said = one(TEXT);
        said["choices"] = one(CHOICES);
        said
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/cardscroll_tests.rs"]
mod tests;

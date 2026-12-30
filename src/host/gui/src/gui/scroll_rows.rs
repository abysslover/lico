//! Scrolling by what is shown, in whole rows (`M25-P26`, the owner's report of 2026-11-28 on an agy conversation opened from Chats). The window counts where it is looking as lines of the log
//! from the bottom (`ui.scroll`), which keeps the place when lines arrive or are put above; but an answer is shown folded as one row (`▸ the first words  / 16 lines`), so a step of the
//! wheel (3 lines) or a page key (20 lines) cut the last block short ("/ 16 lines" became "/ 13 lines"), took the bottom rows away one by one and showed nothing new above them. Here a step
//! is a number of **rows as shown**: the screen ends at the start of the block that many rows up, the top of what is held is where the screen is still full (never blank rows below
//! the last line), and a screen that is not full while more is known to be above it asks the host for the page above at once, so that what is seen first is a full screen and not the
//! few lines the session was opened with.

use super::App;

type Entry = (usize, i64, String, u16);

/// How many rows are "two screens" when the height of the screen is not known yet.
const NEAR_TOP: usize = 15;
/// The window asks by itself (a screen that is not full, a screen scrolled up near the top of what is held) only while it holds fewer lines than this. The chat does not show the lines of the tools,
/// and a program that works for long writes hundreds of them between two sayings: over eight conversations of 2026-12-25 the 45 last sayings of a screen took up to 2,167 lines (`M31-P07n`).
/// What the person scrolls to is read as it always was, a page at a time, with no such limit.
const AUTO_FILL_LINES: usize = 4000;

/// How many rows of the screen an entry takes: its width in columns over the width of the screen, at least one.
pub(super) fn rows_of(entry: &Entry, cols: usize) -> usize {
    (super::ui::display_cols(&entry.2).max(1) + cols.max(1) - 1) / cols.max(1)
}

/// How many entries, counted from the first, fill `rows_avail` rows (all of them when they do not fill it): the screen cannot end above the last of these. One that would go over is not
/// counted, as a frame leaves it out: with it, the first entry had no room at the top and was never seen.
fn fill_count(shown: &[Entry], rows_avail: usize, cols: usize) -> usize {
    let mut used = 0;
    for (n, entry) in shown.iter().enumerate() {
        used += rows_of(entry, cols);
        if used >= rows_avail {
            return if used > rows_avail { n.max(1) } else { n + 1 };
        }
    }
    shown.len()
}

/// How many of `entries` take `rows` rows together; the last one may go over.
fn steps<'a>(entries: impl Iterator<Item = &'a Entry>, rows: usize, cols: usize) -> usize {
    let (mut used, mut taken) = (0, 0);
    for entry in entries {
        if used >= rows {
            break;
        }
        (used, taken) = (used + rows_of(entry, cols), taken + 1);
    }
    taken
}

/// How many entries at the end are of one line.
fn pieces_ending(shown: &[Entry]) -> usize {
    shown.last().map_or(0, |last| shown.iter().rev().take_while(|entry| entry.0 == last.0).count())
}

impl App {
    /// The entries of the transcript as shown, the number of lines of the log, and how many of the entries are at or above the bottom of the screen (a block cut through counts).
    fn stops(&self) -> Option<(Vec<Entry>, usize, usize)> {
        let total = self.view.as_ref()?.lines.len();
        let shown = self.visible_transcript_lines(total);
        let end = total - self.ui.scroll.min(total);
        let count = shown.partition_point(|entry| entry.0 < end);
        let cut = self.ui.scroll_cut.min(pieces_ending(&shown[..count]).saturating_sub(1));
        Some((shown, total, count - cut))
    }

    /// Whether the end of the conversation is below the screen.
    pub(crate) fn looks_back(&self) -> bool {
        self.ui.scroll > 0 || self.ui.scroll_cut > 0
    }

    /// The entries of the first `raw_end` lines, without those of the last line that are below the screen: a line of many rows is several entries, and the screen may end between two of them.
    pub(crate) fn shown_above(&self, raw_end: usize) -> Vec<Entry> {
        let mut shown = self.visible_transcript_lines(raw_end);
        let cut = self.ui.scroll_cut.min(pieces_ending(&shown).saturating_sub(1));
        shown.truncate(shown.len() - cut);
        shown
    }

    /// A step of the wheel: as many entries as take that many rows, at least one, so that a step over long lines does not jump past what was not read.
    pub(crate) fn scroll_rows(&mut self, rows: isize) {
        let Some((shown, _, count)) = self.stops().filter(|_| self.ui.fill.1 > 0) else { return self.scroll_entries(rows) };
        let cols = self.ui.fill.1;
        let far = rows.unsigned_abs();
        let taken = if rows > 0 { steps(shown[..count].iter().rev(), far, cols) } else { steps(shown[count..].iter(), far, cols) };
        self.scroll_entries(if taken == 0 { rows } else { taken as isize * rows.signum() });
    }

    /// Moves the screen up (`entries > 0`) or down by that many entries as shown. Up never goes past the point where the screen is still full, and never moves the screen down by itself.
    pub(crate) fn scroll_entries(&mut self, rows: isize) {
        self.ui.chat_bar.want = None; // (a step of the person, or of the bar, which sets it again)
        if rows == 0 {
            return self.scroll_by(0); // (a small step of a touch pad: nothing moves, the top may still ask for the page above)
        }
        let Some((shown, total, count)) = self.stops() else { return };
        let (rows_avail, cols) = (self.rows_looking_back(), self.ui.fill.1);
        let mut want = (count as isize - rows).clamp(0, shown.len() as isize) as usize;
        let floor = if rows_avail > 0 { fill_count(&shown, rows_avail, cols).min(count) } else { 0 };
        if rows > 0 {
            want = want.max(floor);
        }
        let within = want > 0 && shown.get(want).is_some_and(|entry| entry.0 == shown[want - 1].0); // the screen ends inside a long line
        let end = shown.get(want).map_or(total, |entry| entry.0 + usize::from(within));
        let cut = if within { shown[want..].iter().take_while(|entry| entry.0 == shown[want].0).count() } else { 0 };
        let back = (total - end) as isize - self.ui.scroll as isize;
        let near = rows > 0 && want.saturating_sub(floor) < 2 * rows_avail.max(NEAR_TOP);
        if near {
            self.ui.ask_more = AUTO_FILL_LINES; // the person looks up: pages are read until one shows something, however many go into a folded or hidden block
            if !self.ui.history_pending {
                self.ui.ask_mark = None; // (the mark of a page on its way stays: without it nobody could tell that the page showed something, and one more was read)
            }
        }
        if rows < 0 || back != 0 || cut != self.ui.scroll_cut {
            self.scroll_by(back); // (a step up that moves nothing is not a return to the bottom)
            self.ui.scroll_cut = cut;
        }
        if near {
            self.ask_older(); // within two screens of the top of what is held: the page above is on its way before it is needed (`fill_older` goes on asking as pages arrive)
        }
    }

    /// A page key: the rows of one screen less one, so that the last row seen stays in sight.
    pub(crate) fn scroll_page(&mut self, up: bool) {
        let Some((shown, _, count)) = self.stops() else { return };
        let (rows_avail, cols) = self.ui.fill;
        let page = if rows_avail == 0 { 20 } else { rows_avail.saturating_sub(1).max(1) };
        let (mut used, mut taken) = (0, 0isize);
        let side: Box<dyn Iterator<Item = &Entry>> = if up { Box::new(shown[..count].iter().rev()) } else { Box::new(shown[count..].iter()) };
        for entry in side {
            let rows = if rows_avail == 0 { 1 } else { rows_of(entry, cols) };
            if taken > 0 && used + rows > page {
                break;
            }
            (used, taken) = (used + rows, taken + 1);
        }
        self.scroll_entries(if up { taken } else { -taken });
    }

    /// Asks the host for the page above the first line held, unless one is on its way or the host said that nothing is above it (or nothing is held yet).
    pub(crate) fn ask_older(&mut self) {
        let Some(view) = self.view.as_ref() else { return };
        let Some(first_seq) = view.lines.front().map(|line| line.0) else { return };
        if self.ui.history_pending || first_seq <= self.ui.oldest_known {
            return;
        }
        // A page that put nothing new on the screen (its lines went into the folded block that was already the first row: one answer of thousands of lines) is not followed by another until a row is added:
        // a screen that only such an answer fills would otherwise read the whole transcript. (A step of the person takes the mark away: see `scroll_rows` and `read_on`.)
        let entries = self.visible_transcript_lines(view.lines.len()).len();
        if self.ui.ask_mark.is_some_and(|mark| entries <= mark) {
            return;
        }
        self.ui.ask_mark = Some(entries);
        (self.ui.history_pending, self.ui.history_before) = (true, first_seq);
        self.ui.history_requests += 1;
        let msg = format!("{{\"op\":\"history\",\"session\":\"{}\",\"before\":{first_seq},\"limit\":{}}}", self.session, super::ui::HISTORY_PAGE);
        self.send(&msg);
    }

    /// Whether the page above could be asked for now: one is not on its way, and the first line held is not the oldest there is.
    fn can_ask(&self) -> bool {
        let first = self.view.as_ref().and_then(|view| view.lines.front().map(|line| line.0));
        !self.ui.history_pending && first.is_some_and(|first| first > self.ui.oldest_known)
    }

    /// Whether what is held above the screen is less than two screens of rows: the person is looking up, and the page above should be on its way before it is needed.
    fn near_top(&self) -> bool {
        let Some((shown, _, count)) = self.stops() else { return false };
        let (rows_avail, cols) = self.ui.fill;
        let floor = if rows_avail > 0 { fill_count(&shown, rows_avail, cols).min(count) } else { 0 };
        count.saturating_sub(floor) < 2 * rows_avail.max(NEAR_TOP)
    }

    /// After a frame: a screen that is not full, with more above it, asks for the page above; so does a screen that has been scrolled up to within two screens of the top of what is held
    /// (a page is 12 sayings, less than a screen of rows: it asks again when one arrives, until it is two screens ahead or nothing is above), as long as fewer than `AUTO_FILL_LINES` lines are held. At the bottom, with a full screen, nothing is asked.
    pub(crate) fn fill_older(&mut self) {
        self.chat_bar_follow();
        if self.read_on() {
            return;
        }
        let held = self.view.as_ref().map_or(0, |view| view.lines.len());
        if held < AUTO_FILL_LINES && self.can_ask() && (self.ui.unfilled || (self.looks_back() && self.near_top())) {
            if self.ui.unfilled {
                self.ui.ask_mark = None; // a screen with room is filled, however many pages show nothing (`M31-P07n`: a conversation at work was opened with no saying in it)
            }
            self.ask_older();
        }
    }

    /// After the last lines or a page of a screen that was not full: while there is room the next page is asked for at once, with no frame between. A frame after each page took a tenth of a second for
    /// each when many came (`M31-P13`).
    pub(crate) fn fill_on(&mut self) {
        let read = self.ui.unfilled || self.frame_held().is_some();
        if read && self.ui.ask_more == 0 && self.ui.fill.0 > 0 {
            self.ui.unfilled = self.has_room();
            if self.ui.unfilled {
                self.fill_older();
            }
        }
        if !self.ui.history_pending {
            self.frame_free();
        }
    }

    /// After a page the person's step asked for (M31-P07h): when it put no row on the screen (its lines are the tool lines the chat does not show, or went into a folded block) the next one is asked
    /// for, until a row is added or `AUTO_FILL_LINES` lines were read for the step; the next step reads on. It stops before the window would let its newest lines go. True when a page was asked for.
    fn read_on(&mut self) -> bool {
        if self.ui.ask_more == 0 || !self.can_ask() {
            return false;
        }
        let held = self.view.as_ref().map_or(0, |view| view.lines.len());
        let added = self.ui.ask_mark.is_some_and(|mark| self.visible_transcript_lines(held).len() > mark);
        let page = super::ui::HISTORY_PAGE as usize;
        if added || held + page > super::ui::SCROLLBACK_CAP {
            self.ui.ask_more = 0;
            return false;
        }
        (self.ui.ask_more, self.ui.ask_mark) = (self.ui.ask_more.saturating_sub(page), None);
        self.ask_older();
        true
    }

    /// For the state dump: the entries as shown that end at the bottom of the screen, the last 80 (a folded block is one).
    pub(crate) fn screen_dump(&self) -> Vec<String> {
        let Some(total) = self.view.as_ref().map(|view| view.lines.len()) else { return Vec::new() };
        let shown = self.shown_above(total - self.ui.scroll.min(total));
        shown.iter().skip(shown.len().saturating_sub(80)).map(|entry| entry.2.clone()).collect()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/scroll_rows_tests.rs"]
mod tests;

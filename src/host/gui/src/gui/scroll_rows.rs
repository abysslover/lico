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
/// The window asks by itself (a screen that is not full, a screen scrolled up near the top of what is held) only while it holds fewer lines than this: a screen of rows that are each a long folded
/// answer is filled by a few hundred lines, and no screen needs more. What the person scrolls to is read as it always was, a page at a time, with no such limit.
const AUTO_FILL_LINES: usize = 1200;

/// How many rows of the screen an entry takes: its width in columns over the width of the screen, at least one.
fn rows_of(entry: &Entry, cols: usize) -> usize {
    (super::ui::display_cols(&entry.2).max(1) + cols.max(1) - 1) / cols.max(1)
}

/// The fewest entries, counted from the first, that fill `rows_avail` rows (all of them when they do not fill it): the screen cannot end above the last of these.
fn fill_count(shown: &[Entry], rows_avail: usize, cols: usize) -> usize {
    let mut used = 0;
    for (n, entry) in shown.iter().enumerate() {
        used += rows_of(entry, cols);
        if used >= rows_avail {
            return n + 1;
        }
    }
    shown.len()
}

impl App {
    /// The entries of the transcript as shown, the number of lines of the log, and how many of the entries are at or above the bottom of the screen (a block cut through counts).
    fn stops(&self) -> Option<(Vec<Entry>, usize, usize)> {
        let total = self.view.as_ref()?.lines.len();
        let shown = self.visible_transcript_lines(total);
        let end = total - self.ui.scroll.min(total);
        let count = shown.partition_point(|entry| entry.0 < end);
        Some((shown, total, count))
    }

    /// Moves the screen up (`rows > 0`) or down by that many rows as shown. Up never goes past the point where the screen is still full, and never moves the screen down by itself.
    pub(crate) fn scroll_rows(&mut self, rows: isize) {
        if rows == 0 {
            return self.scroll_by(0); // (a small step of a touch pad: nothing moves, the top may still ask for the page above)
        }
        let Some((shown, total, count)) = self.stops() else { return };
        let (rows_avail, cols) = self.ui.fill;
        let mut want = (count as isize - rows).clamp(0, shown.len() as isize) as usize;
        let floor = if rows_avail > 0 { fill_count(&shown, rows_avail, cols).min(count) } else { 0 };
        if rows > 0 {
            want = want.max(floor);
        }
        let end = shown.get(want).map_or(total, |entry| entry.0);
        let back = (total - end) as isize - self.ui.scroll as isize;
        self.scroll_by(back);
        if rows > 0 && want.saturating_sub(floor) < 2 * rows_avail.max(NEAR_TOP) {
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
        self.scroll_rows(if up { taken } else { -taken });
    }

    /// Asks the host for the page above the first line held, unless one is on its way or the host said that nothing is above it (or nothing is held yet).
    pub(crate) fn ask_older(&mut self) {
        let Some(view) = self.view.as_ref() else { return };
        let Some(first_seq) = view.lines.front().map(|line| line.0) else { return };
        if self.ui.history_pending || first_seq <= self.ui.oldest_known {
            return;
        }
        // A page that put nothing new on the screen (its lines went into the folded block that was already the first row: one answer of thousands of lines) is not followed by another until a row is added:
        // a screen that only such an answer fills would otherwise read the whole transcript.
        let entries = self.visible_transcript_lines(view.lines.len()).len();
        if self.ui.ask_mark.is_some_and(|mark| entries <= mark) {
            return;
        }
        self.ui.ask_mark = Some(entries);
        self.ui.history_pending = true;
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
        let held = self.view.as_ref().map_or(0, |view| view.lines.len());
        if held < AUTO_FILL_LINES && self.can_ask() && (self.ui.unfilled || (self.ui.scroll > 0 && self.near_top())) {
            self.ask_older();
        }
    }

    /// For the state dump: the entries as shown that end at the bottom of the screen, the last 80 (a folded block is one).
    pub(crate) fn screen_dump(&self) -> Vec<String> {
        let Some(total) = self.view.as_ref().map(|view| view.lines.len()) else { return Vec::new() };
        let shown = self.visible_transcript_lines(total - self.ui.scroll.min(total));
        shown.iter().skip(shown.len().saturating_sub(80)).map(|entry| entry.2.clone()).collect()
    }
}

#[cfg(test)]
#[path = "scroll_rows_tests.rs"]
mod tests;

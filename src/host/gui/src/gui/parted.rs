//! A conversation stands on the screen at once when the person goes to it (`M31-P13`, the owner's film of 2026-12-26: it was built up in steps, for one to two seconds, at each visit). Two things made it
//! slow. The window forgot a conversation when it was left, and asked for all of it again; and it drew a frame after each page of the log, though most pages of a conversation at work hold only lines of
//! the tools, which the chat does not show. Now the newest lines of a conversation that was left are kept, and only what came meanwhile is added; and one that is opened for the first time is read
//! until the screen is full before it is drawn, for no longer than `HOLD`.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::App;

type Lines = VecDeque<(i64, String)>;

/// How many lines of one conversation are kept: as many as the window reads by itself to fill a screen.
const LINES: usize = 4000;
/// How many conversations, and how much text of all of them; the one left first goes first.
const SESSIONS: usize = 12;
const BYTES: usize = 8 * 1024 * 1024;
/// How long the frame of a conversation that is being read waits. A host that answers later is waited for with what is there.
const HOLD: Duration = Duration::from_millis(250);

struct Kept {
    session: String,
    lines: Lines,
    oldest: i64,
}

fn bytes(lines: &Lines) -> usize {
    lines.iter().map(|(_, text)| text.len() + 32).sum()
}

#[derive(Default)]
pub struct Parted {
    kept: VecDeque<Kept>,
    /// What was kept of the conversation in front while lines that came meanwhile are still missing between it and what the host sent.
    aside: Lines,
    /// The view holds the lines of a Call Room and not those of the session.
    room: bool,
    until: Option<Instant>,
}

impl App {
    /// The conversation in front is left: its newest lines are kept.
    pub(crate) fn part(&mut self) {
        self.ui.parted.until = None;
        if !self.ui.enabled || self.session.is_empty() || self.ui.parted.room {
            return;
        }
        self.newest_back();
        let (session, oldest, cursor) = (self.session.clone(), self.ui.oldest_known, self.cursor);
        let mut lines = self.view.as_mut().map(|v| std::mem::take(&mut v.lines)).unwrap_or_default();
        if lines.back().map_or(true, |last| last.0 != cursor) {
            return; // nothing, or not the end of it
        }
        lines.drain(..lines.len().saturating_sub(LINES));
        let kept = &mut self.ui.parted.kept;
        kept.retain(|k| k.session != session);
        kept.push_back(Kept { session, lines, oldest });
        while kept.len() > SESSIONS || (!kept.is_empty() && kept.iter().map(|k| bytes(&k.lines)).sum::<usize>() > BYTES) {
            kept.pop_front();
        }
    }

    /// The lines of a Call Room take the place of the session's in the view.
    pub(crate) fn part_for_room(&mut self) {
        self.part();
        self.ui.parted.room = true;
    }

    /// The view of `id` was made: it begins with what was kept of it, and its first frame waits until it is read.
    pub(crate) fn come_back(&mut self, id: &str, latest: bool) {
        let parted = &mut self.ui.parted;
        (parted.room, parted.until) = (false, None);
        parted.aside.clear();
        let at = parted.kept.iter().position(|k| k.session == id);
        let kept = at.and_then(|at| parted.kept.remove(at));
        if !self.ui.enabled || !latest {
            return;
        }
        parted.until = (self.ui.fill.0 > 0).then(|| Instant::now() + HOLD);
        if let (Some(kept), Some(view)) = (kept, self.view.as_mut()) {
            (view.lines, self.ui.oldest_known) = (kept.lines, kept.oldest);
        }
    }

    /// What is kept of a session that the host does not name any more is let go of.
    pub(crate) fn part_with_the_gone(&mut self) {
        let rows = &self.ui.rows;
        self.ui.parted.kept.retain(|k| rows.iter().any(|r| r.session == k.session));
    }

    /// The host sent the last lines: they are put to what is held when they join it, and take its place when they do not (what is missing between them is read as the pages above).
    pub(crate) fn take_snapshot(&mut self, reply: &str) {
        let held = if self.ui.behind || !self.ui.enabled || self.ui.parted.room { Lines::new() } else { self.view.as_mut().map(|v| std::mem::take(&mut v.lines)).unwrap_or_default() };
        let oldest = std::mem::replace(&mut self.ui.oldest_known, -1);
        self.newest_afresh();
        self.on_snapshot_lines(reply);
        self.ui.parted.aside = held;
        if self.ui.behind || self.join() {
            self.ui.oldest_known = oldest;
        }
        self.fill_on();
    }

    /// Puts what is aside above the first line of the view when no line is missing between them. True when it did.
    pub(crate) fn join(&mut self) -> bool {
        let Some(view) = self.view.as_mut() else { return false };
        let aside = &mut self.ui.parted.aside;
        let (Some(last), Some(first)) = (aside.back().map(|l| l.0), view.lines.front().map(|l| l.0)) else { return false };
        if last + 1 < first {
            return false;
        }
        let mut held = std::mem::take(aside);
        let both = held.partition_point(|l| l.0 < first);
        let same = held.iter().skip(both).zip(view.lines.iter()).all(|(a, b)| a == b); // the same lines where they lie over each other: else the record was written anew
        held.truncate(both);
        if same {
            held.append(&mut view.lines);
            view.lines = held;
        }
        same
    }

    /// Whether the lines held leave room on the screen, as a frame would find it.
    pub(crate) fn has_room(&self) -> bool {
        let (rows, cols) = self.ui.fill;
        let held = self.view.as_ref().map_or(0, |v| v.lines.len());
        let mut used = 0;
        for entry in self.visible_transcript_lines(held).iter().rev() {
            used += super::scroll_rows::rows_of(entry, cols);
            if used >= rows {
                return false;
            }
        }
        rows > 0
    }

    /// The least time between two frames of the window while many come: a page that moves (3D, a film) is a picture put in place and costs far less than a conversation that is laid out.
    pub(crate) fn frame_gap(&self) -> std::time::Duration {
        if self.browser_active() { std::time::Duration::from_millis(30) } else { super::MIN_FRAME }
    }

    /// Until when the next frame waits for the conversation that is being read.
    pub(crate) fn frame_held(&self) -> Option<Instant> {
        self.ui.parted.until.filter(|until| Instant::now() < *until)
    }

    /// The conversation is read as far as it has to be: it is drawn.
    pub(crate) fn frame_free(&mut self) {
        self.ui.parted.until = None;
    }
}

#[cfg(test)]
#[path = "parted_tests.rs"]
mod tests;

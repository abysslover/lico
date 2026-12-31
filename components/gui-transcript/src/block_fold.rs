//! A click on a block of the conversation selects all of it, and a second click folds it (`M24-P11c`, the owner's words of 2026-11-24).
//!
//! The fold of the cards of commands and tools lives in `tool_fold.rs`: a card is folded to begin with and the keys that are in the set are the ones the person opened. Here the set holds the keys
//! `(session, seq of the first line)` of the blocks the person *turned over*: a block of the person is open to begin with, and a block of a peer or of the agent is folded to begin with (`M25-P09`, the
//! owner's words of 2026-11-26: only "what I wrote" starts open) unless the setting `fold_answers` is off, when every block is open to begin with (what `M24-P11c` did); a key in the set is a block that is
//! the other way round. A folded block is one line of the visible transcript, `▸ the first words  / 12 lines`, with the raw index, the seq and the colour of the block's first line, so that its time
//! (P11b) is the first line's.

use std::collections::HashSet;

use crate::blocks::{block_span, kind_of, Kind};
use crate::tool_fold::{clip_chars, PILL_HEAD_CHARS};
use crate::transcript::{ROLE_BLOCK_FOLDED, ROLE_BOX_BOT, ROLE_BOX_TOP};

pub type Entry = (usize, i64, String, u16);

/// The most blocks kept folded: past it the set starts again (as the set of the opened cards does).
pub const MAX_FOLDED: usize = 512;

/// What the click needs to remember, and the blocks that are the other way round than they began (`start_open` defaults to `true` since M29-P10).
pub struct State {
    /// `(session, seq of the first line)` of every block the person turned over (folded one that began open, opened one that began folded).
    pub folded: HashSet<(String, i64)>,
    /// The setting `fold_answers` is off (`false`, default): every block begins open. Turned `false` only when `fold_answers` is `true`.
    pub start_open: bool,
    /// The selection as it was when the button went down (a press puts the pressed line in its place, so that a drag can start there); the first or the second click is told by it.
    pub before: Option<(usize, usize)>,
}

impl Default for State {
    fn default() -> Self {
        Self { folded: HashSet::new(), start_open: true, before: None }
    }
}

impl State {
    /// The setting as the host says it. When it changes, what the person turned over goes: a key means "the other way round than it began", and the beginning has changed. True when it changed.
    pub fn set_start_open(&mut self, open: bool) -> bool {
        if self.start_open == open {
            return false;
        }
        self.start_open = open;
        self.folded.clear();
        self.before = None;
        true
    }

    /// For the state dump: how many blocks of `session` are folded, and the selection.
    pub fn json(&self, session: &str, sel: Option<(usize, usize)>) -> serde_json::Value {
        serde_json::json!({"folded": self.folded.iter().filter(|(s, _)| s == session).count(), "start_open": self.start_open, "sel": sel})
    }
}

/// Whether the lines of one block have anything to fold: two lines or more, or one that is longer than the pill is wide; and a block that is folded already, to be opened. The line that says who
/// wrote does not count: under it one short line is nothing to fold (`M33-P14`).
pub fn foldable(block: &[Entry]) -> bool {
    let headed = |line: &Entry| [">> [", "<< ["].iter().any(|lead| line.2.starts_with(lead)) && line.2.ends_with(']');
    let block = if block.len() == 2 && headed(&block[0]) { &block[1..] } else { block };
    block.len() >= 2 || block.first().is_some_and(|line| line.3 & ROLE_BLOCK_FOLDED != 0 || line.2.trim().chars().count() > PILL_HEAD_CHARS)
}

/// The line a folded block shows: `▸ ` and the first words, then how many lines are folded.
pub fn pill(head: &str, lines: usize) -> String {
    let head = clip_chars(head.trim(), PILL_HEAD_CHARS);
    format!("\u{25b8} {head}  / {lines} line{}", if lines == 1 { "" } else { "s" })
}

/// Whether a block of this kind is folded when the person has not touched it: a block of a peer or of the agent, unless every block begins open.
pub fn begins_folded(kind: Kind, start_open: bool) -> bool {
    !start_open && matches!(kind, Kind::Peer | Kind::Sent | Kind::Response)
}

/// The visible lines with the blocks that are folded made one line each: those that begin folded and are not in `turned` (for `session`), and those that begin open and are.
pub fn apply(entries: Vec<Entry>, turned: &HashSet<(String, i64)>, session: &str, start_open: bool) -> Vec<Entry> {
    if turned.is_empty() && start_open {
        return entries;
    }
    let roles: Vec<u16> = entries.iter().map(|line| line.3).collect();
    let mut key = (session.to_string(), 0i64);
    let mut out = Vec::with_capacity(entries.len());
    let mut at = 0;
    while at < entries.len() {
        let last = block_span(&roles, at).map_or(at, |span| span.1);
        let block = &entries[at..=last];
        let kind = kind_of(block[0].3);
        key.1 = block[0].1;
        if matches!(kind, Kind::User | Kind::Voice | Kind::Peer | Kind::Sent | Kind::Response) && foldable(block) && begins_folded(kind, start_open) != turned.contains(&key) {
            let (raw, seq, ref head, role) = block[0];
            let borders = if matches!(kind, Kind::Voice | Kind::Peer | Kind::Sent) { ROLE_BOX_TOP | ROLE_BOX_BOT } else { 0 };
            out.push((raw, seq, pill(head, block.len()), role | ROLE_BLOCK_FOLDED | borders));
        } else {
            out.extend_from_slice(block);
        }
        at = last + 1;
    }
    out
}

#[cfg(test)]
#[path = "../../../tests/components/gui-transcript/unit/block_fold_tests.rs"]
mod tests;

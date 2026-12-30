//! `M27-P04c-S1`: the board that the Dashboard and the word search share, as a pure model without pixels. A screen is still a list of text lines (the text stays the model for the keys, the dump and
//! the tests, and shows alone when the window is too small); `Look` says how a line is drawn over its text: the tabs, a row of the board, a
//! round choice, a tick box, a button, a pager, the box of the note. The three functions here decide what the painter (`board_cards.rs`) draws and are tested without a window: where the columns
//! stand (never over each other, never out of the board), where the tabs stand, and how many rows a page holds.

/// The empty cells between two columns.
pub(crate) const GAP: usize = 2;

/// One column of a board in character cells: it is at least `min` wide and at most `max` wide; the one `flex` column takes what the others leave (its `max` is not looked at).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColSpec {
    pub min: usize,
    pub max: usize,
    pub flex: bool,
}

impl ColSpec {
    pub(crate) const fn fixed(min: usize, max: usize) -> ColSpec {
        ColSpec { min, max, flex: false }
    }

    pub(crate) const fn flex(min: usize) -> ColSpec {
        ColSpec { min, max: usize::MAX, flex: true }
    }
}

/// The columns of the Dashboard's board: the dot of the card's state, the title, who asked, how long ago.
pub(crate) const DASHBOARD_COLS: [ColSpec; 4] = [ColSpec::fixed(1, 1), ColSpec::flex(12), ColSpec::fixed(6, 18), ColSpec::fixed(3, 8)];

/// The `(start, end)` of each column in cells from the left edge of a board `total` cells wide, or none when the columns cannot all be held (the window is then not painted over: the text shows).
/// Fixed columns take their `max` and give cells back, the last first, down to their `min`, when the flex column would get less than its `min`; the flex column takes the rest.
pub(crate) fn columns(total: usize, specs: &[ColSpec]) -> Option<Vec<(usize, usize)>> {
    if specs.is_empty() {
        return Some(Vec::new());
    }
    let gaps = GAP * (specs.len() - 1);
    let flex = specs.iter().position(|c| c.flex);
    let mut widths: Vec<usize> = specs.iter().map(|c| if c.flex { c.min } else { c.max }).collect();
    let others: usize = widths.iter().enumerate().filter(|(i, _)| Some(*i) != flex).map(|(_, w)| *w).sum();
    if let Some(f) = flex {
        let want = specs[f].min;
        let room = total.checked_sub(gaps + others);
        match room {
            Some(r) if r >= want => widths[f] = r,
            _ => {
                let mut deficit = (gaps + others + want).saturating_sub(total);
                for i in (0..specs.len()).rev().filter(|i| Some(*i) != flex) {
                    let give = deficit.min(widths[i] - specs[i].min);
                    widths[i] -= give;
                    deficit -= give;
                }
                if deficit > 0 {
                    return None;
                }
                widths[f] = total - gaps - widths.iter().enumerate().filter(|(i, _)| *i != f).map(|(_, w)| *w).sum::<usize>();
            }
        }
    } else if gaps + others > total {
        return None;
    }
    let mut at = 0;
    let spans = widths
        .iter()
        .map(|w| {
            let span = (at, at + w);
            at += w + GAP;
            span
        })
        .collect();
    Some(spans)
}

/// How many rows of `per_row` lines a page of the board holds when `lines` lines are free and `reserved` of them are taken by the other parts of the screen (the tabs, the line of what happened, the
/// pager): at least one, at most `cap`.
pub(crate) fn page_rows(lines: usize, reserved: usize, per_row: usize, cap: usize) -> usize {
    (lines.saturating_sub(reserved) / per_row.max(1)).clamp(1, cap.max(1))
}

/// The boxes of the tabs on one line: `widths` are the widths of the labels in pixels, `pad` the space inside a box on each side, `gap` between two boxes; they start at `x0` and must end at or before
/// `x1`, else none (the text line shows). The result is `(left, right)` for each tab.
pub(crate) fn tab_boxes(x0: f32, x1: f32, widths: &[f32], pad: f32, gap: f32) -> Option<Vec<(f32, f32)>> {
    let mut at = x0;
    let mut boxes = Vec::with_capacity(widths.len());
    for w in widths {
        let right = at + w + 2.0 * pad;
        boxes.push((at, right));
        at = right + gap;
    }
    (boxes.last().map_or(true, |b| b.1 <= x1)).then_some(boxes)
}

/// The columns of the board of the word search: the program, the title, how long ago.
pub(crate) const WORDS_COLS: [ColSpec; 3] = [ColSpec::fixed(6, 8), ColSpec::flex(12), ColSpec::fixed(3, 8)];

/// The mark in front of a row of the board: what state the card is in (its colour and its word).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Open,
    Recorded,
    Decided,
    Withdrawn,
    /// A row that has no state (a hit of the word search).
    Neutral,
}

/// One tab of the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TabLook {
    /// Its place in `TABS`: a tab that holds nothing is not drawn.
    pub at: usize,
    pub name: String,
    pub count: u64,
    pub active: bool,
    /// The arrows are on the row of the tabs and this one is the next to be chosen.
    pub focused: bool,
}

/// How a line of the text is drawn over its text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Look {
    /// The line as it is, in the plain ink.
    Plain,
    /// Words that are no part of the question itself (who asked and when), drawn dim.
    Dim(String),
    /// The one line of a screen that has nothing else to say, in the middle and dim.
    Middle(String),
    /// The tabs, each a box that can be pressed, and at the right the cross that closes the screen.
    Tabs(Vec<TabLook>),
    /// Secondary sub-filter tabs inside `Decisions` (without a close cross).
    SubTabs(Vec<TabLook>),
    /// A row of the board: the mark, the words of the columns (the first is the word of the mark), what follows the title in its column, dim, and whether the arrows are on it.
    Row { mark: Mark, cells: Vec<String>, tail: String, focused: bool },
    /// A round choice with its words and the small tag after them (`recommended`, `Your answer`, `Earlier`).
    Radio { on: bool, label: String, tag: String, focused: bool },
    /// A further line of the choice above it (what speaks for it, against it): it is part of the same box (`M31-P07n`).
    More(String),
    /// A tick box.
    Check { on: bool, label: String, focused: bool },
    /// A button with its words.
    Button { label: String, focused: bool },
    /// The edge line of a page: `< Earlier` or `Later >`.
    Pager { label: String, focused: bool },
    /// A line under a row, in the title's column and dim: the folder of a hit, or what was said.
    Said(String),
    /// The box the note is written in (it shows what is typed).
    Note,
    /// The tab `Usage`: one picture over this line and the lines `Under` after it (`numbers_paint.rs`).
    Numbers(Box<super::numbers_view::View>),
    /// Decision analytics / drill-down or Search indexed conversation report (`reports_paint.rs`).
    Reports(Box<super::reports_view::ReportView>),
    Under,
}

impl Look {
    /// Marks the line the arrows are on: the box that would be pressed gets the ring (on the tabs, the one that is on).
    pub(crate) fn focus(&mut self, active: usize) {
        match self {
            Look::Tabs(tabs) | Look::SubTabs(tabs) => {
                if let Some(t) = tabs.iter_mut().find(|t| t.at == active) {
                    t.focused = true;
                }
            }
            Look::Row { focused, .. } | Look::Radio { focused, .. } | Look::Check { focused, .. } | Look::Button { focused, .. } | Look::Pager { focused, .. } => *focused = true,
            Look::Plain | Look::Dim(_) | Look::Middle(_) | Look::Said(_) | Look::More(_) | Look::Note | Look::Numbers(_) | Look::Reports(_) | Look::Under => {}
        }
    }
}

/// The part of a note its box has room for, `cols` columns of it, always with the place where the next letter goes.
#[derive(Debug, PartialEq, Clone, Default)]
pub(crate) struct NoteShown {
    pub(crate) text: String,
    /// The bytes of `text` before the caret.
    pub(crate) caret: usize,
    /// The bytes of `text` that are selected.
    pub(crate) marked: Option<(usize, usize)>,
}

/// `note` is what is typed, the caret at its byte `cursor`; `marked` is the selection. A note that is too long keeps a fifth of the box for what follows the caret, so that a change in the middle is seen on both sides.
pub(crate) fn note_shown(note: &str, cursor: usize, marked: Option<(usize, usize)>, cols: usize) -> NoteShown {
    let wide = |t: &str| t.chars().map(super::panel::files_page::cells).sum::<usize>();
    let (before, after) = note.split_at(cursor);
    let kept = wide(after).min(cols / 5);
    let (mut from, mut room) = (cursor, cols.saturating_sub(kept));
    for (at, c) in before.char_indices().rev() {
        let Some(left) = room.checked_sub(super::panel::files_page::cells(c)) else { break };
        (from, room) = (at, left);
    }
    let (mut to, mut room) = (cursor, room + kept);
    for (at, c) in after.char_indices() {
        let Some(left) = room.checked_sub(super::panel::files_page::cells(c)) else { break };
        (to, room) = (cursor + at + c.len_utf8(), left);
    }
    let marked = marked.map(|(a, b)| (a.clamp(from, to) - from, b.clamp(from, to) - from)).filter(|(a, b)| a < b);
    NoteShown { text: note[from..to].to_string(), caret: cursor - from, marked }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/board_ui_tests.rs"]
mod tests;

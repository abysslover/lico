//! A line of the conversation that takes many rows (`M31-P07q`, the owner's report of 2026-12-26: the end of a long text he wrote was nowhere to be seen). The window drew only the first 200
//! characters of each line. Now it draws all of it, and one line can be higher than the screen; the screen begins and ends between two entries, so such a line is drawn as one entry for each of
//! its rows, with the number, the time and the colours of the one line. The text that is held, copied and searched is the whole line.

use super::block_fold::Entry;
use super::controls::wrap_cols;
use super::transcript::{ROLE_BOX_BOT, ROLE_BOX_TOP};

/// A line of more rows than this is drawn as one entry for each row.
const WHOLE_ROWS: usize = 4;
/// The longest word that is not cut.
const WORD_BYTES: usize = 512;

/// `entries` with each line of many rows as pieces, on a screen of `cols` columns (0: before the first frame, nothing is split).
pub(crate) fn split(entries: Vec<Entry>, cols: usize) -> Vec<Entry> {
    let long = |entry: &Entry| cols > 0 && entry.2.len() > WHOLE_ROWS * cols && super::ui::display_cols(&entry.2) > WHOLE_ROWS * cols;
    if !entries.iter().any(long) {
        return entries;
    }
    let mut out = Vec::with_capacity(entries.len() + 16);
    for entry in entries {
        if !long(&entry) {
            out.push(entry);
            continue;
        }
        let (raw, seq, text, role) = entry;
        let pieces = pieces(&text, cols);
        let last = pieces.len() - 1;
        for (n, piece) in pieces.into_iter().enumerate() {
            let inner = if n > 0 { ROLE_BOX_TOP } else { 0 } | if n < last { ROLE_BOX_BOT } else { 0 }; // the edges of a box are at the first and the last piece
            out.push((raw, seq, piece, role & !inner));
        }
    }
    out
}

/// The text row by row; nothing of it but a space at the end of a row is left out.
fn pieces(text: &str, cols: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut at = wrap_cols(first_cols(rest, 2 * cols), cols).first().map_or(rest.len(), String::len);
        if at < rest.len() && !rest[at..].starts_with(' ') {
            // inside a word: a name of a file (at most 255 bytes) or an address stays in one piece, so that a click finds the whole of it
            let start = rest[..at].rfind(' ').map_or(0, |space| space + 1);
            let end = rest[at..].find(' ').map_or(rest.len(), |space| at + space);
            if end - start <= WORD_BYTES {
                at = end;
            }
        }
        out.push(rest[..at].to_string());
        rest = rest[at..].strip_prefix(' ').unwrap_or(&rest[at..]);
    }
    out
}

/// The start of `text` that takes at most `cols` columns.
fn first_cols(text: &str, cols: usize) -> &str {
    let mut used = 0;
    for (at, c) in text.char_indices() {
        used += super::ui::display_cols(c.encode_utf8(&mut [0; 4]));
        if used > cols {
            return &text[..at];
        }
    }
    text
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/long_line_tests.rs"]
mod tests;

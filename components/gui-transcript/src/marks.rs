//! What stands in front of a line of the person, of another session, or of what was sent to one (M33-P14, the owner's words of 2026-12-27: "tell apart what I can press and what I cannot"):
//! `>>` (`<<`) in the first line of a block that a click opens or folds, `|` in front of every other line. Only what is drawn is changed: what is held, copied and searched is the line as it was
//! written. The mark takes the same two bytes, so that a place in the drawn line is the same place in the written one.

use std::borrow::Cow;

use crate::block_fold::{foldable, Entry};
use crate::blocks::{block_span, kind_of, Kind};
use crate::transcript::ROLE_BLOCK_FOLDED;

/// Stands in place of `>>` and `<<`.
const REST: &str = "| ";

fn lead(role: u16) -> Option<&'static str> {
    match kind_of(role) {
        _ if role & ROLE_BLOCK_FOLDED != 0 => None, // (its own mark says that there is more)
        Kind::User | Kind::Voice | Kind::Peer => Some(">>"),
        Kind::Sent => Some("<<"),
        _ => None,
    }
}

/// The rest of `text` behind its lead, when the lead stands alone or before a space.
fn behind<'a>(text: &'a str, lead: &str) -> Option<&'a str> {
    text.strip_prefix(lead).filter(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// The lines as they are drawn; `opens` says of the first line of a block that a click on it leads to more somewhere else.
pub fn mark(mut entries: Vec<Entry>, opens: impl Fn(&str) -> bool) -> Vec<Entry> {
    let roles: Vec<u16> = entries.iter().map(|entry| entry.3).collect();
    let mut at = 0;
    while at < entries.len() {
        let last = block_span(&roles, at).map_or(at, |span| span.1);
        if let Some(lead) = lead(roles[at]) {
            let first = at + usize::from(foldable(&entries[at..=last]) || opens(&entries[at].2));
            for entry in &mut entries[first..=last] {
                if let Some(rest) = behind(&entry.2, lead) {
                    entry.2 = format!("{REST}{rest}");
                }
            }
        }
        at = last + 1;
    }
    entries
}

/// The line as it was written, from the one that is drawn with `role`: its colours are those of the written one.
pub fn written(drawn: &str, role: u16) -> Cow<'_, str> {
    match lead(role).zip(behind(drawn, REST)) {
        Some((lead, rest)) => Cow::Owned(format!("{lead}{rest}")),
        None => Cow::Borrowed(drawn),
    }
}

#[cfg(test)]
#[path = "../../../tests/components/gui-transcript/unit/marks_tests.rs"]
mod tests;

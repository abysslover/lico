//! The rules of the telling (M27-P02): when the host tells the asker's session that the person answered its card, and in which words. Pure: the state of the delivery and what the host sees of the
//! session go in, one step comes out; nothing here sends, waits or reads a clock. A leaf (it names only the board), so the glue in `ipc/decisions.rs` is the only part that touches sessions.
//!
//! The rules are the owner's (2026-12-08): the asker's session is told in the way that costs least. **A session that is at work** is told at once: the text is folded into the turn that runs and
//! starts no turn of its own. **An idle session** is a finished task, so it may be compacted first and then told (the glue decides whether it can be: the setting, the size of its context, the program).
//! **A session over the person's limit is never woken and never compacted**: the card waits. A re-telling only ever goes into a turn that runs, never wakes a session. At most three tellings a minute
//! apart; ten minutes after the first telling without an acknowledgement the delivery is `stalled`, never silently.

use crate::board::answer::{Answer, Delivery};
use crate::board::cards::OTHER;
use crate::board::store::Card;

pub const MAX_TELLINGS: i64 = 3;
/// The least time between two tellings of one answer.
pub const GAP_MS: i64 = 60_000;
/// How long after the first telling an answer that was not acknowledged is called `stalled`.
pub const STALL_MS: i64 = 600_000;
/// The longest note of the person that is put into a telling whole; a longer one is cut and the agent is told where to read the rest.
pub const NOTE_CUT: usize = 3_000;

/// What the host sees of the session that should be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    /// No session of the lineage is live: it ended, the person closed it, or no successor exists yet.
    Gone,
    /// The session waits for the person's answer to a request of the program (a permission), or is being brought back: told at its next boundary, never typed into a prompt.
    Blocked,
    /// A turn is running.
    Busy,
    /// Idle and running. `over_limit`: past the person's limit (red). `can_compact`: the host may compact it before telling (the setting is on, its context is large enough to be worth it, it is not a Bot,
    /// it was not compacted lately, and the program takes the command); never true together with `over_limit`.
    Idle { over_limit: bool, can_compact: bool },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing to do now.
    Nothing,
    /// No session can be told: the delivery waits (it is marked, and told when a session comes).
    Wait,
    /// Tell now. The text goes into the running turn (`Busy`) or starts one (`Idle`).
    Tell,
    /// Send `/compact` first, and tell when the session is idle again.
    Compact,
    /// Told and not acknowledged for ten minutes.
    Stall,
}

/// What to do about one delivery that is not acknowledged, at `now` (milliseconds).
pub fn plan(now: i64, d: &Delivery, stand: Stand) -> Step {
    if !matches!(d.state.as_str(), "pending" | "told" | "waiting") {
        return Step::Nothing;
    }
    if d.state == "told" && d.first_told_at > 0 && now - d.first_told_at >= STALL_MS {
        return Step::Stall;
    }
    let first = d.told == 0;
    let may_retell = d.told < MAX_TELLINGS && now - d.last_told_at >= GAP_MS;
    match stand {
        Stand::Gone => {
            if d.state == "waiting" {
                Step::Nothing
            } else {
                Step::Wait
            }
        }
        Stand::Blocked => Step::Nothing,
        Stand::Busy => {
            if first || may_retell {
                Step::Tell
            } else {
                Step::Nothing
            }
        }
        Stand::Idle { over_limit: true, .. } => {
            if d.state == "pending" {
                Step::Wait
            } else {
                Step::Nothing
            }
        }
        Stand::Idle { can_compact, .. } => {
            if !first {
                Step::Nothing // a re-telling never wakes a session
            } else if can_compact {
                Step::Compact
            } else {
                Step::Tell
            }
        }
    }
}

/// The words of the option the person chose: its text from the card, or the id when the card has no such option.
fn option_words(card: &Card, id: &str) -> String {
    let options: serde_json::Value = serde_json::from_str(&card.options).unwrap_or_default();
    options
        .as_array()
        .and_then(|all| all.iter().find(|o| o.get("id").and_then(|v| v.as_str()) == Some(id)))
        .and_then(|o| o.get("text").and_then(|v| v.as_str()))
        .map(|text| format!("{id} ({text})"))
        .unwrap_or_else(|| id.to_string())
}

/// The text of a telling, as the agent reads it: written to be understood after a compaction (the card is named in a line), never a command beyond the card. `again` is `(n, of)` for a re-telling.
/// `hhmm` is the time the host writes in its notices.
pub fn told_text(hhmm: &str, card: &Card, answer: &Answer, again: Option<(i64, i64)>) -> String {
    let chose = if answer.option == OTHER { "chose their own words".to_string() } else { format!("chose {}", option_words(card, &answer.option)) };
    let note = if answer.note.trim().is_empty() {
        String::new()
    } else if answer.note.len() > NOTE_CUT {
        let mut end = NOTE_CUT;
        while !answer.note.is_char_boundary(end) {
            end -= 1;
        }
        format!(" Their note: \"{}\" (cut here; the tool decision, action get, card {}, has all of it).", &answer.note[..end], card.id)
    } else {
        format!(" Their note: \"{}\".", answer.note.trim())
    };
    let again = again.map(|(n, of)| format!("Again ({n} of {of}): ")).unwrap_or_default();
    let mut text = format!("[from lico | {hhmm} | decision {id}]\n{again}Your card {id}, \"{title}\": the person {chose}.{note}\n", id = card.id, title = card.title);
    if !card.not_approved.trim().is_empty() {
        text.push_str(&format!("Not approved: {}\n", card.not_approved.trim()));
    }
    text.push_str(&format!("Act on it, then reply with the tool decision (action ack, card {}, seen).", card.id));
    text
}

/// The words put before the first input of a new session when answers of an earlier session of the project wait (one line for each card, at most `MAX_WAITING` of them): the card, the choice, and where to
/// read the rest. It is no turn of its own and carries no order beyond reading.
pub const MAX_WAITING: i64 = 10;

pub fn waiting_text(hhmm: &str, waiting: &[(Card, Answer)]) -> String {
    let mut text = format!("[from lico | {hhmm} | decisions]\nThe person answered cards of an earlier session of this project, and nobody has been told:\n");
    for (card, answer) in waiting {
        let chose = if answer.option == OTHER { "their own words".to_string() } else { option_words(card, &answer.option) };
        text.push_str(&format!("- card {}, \"{}\": {chose}. Read it with the tool decision (action get, card {}).\n", card.id, card.title, card.id));
    }
    text
}

/// How long the host waits for a compaction it asked for before it tells anyway.
pub const COMPACT_PATIENCE_MS: i64 = 300_000;
/// How soon after `/compact` was sent a session that still looks idle is taken as done: the program may need a moment to start the compaction.
pub const COMPACT_START_MS: i64 = 15_000;

/// Where a compaction the host asked for stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compaction {
    /// The session is compacting (or has not started yet): wait.
    Running,
    /// The compaction is over: tell now, and say it was compacted.
    Over,
    /// It did not finish within the patience: tell now, and do not say it was compacted.
    GaveUp,
}

/// `since` is when `/compact` was sent, `seen_busy` whether the session has been seen at work since, `busy` whether it is at work now.
pub fn compaction(now: i64, since: i64, seen_busy: bool, busy: bool) -> Compaction {
    if now - since >= COMPACT_PATIENCE_MS {
        Compaction::GaveUp
    } else if busy || (!seen_busy && now - since < COMPACT_START_MS) {
        Compaction::Running
    } else {
        Compaction::Over
    }
}

#[cfg(test)]
mod tests;

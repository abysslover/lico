//! The rules of the telling (M27-P02): when the host tells the asker's session that the person answered its card, and in which words. Pure: the state of the delivery and what the host sees of the
//! session go in, one step comes out; nothing here sends, waits or reads a clock. A leaf (it names only the board), so the glue in `ipc/decisions.rs` is the only part that touches sessions.
//!
//! The rules are the owner's (2026-12-08): the asker's session is told in the way that costs least. **A session that is at work** is told at once: the text is folded into the turn that runs and
//! starts no turn of its own. **An idle session** is a finished task, so it may be compacted first and then told (the glue decides whether it can be: the setting, the size of its context, the program).
//! **A session over the person's limit is never woken and never compacted**: the card waits.
//!
//! **M27-P04 (D12, D13): a delivery counts as read.** An answer is told **once**: there is no second telling, no gap between tellings and no stall. What can be told afterwards is a *change* of the
//! answer, as one short line (`change_text`), never the card again; it goes only into a turn that runs, never wakes an idle session (a correction of an automatic decision does, `auto.rs`) and never reaches a session that is over the limit, blocked or gone.

use crate::answer::{Answer, Delivery};
use crate::auto::AUTO;
use crate::cards::OTHER;
use crate::store::Card;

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
    /// Tell the answer now, the one telling it will ever have. The text goes into the running turn (`Busy`) or starts one (`Idle`).
    Tell,
    /// Tell the change of the answer now, as one line, into the turn that runs.
    Change,
    /// Send `/compact` first, and tell when the session is idle again.
    Compact,
}

/// What to do about one delivery, given what the host sees of the session. `corrects`: a change that is due corrects an automatic decision (`auto.rs`), which the session worked on in good faith while the
/// person was away. It cannot wait for a turn that may never come: it wakes a session that rests.
pub fn plan(d: &Delivery, stand: Stand, corrects: bool) -> Step {
    if d.told > 0 {
        // delivered: counts as read. Only a change that is due is told, and only into a turn that runs
        let hears = stand == Stand::Busy || (corrects && matches!(stand, Stand::Idle { over_limit: false, .. }));
        return if d.change_due && d.state != "done" && hears { Step::Change } else { Step::Nothing };
    }
    if !matches!(d.state.as_str(), "pending" | "waiting") {
        return Step::Nothing;
    }
    match stand {
        Stand::Gone => {
            if d.state == "waiting" {
                Step::Nothing
            } else {
                Step::Wait
            }
        }
        Stand::Blocked => Step::Nothing,
        Stand::Busy => Step::Tell,
        Stand::Idle { over_limit: true, .. } => {
            if d.state == "pending" {
                Step::Wait
            } else {
                Step::Nothing
            }
        }
        Stand::Idle { can_compact, .. } => {
            if can_compact {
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

/// What goes with an automatic decision, so that the board stays what it is while the person sits there: every choice that is theirs is asked, and they find it again.
const AUTOMATIC: &str = "It counts as their answer. They look at every one of these cards later and may change it; you are told then. Keep asking a card for each choice that is theirs, as often as when they sit here: a choice made without a card is one they cannot find again.\n";

/// The text of a telling, as the agent reads it: written to be understood after a compaction (the card is named in a line), never a command beyond the card. `hhmm` is the time the host writes in its notices.
pub fn told_text(hhmm: &str, card: &Card, answer: &Answer) -> String {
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
    let automatic = answer.by == AUTO;
    let outcome = if automatic { format!("decided automatically while the person is away: {}, the option you recommended.", option_words(card, &answer.option)) } else { format!("the person {chose}.{note}") };
    let mut text = format!("[from lico | {hhmm} | decision {id}]\nYour card {id}, \"{title}\": {outcome}\n", id = card.id, title = card.title);
    if !card.not_approved.trim().is_empty() {
        text.push_str(&format!("Not approved: {}\n", card.not_approved.trim()));
    }
    if automatic {
        text.push_str(AUTOMATIC);
    }
    text.push_str(&format!("Act on it, then reply with the tool decision (action ack, card {}, seen).", card.id));
    text
}

/// The longest note of a change that is put into its line whole.
pub const CHANGE_NOTE_CUT: usize = 500;

/// The line that tells a change of an answer (M27-P04, D13): the option the session was last told, the option that stands now, and the person's note when there is one. Never the card again. The session may
/// read the card with the tool decision if it needs the options. The same option again is `confirmed`. One that corrects an automatic decision (`corrects`) asks for what was built on it.
pub fn change_text(hhmm: &str, card: i64, was: &str, now: &Answer, corrects: bool) -> String {
    let outcome = if was == now.option { "confirmed".to_string() } else { format!("now {}", now.option) };
    let note: String = now.note.split_whitespace().collect::<Vec<_>>().join(" ");
    let note = if note.is_empty() {
        String::new()
    } else if note.len() > CHANGE_NOTE_CUT {
        let mut end = CHANGE_NOTE_CUT;
        while !note.is_char_boundary(end) {
            end -= 1;
        }
        format!(" Note: {} (cut here; the tool decision, action get, card {card}, has all of it).", &note[..end])
    } else {
        format!(" Note: {note}.")
    };
    if now.by == AUTO {
        return format!("[from lico | {hhmm} | decision {card}]\nDecision {card} decided automatically again: was {was}, {outcome}.");
    }
    let corrected = if corrects && was != now.option { " It was decided automatically while they were away, and is not what they want: put right what you built on it, and tell them what cannot be undone." } else { "" };
    format!("[from lico | {hhmm} | decision {card}]\nDecision {card} changed by the owner: was {was}, {outcome}.{note}{corrected}")
}

/// The words put before the first input of a new session when answers of an earlier session of the project wait (one line for each card, at most `MAX_WAITING` of them): the card, the choice, and where to
/// read the rest. It is no turn of its own and carries no order beyond reading.
pub const MAX_WAITING: i64 = 10;

pub fn waiting_text(hhmm: &str, waiting: &[(Card, Answer)]) -> String {
    let mut text = format!("[from lico | {hhmm} | decisions]\nThe person answered cards of an earlier session of this project, and nobody has been told:\n");
    for (card, answer) in waiting {
        let mut chose = if answer.option == OTHER { "their own words".to_string() } else { option_words(card, &answer.option) };
        if answer.by == AUTO {
            chose.push_str(" (decided automatically while they are away)");
        }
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
#[path = "../../../../tests/components/board/unit/decision_tell/tests.rs"]
mod tests;

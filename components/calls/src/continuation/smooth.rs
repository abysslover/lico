//! When a conversation goes on by itself in an empty context instead of being compacted (M33-P17, the owner's card 7): near the limit, at the end of an answer, and only while nothing is under way that the
//! change of the program would end or lose. Pure: what is known of the session comes in, a yes or no goes out.

use lico_core::session::{Session, State};

/// How far under the point at which a program compacts by itself the conversation goes on: an answer may add that much before it ends.
const MARGIN: u64 = 30_000;

/// From how many tokens on it goes on: a good way under the point the program itself named, or four fifths of the window of its model (Codex 0.180.0 compacts at 245k of 258k: the median of nine of
/// 2026-12-23 to 27), and never over what the person lets a conversation hold.
pub fn begins_at(compacts_at: Option<u64>, window: Option<u64>, limit: u64) -> u64 {
    let own = match (compacts_at, window) {
        (Some(at), _) => at - MARGIN.min(at / 5),
        (None, Some(size)) => size / 5 * 4,
        (None, None) => limit,
    };
    own.min(limit)
}

/// Whether the session rests, so that another program can take its place unnoticed: no turn, no question, nothing that waits for the program and no session that waits for an answer. A goal
/// of Codex is of its conversation and would be lost with it. What a program runs in the background is no hindrance: the conversation is emptied, or made short, without an end of the program (M33-P24, M36-P08),
/// for agy also in a turn that only waits for that work.
pub fn rests(s: &Session) -> bool {
    (!s.busy || s.resting && s.provider == "agy") && s.peer_turn.owes_nothing() && undisturbed(s)
}

/// Whether the turn that runs can be ended between two of its steps and its work go on in an empty context (M33-P41). Only Claude Code asks between its steps. An answer that is owed to another
/// session stays owed.
pub fn may_be_cut(s: &Session) -> bool {
    s.provider == "claude" && !s.stopping && s.peer_turn.only_this_turn() && undisturbed(s)
}

/// Under this many tokens a turn is not cut: the new conversation begins with a good part of it already, and would soon be cut again.
pub const LEAST: u64 = 100_000;

fn undisturbed(s: &Session) -> bool {
    let quiet = s.state == State::Running && !s.purged && !s.going_on && !s.renewing && s.emptying.is_none() && s.approvals.is_empty();
    let nothing_waits = s.waiting.is_empty() && !s.compacting && s.choice.is_empty() && !s.choosing;
    let no_goal = !s.offered.said.goal.as_ref().is_some_and(|goal| goal.active());
    matches!(s.provider, "claude" | "codex" | "agy") && s.codex_thread.is_some() && quiet && nothing_waits && no_goal
}

#[cfg(test)]
#[path = "../../../../tests/components/calls/unit/continuation/smooth__tests.rs"]
mod tests;

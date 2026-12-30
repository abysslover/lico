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
mod tests {
    use super::*;

    #[test]
    fn it_goes_on_before_the_program_would_compact_and_never_over_the_limit_of_the_person() {
        assert_eq!(begins_at(Some(267_000), Some(1_000_000), 300_000), 237_000, "Claude names its point");
        assert_eq!(begins_at(None, Some(258_400), 300_000), 206_720, "Codex compacts at 245k");
        assert_eq!(begins_at(None, Some(1_048_576), 300_000), 300_000, "agy: the limit of the person");
        assert_eq!(begins_at(None, None, 300_000), 300_000);
        assert_eq!(begins_at(Some(400_000), None, 300_000), 300_000);
        assert_eq!(begins_at(Some(50_000), None, 300_000), 40_000, "a small point is not taken for nothing");
    }

    #[test]
    fn only_a_session_that_rests_goes_on() {
        let made = || {
            let mut s = Session::new("s8a8a8a8a".into(), false, &std::env::temp_dir(), 500, 20);
            (s.provider, s.state, s.codex_thread) = ("claude", State::Running, Some("c".into()));
            s
        };
        assert!(rests(&made()));
        let stands_in_the_way: [(&str, fn(&mut Session)); 12] = [
            ("a turn", |s| s.busy = true),
            ("a question", |s| s.approvals.push((1, "x".into()))),
            ("an input that waits", |s| s.waiting.push(("r".into(), "x".into()))),
            ("a compaction", |s| s.compacting = true),
            ("a change that runs", |s| s.going_on = true),
            ("a change that was asked for", |s| s.renewing = true),
            ("a conversation that is being emptied", |s| s.emptying = Some(1)),
            ("a model that is being chosen", |s| s.choosing = true),
            ("a program that is gone", |s| s.state = State::Disconnected),
            ("a session that waits for the answer", |s| s.peer_turn.queue.push_back(("s1".into(), None, 1))),
            ("no conversation", |s| s.codex_thread = None),
            ("a local model", |s| s.provider = "local"),
        ];
        for (what, put) in &stands_in_the_way {
            let mut s = made();
            put(&mut s);
            assert!(!rests(&s), "{what}");
        }
        let mut s = made();
        s.busy = true;
        assert!(may_be_cut(&s), "a turn is what is cut");
        s.stopping = true;
        assert!(!may_be_cut(&s), "and not one that the person stops: its work would go on");
        for (what, put) in stands_in_the_way.iter().filter(|(what, _)| *what != "a turn") {
            let mut s = made();
            put(&mut s);
            assert!(!may_be_cut(&s), "{what}");
        }
        for provider in ["claude", "codex", "agy"] {
            let mut s = made();
            (s.provider, s.background) = (provider, 1);
            assert!(rests(&s), "background work of {provider} goes on");
            (s.busy, s.resting) = (true, true);
            assert_eq!(rests(&s), provider == "agy", "a turn of {provider} that only waits for it");
        }
    }
}

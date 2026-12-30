//! What a session holds while its program is changed for one with an empty context, and when that change did not come to its end (M36-P01): inputs that wait, answers it owes, replies of other
//! sessions that were held back. The program is gone for a moment, the session is not: nobody is told that it is closed, and nothing it holds is let go.

use super::{compacts, now_secs, Session, State};
use crate::peer_turn::PeerTurn;
use crate::pending_state::Pending;

/// The line of an input that waited and has no use any more.
const NOT_SENT: &str = "[not sent] /compact: the conversation goes on in an empty context, which needs no shortening";

/// What a session holds for the one that goes on with its work.
pub struct Holds {
    waiting: Vec<(String, String)>,
    owed: PeerTurn,
    /// What its agent asked for and what the person allowed it, with the cards of the requests.
    asks: Pending,
    cards: Vec<(i64, String)>,
}

impl Session {
    /// The state as others may count on it: a session whose program is being changed takes inputs, which wait for the new one.
    pub fn stands(&self) -> State {
        if self.going_on && !self.purged && !self.closes { State::Running } else { self.state }
    }

    /// A change of its program did not come to its end: the session is in the conversation it was in. A new one that was not told its words is left for the one before it, if that is one of the same account. (A local model names no conversation.)
    pub fn leads_back(&mut self) {
        let before = self.earlier.last().filter(|e| e.provider == self.provider && e.account == self.account && !lico_driver::local_kind(self.provider)).map(|e| e.conversation.clone());
        let held = self.codex_thread.take();
        self.codex_thread = if self.told.is_some() { before.or(held) } else { held.or(before) };
        self.went_on(None); // (what it holds is none it went on from)
    }

    /// The conversation as the registry keeps it. None while the words for a new one were not given: a host that ends just then leads the session back (`leads_back`).
    pub fn kept_conversation(&self) -> Option<&str> {
        self.codex_thread.as_deref().filter(|_| self.told.is_none() || lico_driver::local_kind(self.provider))
    }

    /// The last input that was accepted here, by its key: another one tells that something was said since.
    pub fn last_input(&self) -> Option<u64> { self.input_order.back().copied() }

    /// An empty context has nothing to make shorter: a `/compact` that waits is not sent to it, and the record says so.
    pub fn needs_no_compact(&mut self) {
        while let Some(at) = self.waiting.iter().position(|(_, text)| compacts(text)) {
            self.waiting.remove(at);
            self.peer_turn.not_sent(self.waiting.len() - at);
            self.append(NOT_SENT.as_bytes().to_vec());
            crate::flags::mark_dirty();
        }
    }

    /// All of it, for the one that goes on with the work: the inputs that wait, the replies that were held back after them, what is owed, and the requests that wait for the person.
    pub fn gives_all(&mut self) -> Holds {
        self.keep_deferred(now_secs());
        crate::flags::mark_dirty();
        let (asks, cards) = (std::mem::take(&mut self.pending), std::mem::take(&mut self.approvals));
        Holds { waiting: std::mem::take(&mut self.waiting), owed: std::mem::take(&mut self.peer_turn), asks, cards }
    }

    /// Takes that over. What was said to this session already stands behind it, and a request gets a number after the ones of this session.
    pub fn takes_all(&mut self, holds: Holds) {
        let Holds { waiting, mut owed, mut asks, cards } = holds;
        let own = std::mem::replace(&mut self.waiting, waiting);
        self.peer_turn.goes_over(own.len() + 1);
        owed.turns.extend(self.peer_turn.turns.drain(..).skip(1));
        owed.queue.append(&mut self.peer_turn.queue);
        owed.person_since_hang_up |= self.peer_turn.person_since_hang_up;
        self.peer_turn = owed;
        for (id, _) in &self.waiting.clone() { self.track_input(id); }
        self.waiting.extend(own);
        let after = self.approval_counter;
        for record in &mut asks.records { record.id += after; }
        self.approvals.extend(cards.into_iter().map(|(id, prompt)| (id + after, prompt)).filter(|(id, _)| asks.has(*id)));
        self.approval_counter = asks.records.iter().map(|record| record.id).fold(after, i64::max);
        self.pending.records.append(&mut asks.records);
        self.pending.keeps.append(&mut asks.keeps);
        self.pending.grants.list.append(&mut asks.grants.list);
        crate::flags::mark_dirty();
    }

    /// The replies that were held back wait like the other inputs from now on, and so are in the registry with them.
    pub fn keeps_replies(&mut self) { self.keep_deferred(now_secs()); }

    /// The person closed the session while its program was changed: it is closed as any other, with the exchange let go and no word that waits for its next start.
    pub fn ends_closed(&mut self) {
        self.keep_deferred(now_secs());
        self.peer_turn.reset_process();
        self.keeps_waiting = false;
        crate::flags::mark_dirty();
    }

    /// No program runs after a change: all of it stays for the next start, whoever asks for that.
    pub fn keep_all(&mut self) {
        self.keep_deferred(now_secs());
        self.peer_turn.goes_over(self.waiting.len());
        (self.keeps_waiting, self.gone_over) = (!self.waiting.is_empty(), false);
        crate::flags::mark_dirty();
    }

    /// The words of the host that begin a conversation, in the record. Their turn is the one that ran, or a new first one (`PeerTurn::goes_over`).
    pub fn record_opening(&mut self, request_id: &str, text: &str) {
        self.append(b"[host notice]".to_vec());
        for record in crate::echo::records_from(text, true) { self.append(record.into_bytes()); }
        self.track_input(request_id);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Origin;
    use super::*;

    struct Scratch(std::path::PathBuf);

    impl std::ops::Deref for Scratch {
        type Target = std::path::Path;
        fn deref(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl AsRef<std::path::Path> for Scratch {
        fn as_ref(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&self.0));
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn session() -> (Session, Scratch) {
        let dir = std::env::temp_dir().join(format!("lico_changing_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        (Session::new("s0000000000000052".to_string(), false, &dir, 100, 100), Scratch(dir))
    }

    fn said(s: &mut Session, id: &str, text: &str, origin: Origin) {
        s.record_input(id, text, origin, 5);
        s.wait(id, text.to_string());
    }

    #[test]
    fn a_session_whose_program_is_changed_stands_and_keeps_what_it_holds_until_there_is_a_program() {
        let (mut s, dir) = session();
        s.set_busy(true);
        s.peer_turn.begin_call("asks", Some("c1".into()), 1);
        s.record_input("r1", "a question", Origin::Session(1), 5);
        said(&mut s, "r2", "/compact", Origin::Person);
        said(&mut s, "r3", "and this", Origin::Person);
        s.peer_turn.deferred_replies.push_back(crate::peer_turn::DeferredReply { request_id: "p1".into(), send_text: "held".into(), shown_text: "held".into(), reply_slot: Some(("helps".into(), "c2".into(), 1)) });
        (s.going_on, s.keeps_waiting) = (true, false);
        s.set_state(State::Disconnected);
        assert!(s.state == State::Disconnected && s.stands() == State::Running && s.peer_turn.is_answering("asks") && s.peer_turn.deferred_replies.len() == 1);
        s.set_state(State::Exited);
        assert!(s.state == State::Disconnected, "a new program that does not start ends no session");
        s.needs_no_compact();
        assert_eq!((s.waiting.len(), s.peer_turn.turns.len()), (1, 2), "the shortening is gone, with its turn");
        assert!(s.window_after(-1).iter().any(|(_, line)| line.starts_with(b"[not sent] /compact")));
        // no program came: the reply that was held back waits like the others, and keeps its call
        s.waiting.insert(0, ("g".into(), "go on".into()));
        s.keep_all();
        s.going_on = false;
        assert!(s.stands() == State::Disconnected && s.keeps_waiting && s.peer_turn.is_answering("asks"));
        assert_eq!(s.waiting.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["g", "r3", "p1"]);
        assert_eq!(s.peer_turn.turns.iter().map(|turn| turn.carried.is_some()).collect::<Vec<_>>(), [false, false, true]);
        // the end of a program in any other case lets go of the exchange, and one that is deleted is gone
        s.set_state(State::Running);
        s.set_state(State::Disconnected);
        assert!(!s.peer_turn.is_answering("asks"));
        s.drop_waiting();
        assert!(s.waiting.is_empty() && !s.keeps_waiting);
        (s.going_on, s.purged) = (true, true);
        s.set_state(State::Exited);
        assert!(s.stands() == State::Exited);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_session_takes_over_what_waits_and_what_is_owed_before_what_was_said_to_it_already() {
        let ((mut old, dir), (mut new, other)) = (session(), session());
        old.set_busy(true);
        old.peer_turn.begin_call("asks", Some("c1".into()), 1);
        old.record_input("r1", "a question", Origin::Session(1), 5);
        said(&mut old, "r2", "that waits", Origin::Person);
        old.peer_turn.deferred_replies.push_back(crate::peer_turn::DeferredReply { request_id: "p1".into(), send_text: "held".into(), shown_text: "held".into(), reply_slot: None });
        new.going_on = true;
        new.peer_turn.begin_call("asks", Some("c2".into()), 1);
        said(&mut new, "n1", "asked of the new one", Origin::Session(1));
        // each of them asked the person for something, under the same number
        let request = |who: &str| { let total = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)); crate::pending_state::Record { id: 1, tool: "send", target: "s2".into(), who: who.into(), text: String::new(), expires: 9, _held: crate::pending_state::Held { total, bytes: 0 } } };
        for (s, who) in [(&mut old, "of the old"), (&mut new, "of the new")] {
            s.pending.records.push(request(who));
            s.approvals.push((1, who.into()));
            s.approval_counter = 1;
        }
        old.approvals.push((7, "run: ls".into())); // (of the program, which is gone)
        old.pending.keeps.push(("history", "s3".into()));
        let holds = old.gives_all();
        assert!(old.waiting.is_empty() && old.peer_turn.owes_nothing() && old.pending.records.is_empty() && old.approvals.is_empty());
        new.takes_all(holds);
        assert_eq!(new.approvals, [(1, "of the new".to_string()), (2, "of the old".to_string())], "two cards, and neither is answered for the other");
        assert_eq!(new.pending.records.iter().map(|asked| (asked.id, asked.who.as_str())).collect::<Vec<_>>(), [(1, "of the new"), (2, "of the old")]);
        assert_eq!((new.approval_counter, new.pending.keeps.clone()), (2, vec![("history", "s3".to_string())]), "and what the person allowed stays allowed");
        new.waiting.insert(0, ("c".into(), "the hand-over".into()));
        new.peer_turn.goes_over(new.waiting.len());
        assert_eq!(new.waiting.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["c", "r2", "p1", "n1"]);
        assert_eq!(new.peer_turn.active.as_ref().and_then(|asked| asked.1.as_deref()), Some("c1"), "the first turn answers what the old session was asked");
        assert_eq!(new.peer_turn.turns.iter().map(|turn| turn.ask.as_ref().and_then(|ask| ask.1.clone())).collect::<Vec<_>>(), [None, None, None, Some("c2".to_string())]);
        assert!(new.input_state("r2").is_some(), "the same request is not taken twice");
        let _ = (std::fs::remove_dir_all(&dir), std::fs::remove_dir_all(&other));
    }

    #[test]
    fn a_session_that_the_person_closes_while_its_program_is_changed_is_closed() {
        let (mut s, dir) = session();
        s.peer_turn.begin_call("asks", Some("c1".into()), 1);
        said(&mut s, "r1", "that waits", Origin::Person);
        (s.going_on, s.opened, s.keeps_waiting) = (true, true, true);
        assert!(s.stands() == State::Running && s.opened);
        s.set_state(State::Disconnected);
        assert_eq!(crate::core::state_name(&s), "running", "nobody is to open it again meanwhile");
        s.closes = true;
        assert_eq!(crate::core::state_name(&s), "disconnected");
        assert!(s.stands() == State::Disconnected && !s.opened, "nothing is taken for it any more, and the next program has to say itself that it is there");
        s.ends_closed();
        assert!(!s.keeps_waiting && !s.peer_turn.is_answering("asks"), "as every session that is closed: its next start begins with nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_can_not_be_kept_is_said() {
        let (mut s, dir) = session();
        assert!(s.wait("r1", "x".into()) && !s.wait("r2", "x".repeat(super::super::MAX_WAITING_BYTES)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

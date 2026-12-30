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
#[path = "../../../../tests/components/core/unit/session/changing__tests.rs"]
mod tests;

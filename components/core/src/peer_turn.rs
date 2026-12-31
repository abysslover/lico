//! The state a session keeps of the exchange between agents (M28-P07e): the turn that is open for a peer, the calls that wait behind it, the buffers of a reply and the replies that were
//! deferred to the end of a turn (`PeerTurn`), and what a finished turn tells the caller (`PeerDone`). Plain data and the rules of its own fields; `calls` decides when to change
//! it and `session` holds it. A leaf: it names no module of the host, so that `session` can hold its type when it becomes a component.

use std::collections::VecDeque;

const MAX_PEER_QUEUE: usize = 8;
pub const MAX_DEFERRED_REPLIES: usize = 16;
const MAX_PEER_REPLY: usize = 32 * 1024;

pub struct DeferredReply {
    pub request_id: String,
    pub send_text: String,
    pub shown_text: String,
    pub reply_slot: Option<(String, String, u32)>,
}

pub enum PeerDone {
    Reply {
        caller_id: String,
        from_id: String,
        from_label: String,
        call_id: Option<String>,
        round: u32,
        reply_text: String,
        explicit_sent: bool,
        /// The calls that are over with this turn.
        settled: Vec<String>,
        assistant_text: String,
        /// The other callers whose words went into the same turn, each with what was said after them.
        also: Vec<(Ask, String)>,
    },
    AssistantTurn {
        from_id: String,
        assistant_text: String,
        settled: Vec<String>,
    },
}

/// Who asked: the session, its call when it has one, and the round.
pub type Ask = (String, Option<String>, u32);

/// One input that is with the program, and so one turn that is still to end: the running one is the first.
#[derive(Default)]
pub struct Turn {
    /// A reply of another session that opened it: from whom, the call, its round, and whether the call goes on in another round.
    pub carried: Option<(String, String, u32, bool)>,
    /// The session whose question it is. Taken out (`active`) when the turn is the running one.
    pub ask: Option<Ask>,
    /// The person wrote it.
    pub person: bool,
    /// The program has it behind the running turn, as a turn of its own: later words that join the running turn go past it.
    pub own: bool,
}

#[derive(Default)]
pub struct PeerTurn {
    /// The session the running turn answers, and whether it was answered with a message already.
    pub active: Option<(String, Option<String>, u32, bool)>,
    /// `active` was opened before the input of its question was taken.
    pub(crate) fresh: bool,
    /// The other sessions whose words went into the running turn: where the part of the reply after them begins, and whether it was answered already.
    pub(crate) also: Vec<(Ask, usize, bool)>,
    /// The questions whose input is not with the program yet.
    pub queue: VecDeque<Ask>,
    pub reply_buf: String,
    pub assistant_buf: String,
    pub sent_in_turn: bool,
    /// The person wrote into the running turn: what is said now is for the person, until the work goes on.
    pub(crate) aside: bool,
    /// Calls that ended inside the running turn.
    pub(crate) over: Vec<String>,
    pub turns: VecDeque<Turn>,
    pub next_reply_slot: Option<(String, String, u32)>,
    pub deferred_replies: VecDeque<DeferredReply>,
    /// The end of what the running turn said, and, when it is over and answered no session, the same for whoever asks what the person was told last (`take_said`).
    pub(crate) last_words: String,
    pub(crate) said: Option<String>,
    /// The host has told the agent once, since the person wrote or a card was made, that a question in the text belongs on the Dashboard (M31-P15).
    pub told_of_dashboard: bool,
    /// The person wrote to this session after they last hung up one of its calls: only then may it send to that session again.
    pub person_since_hang_up: bool,
}

/// What is kept of the end of a turn's words: at least the half of it.
const MAX_LAST_WORDS: usize = 8 * 1024;
const CUT_SHORT: &str = "(The person wrote in this conversation before the answer was complete. Ask again for what is missing.)";

impl PeerTurn {
    pub fn clear(&mut self) {
        self.leave_turn();
        self.queue.clear();
        self.next_reply_slot = None;
        self.turns.iter_mut().for_each(|turn| (turn.carried, turn.ask) = (None, None));
    }

    /// Nothing of the running turn is left.
    fn leave_turn(&mut self) {
        (self.active, self.fresh, self.sent_in_turn, self.aside) = (None, false, false, false);
        self.also.clear();
        self.over.clear();
        self.reply_buf.clear();
        self.assistant_buf.clear();
        self.last_words.clear();
    }

    /// What the turn that just ended said last, once: none when it answered another session, or was stopped, or failed.
    pub fn take_said(&mut self) -> Option<String> { self.said.take() }

    pub fn reset_process(&mut self) {
        self.clear();
        self.turns.clear();
        self.deferred_replies.clear();
    }

    /// One more input is with the program. What a person writes is a turn of no call and changes nothing of the exchange that runs: the session still owes its answer to the one that asked
    /// (M31-P07y; before, a word of the person, a shortening too, dropped that answer and left the call open for good).
    pub fn on_record_input(&mut self, person: bool) {
        let carried = if person { None } else { self.next_reply_slot.take().map(|(p, c, r)| (p, c, r, false)) };
        self.told_of_dashboard &= !person;
        self.person_since_hang_up |= person;
        self.push_turn(Turn { carried, person, ..Turn::default() });
    }

    /// The same for the question of another session (`begin_call` came before it): the turn it opens is the one that answers that session, and no other turn is.
    pub fn on_record_question(&mut self) {
        let carried = self.next_reply_slot.take().map(|(p, c, r)| (p, c, r, false));
        let ask = if std::mem::take(&mut self.fresh) { None } else { self.queue.pop_front() };
        self.push_turn(Turn { carried, ask, ..Turn::default() });
    }

    fn push_turn(&mut self, turn: Turn) {
        if self.turns.len() < 64 { self.turns.push_back(turn); }
        self.enter_turn();
    }

    /// The first turn is the running one: its question is the one that is answered now. (While a session is answered the first turn holds no question: it was taken out here.)
    fn enter_turn(&mut self) {
        if let Some(first) = self.turns.front_mut() { first.own = false; }
        if let Some((caller, call_id, round)) = self.turns.front_mut().and_then(|turn| turn.ask.take()) {
            self.active = Some((caller, call_id, round, false));
            self.reply_buf.clear();
        }
    }

    /// Nothing runs and nothing waits for the program: no turn is still to end, and nobody is answered any more. (A program may answer two inputs in one turn; the place of the second would be
    /// taken for the next turn's.)
    pub fn at_rest(&mut self) {
        self.turns.clear();
        if !self.fresh { self.leave_turn(); }
    }

    /// The program is changed and what the session holds goes over (M36-P01): `inputs` are given to the next one, one behind the other, each with a turn of its own. The first goes on with the turn that ran:
    /// whoever waits for the answer of that turn gets it from there. When none ran, the first is new and stands before the others. What the program had taken into its turn already belongs to the first.
    pub fn goes_over(&mut self, inputs: usize) {
        if std::mem::take(&mut self.fresh) {
            self.queue.extend(self.active.take().map(|(caller, call_id, round, _)| (caller, call_id, round))); // (its question comes as an input that waits)
        }
        for _ in inputs.max(1)..self.turns.len() { self.merge_steered_turn(); }
        if self.turns.len() < inputs {
            if let Some(first) = self.turns.front_mut() {
                first.ask = self.active.take().filter(|asked| !asked.3).map(|(caller, call_id, round, _)| (caller, call_id, round)).or(first.ask.take());
            }
            while self.turns.len() < inputs { self.turns.push_front(Turn::default()); }
        }
        self.aside = false; // the work goes on
    }

    /// The conversation was emptied in the program that runs (M36-P02), which has `has` inputs in its own line; `after` more wait at the host. Before those the host gives it `more` of its own, and with
    /// `again` they end with what the turn that ran had been given: the answer that turn owed is the last of theirs. (Without a line in the program they are the first, as `goes_over` takes it.)
    pub fn comes_behind(&mut self, has: usize, more: usize, again: bool, after: usize) {
        if has == 0 || more == 0 { return; }
        let ran = self.turns.len() > has + after;
        let mut owed = Turn::default();
        if ran && again {
            owed = self.turns.pop_front().unwrap_or_default();
            owed.ask = self.active.take().filter(|asked| !asked.3).map(|(caller, call_id, round, _)| (caller, call_id, round)).or(owed.ask);
            self.leave_turn();
        }
        let at = (has + usize::from(ran && !again)).min(self.turns.len());
        self.turns.insert(at, owed);
        for _ in 1..more { self.turns.insert(at, Turn::default()); }
        self.enter_turn();
    }

    /// Session `old` goes on as `new`: what is owed to it, or comes from it, is of that one now.
    pub fn goes_on_in(&mut self, old: &str, new: &str) {
        let turns = self.turns.iter_mut().flat_map(|turn| turn.ask.as_mut().map(|ask| &mut ask.0).into_iter().chain(turn.carried.as_mut().map(|from| &mut from.0)));
        let slots = self.deferred_replies.iter_mut().filter_map(|held| held.reply_slot.as_mut()).chain(self.next_reply_slot.as_mut()).map(|slot| &mut slot.0);
        let asks = self.queue.iter_mut().chain(self.also.iter_mut().map(|(ask, _, _)| ask)).map(|ask| &mut ask.0).chain(self.active.as_mut().map(|asked| &mut asked.0));
        turns.chain(slots).chain(asks).filter(|id| *id == old).for_each(|id| *id = new.to_string());
    }

    /// The input that was recorded last goes to the program before the `waiting` ones that were recorded ahead of it (the answer to a question of agy, M36-P08).
    pub fn goes_past(&mut self, waiting: usize) {
        let Some(last) = self.turns.pop_back() else { return };
        let at = self.turns.len().saturating_sub(waiting);
        if let Some(first) = self.turns.front_mut().filter(|_| at == 0) {
            first.ask = self.active.take().map(|(caller, call_id, round, _)| (caller, call_id, round)).or(first.ask.take());
        }
        self.turns.insert(at, last);
        self.enter_turn();
    }

    /// An input of the person that waits, with `behind` others after it, is not sent.
    pub fn not_sent(&mut self, behind: usize) {
        let Some(at) = self.turns.len().checked_sub(behind + 1) else { return };
        if self.turns[at].person && self.turns[at].ask.is_none() && self.turns[at].carried.is_none() { self.turns.remove(at); }
    }


    /// No session is owed an answer, and no reply of another one waits for its turn.
    pub fn owes_nothing(&self) -> bool { self.queue.is_empty() && self.deferred_replies.is_empty() && !self.answers_a_session() }

    /// The input that was recorded last was given to the program as a turn of its own, behind the one that runs. (With no other turn it is the running one, and waits for nothing.)
    pub fn last_waits(&mut self) {
        if self.turns.len() > 1 { self.turns.back_mut().unwrap().own = true; }
    }

    /// Whether nothing but the turn that runs is open between this session and others; it may owe one an answer.
    pub fn only_this_turn(&self) -> bool { self.queue.is_empty() && self.deferred_replies.is_empty() && self.turns.len() <= 1 }

    /// The words of the next input went into the running turn: there is one turn less, and what the next one was for is this one's now.
    pub fn merge_steered_turn(&mut self) {
        let at = self.turns.iter().skip(1).position(|turn| !turn.own).map_or(1, |n| n + 1); // the next after the running one that joins it: inputs that still wait keep their turns (M31-P07u)
        let Some(joined) = self.turns.remove(at) else { return };
        if let (Some(steered), Some(front)) = (joined.carried, self.turns.front_mut()) {
            match &front.carried {
                None => front.carried = Some(steered),
                Some(own) if own.1 != steered.1 => self.over.push(steered.1),
                Some(_) => {}
            }
        }
        match joined.ask {
            Some((caller, call_id, round)) if self.active.is_none() => {
                self.active = Some((caller, call_id, round, false));
                self.reply_buf.clear();
            }
            Some(ask) if self.is_answering(&ask.0) => {} // it asked more of the same turn: one answer
            Some(ask) => self.also.push((ask, self.reply_buf.len(), false)),
            None if joined.person => self.aside = self.active.is_some(),
            None => {}
        }
    }

    /// The program took one more input, and `waiting` are not taken yet: all that are taken belong to the running turn.
    pub fn taken(&mut self, waiting: usize) {
        if self.turns.len().saturating_sub(waiting) == 1 { self.reply_buf.clear(); } // its turn begins here: what was said before is of a turn the program began by itself
        for _ in 1..self.turns.len().saturating_sub(waiting) { self.merge_steered_turn(); }
    }

    /// The work goes on after the person was answered: what is said from here on is for the session that asked.
    pub fn work_goes_on(&mut self) { self.aside = false; }

    /// Whether a turn that runs or waits answers another session already (the one that is just being asked about is not counted), or an input waits that no question may go past.
    pub fn answers_a_session(&self) -> bool { (self.active.is_some() && !self.fresh) || self.turns.iter().any(|turn| turn.carried.is_some() || turn.ask.is_some() || turn.own) }

    pub fn mark_burst_continued(&mut self, round: u32) {
        if let Some((_, _, r, cont)) = self.turns.front_mut().and_then(|turn| turn.carried.as_mut()) { (*r, *cont) = (round, true); }
    }

    pub fn begin_call(&mut self, caller_id: &str, call_id: Option<String>, round: u32) {
        if self.active.is_none() && self.turns.is_empty() {
            self.active = Some((caller_id.to_string(), call_id, round.max(1), false));
            self.fresh = true;
            self.reply_buf.clear();
        } else if self.queue.len() < MAX_PEER_QUEUE {
            self.queue.push_back((caller_id.to_string(), call_id, round.max(1)));
        }
    }

    /// The questions that wait, the newest first.
    fn asks(&mut self) -> impl Iterator<Item = &mut Ask> {
        self.queue.iter_mut().rev().chain(self.turns.iter_mut().rev().filter_map(|turn| turn.ask.as_mut())).chain(self.also.iter_mut().rev().map(|(ask, _, _)| ask))
    }

    pub fn attach_call(&mut self, caller_id: &str, call_id: String, round: u32) {
        if let Some((_, cid, r)) = self.asks().find(|item| item.0 == caller_id && item.1.is_none()) {
            *cid = Some(call_id);
            *r = round.max(1);
            return;
        }
        if let Some((c, cid, r, _)) = self.active.as_mut() {
            if c == caller_id {
                *cid = Some(call_id);
                *r = round.max(1);
            }
        }
    }

    /// The person ended the call: nothing of it goes on, and the session may not begin it again by itself.
    pub fn hang_up(&mut self, call_id: &str) {
        self.person_since_hang_up = false;
        let of_it = |ask: &Ask| ask.1.as_deref() == Some(call_id);
        self.queue.retain(|ask| !of_it(ask));
        self.also.retain(|(ask, _, _)| !of_it(ask));
        if self.next_reply_slot.as_ref().is_some_and(|(_, cid, _)| cid == call_id) { self.next_reply_slot = None; }
        for item in &mut self.deferred_replies {
            if item.reply_slot.as_ref().is_some_and(|(_, cid, _)| cid == call_id) { item.reply_slot = None; }
        }
        for turn in &mut self.turns {
            if turn.carried.as_ref().is_some_and(|(_, cid, _, _)| cid == call_id) { turn.carried = None; }
            if turn.ask.as_ref().is_some_and(of_it) { turn.ask = None; }
        }
        if self.active.as_ref().is_some_and(|(_, cid, _, _)| cid.as_deref() == Some(call_id)) {
            (self.active, self.fresh) = (None, false);
            self.reply_buf.clear();
        }
    }

    pub fn rollback_failed_send(&mut self, caller_id: &str) {
        if self.queue.back().is_some_and(|(c, _, _)| c == caller_id) {
            self.queue.pop_back();
        } else if self.fresh && self.active.as_ref().is_some_and(|(c, _, _, _)| c == caller_id) {
            (self.active, self.fresh) = (None, false);
        }
    }

    pub fn is_answering(&self, target_id: &str) -> bool {
        self.active.as_ref().is_some_and(|(c, _, _, _)| c == target_id) || self.also.iter().any(|((c, _, _), _, _)| c == target_id)
    }

    /// The call in which `target_id` is answered now.
    pub fn call_id_with(&self, target_id: &str) -> Option<String> {
        let running = self.active.iter().map(|(c, cid, _, _)| (c, cid));
        running.chain(self.also.iter().map(|((c, cid, _), _, _)| (c, cid))).find(|(c, _)| *c == target_id).and_then(|(_, cid)| cid.clone())
    }

    pub fn note_outbound_to(&mut self, target_id: &str) -> Option<(Option<String>, u32)> {
        let running = self.active.iter_mut().map(|(c, cid, r, sent)| (c, cid, r, sent));
        let (_, cid, r, sent) = running.chain(self.also.iter_mut().map(|((c, cid, r), _, sent)| (c, cid, r, sent))).find(|(c, _, _, _)| *c == target_id)?;
        *sent = true;
        Some((cid.clone(), *r))
    }

    pub fn push_line(&mut self, raw_line: &str) {
        let cleaned = lico_text::sanitize(raw_line);
        if self.assistant_buf.len() < 16 * 1024 {
            if !self.assistant_buf.is_empty() { self.assistant_buf.push('\n'); }
            let rem = (16usize * 1024).saturating_sub(self.assistant_buf.len());
            self.assistant_buf.push_str(&lico_text::clip(&cleaned, rem));
        }
        if self.last_words.len() + cleaned.len() > MAX_LAST_WORDS {
            let from = self.last_words.ceil_char_boundary(self.last_words.len().saturating_sub(MAX_LAST_WORDS / 2));
            self.last_words.drain(..from);
        }
        self.last_words.push('\n');
        self.last_words.push_str(&lico_text::clip(&cleaned, MAX_LAST_WORDS / 2));
        if self.active.is_some() && !self.aside && self.reply_buf.len() < MAX_PEER_REPLY {
            if !self.reply_buf.is_empty() { self.reply_buf.push('\n'); }
            let rem = MAX_PEER_REPLY.saturating_sub(self.reply_buf.len());
            self.reply_buf.push_str(&lico_text::clip(&cleaned, rem));
        }
    }

    /// The running turn is over: the calls that end with it. One that goes on in another round is not among them.
    fn end_turn(&mut self) -> Vec<String> {
        let mut over = std::mem::take(&mut self.over);
        over.extend(self.turns.pop_front().and_then(|turn| turn.carried).and_then(|(_, cid, _, cont)| (!cont).then_some(cid)));
        over
    }

    pub fn finish(&mut self, self_id: &str, self_label: String) -> Option<PeerDone> {
        let settled = self.end_turn();
        self.said = self.active.is_none().then(|| std::mem::take(&mut self.last_words));
        let assistant_text = if self.sent_in_turn { String::new() } else { std::mem::take(&mut self.assistant_buf) };
        let (from_id, text, cut_short) = (self_id.to_string(), std::mem::take(&mut self.reply_buf), self.aside);
        let part = |from: usize| {
            let said = text.get(from..).unwrap_or("").trim_start_matches('\n');
            if cut_short { format!("{said}\n{CUT_SHORT}").trim_start().to_string() } else { said.to_string() }
        };
        let done = if let Some((caller_id, call_id, round, explicit_sent)) = self.active.take() {
            let also = std::mem::take(&mut self.also).into_iter().filter(|(_, _, sent)| !sent).map(|(ask, from, _)| (ask, part(from))).collect();
            Some(PeerDone::Reply { caller_id, from_id, from_label: self_label, call_id, round, reply_text: part(0), explicit_sent, settled, assistant_text, also })
        } else if !settled.is_empty() || assistant_text.contains('@') {
            Some(PeerDone::AssistantTurn { from_id, assistant_text, settled })
        } else {
            None
        };
        self.leave_turn();
        self.enter_turn();
        done
    }

    /// The agent said its answer and waits only for work of its own that runs beside it (M33-P47): the program keeps such a turn open, for days when a clock of its own runs. Whoever asked gets what was
    /// said now, and what waited for the end of the turn goes into it. The turn itself is still to end; it answers nobody any more.
    pub fn rests(&mut self, self_id: &str, self_label: String) -> Option<PeerDone> {
        for turn in &mut self.turns { turn.own &= turn.person; } // (a shortening of the person's is a turn of its own in any case)
        let owes = self.active.is_some() && !self.fresh || self.turns.front().is_some_and(|turn| turn.carried.is_some());
        if !owes || self.turns.is_empty() {
            if self.active.is_none() && !self.last_words.is_empty() {
                self.said = Some(std::mem::take(&mut self.last_words));
            }
            return None;
        }
        self.turns.insert(1, Turn::default()); // the running one from here on: `finish` takes the one before it away
        self.finish(self_id, self_label)
    }

    /// The turn ended with no answer (it was stopped, or it failed): what is left to tell are the calls it was for, which are over.
    pub fn drop_active(&mut self, self_id: &str) -> Option<PeerDone> {
        let mut settled = self.end_turn();
        settled.extend(self.active.take().and_then(|(_, cid, _, _)| cid));
        settled.extend(std::mem::take(&mut self.also).into_iter().filter_map(|((_, cid, _), _, _)| cid));
        self.said = None;
        self.leave_turn();
        self.enter_turn();
        (!settled.is_empty()).then(|| PeerDone::AssistantTurn { from_id: self_id.to_string(), assistant_text: String::new(), settled })
    }
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/peer_turn_tests.rs"]
mod tests;

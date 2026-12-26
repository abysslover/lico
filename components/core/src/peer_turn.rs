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
        settled_burst_call: Option<String>,
        assistant_text: String,
    },
    AssistantTurn {
        from_id: String,
        assistant_text: String,
        settled_burst_call: Option<String>,
    },
}

#[derive(Default)]
pub struct PeerTurn {
    pub active: Option<(String, Option<String>, u32, bool)>,
    pub queue: VecDeque<(String, Option<String>, u32)>,
    pub reply_buf: String,
    pub assistant_buf: String,
    pub sent_in_turn: bool,
    pub turn_fifo: VecDeque<Option<(String, String, u32, bool)>>,
    pub next_reply_slot: Option<(String, String, u32)>,
    pub deferred_replies: VecDeque<DeferredReply>,
}

impl PeerTurn {
    pub fn clear(&mut self) {
        self.active = None;
        self.queue.clear();
        self.reply_buf.clear();
        self.assistant_buf.clear();
        self.sent_in_turn = false;
        self.next_reply_slot = None;
        for slot in &mut self.turn_fifo { *slot = None; }
    }

    pub fn reset_process(&mut self) {
        self.clear();
        self.turn_fifo.clear();
        self.deferred_replies.clear();
    }

    pub fn on_record_input(&mut self, is_person: bool) {
        let slot = self.next_reply_slot.take().map(|(p, c, r)| (p, c, r, false));
        if is_person { self.clear(); }
        if self.turn_fifo.len() < 64 { self.turn_fifo.push_back(if is_person { None } else { slot }); }
    }

    pub fn merge_steered_turn(&mut self) {
        if let Some(Some(steered)) = self.turn_fifo.remove(1) { // the next after the running one: inputs that still wait keep their turns (M31-P07u)
            if let Some(front @ None) = self.turn_fifo.front_mut() { *front = Some(steered); }
        }
    }

    pub fn mark_burst_continued(&mut self, round: u32) {
        if let Some(Some((_, _, r, cont))) = self.turn_fifo.front_mut() { (*r, *cont) = (round, true); }
    }

    pub fn mark_burst_settled(&mut self) {
        if let Some(Some((_, _, _, cont))) = self.turn_fifo.front_mut() { *cont = true; }
    }

    pub fn begin_call(&mut self, caller_id: &str, call_id: Option<String>, round: u32) {
        if let Some((c, cid, r, _)) = self.active.as_mut() {
            if c == caller_id {
                if call_id.is_some() {
                    *cid = call_id;
                    *r = round;
                }
                return;
            }
        }
        if self.active.is_none() {
            self.active = Some((caller_id.to_string(), call_id, round.max(1), false));
            self.reply_buf.clear();
        } else if self.queue.len() < MAX_PEER_QUEUE {
            self.queue.push_back((caller_id.to_string(), call_id, round.max(1)));
        }
    }

    pub fn attach_call(&mut self, caller_id: &str, call_id: String, round: u32) {
        if let Some((_, cid, r)) = self.queue.iter_mut().rev().find(|item| item.0 == caller_id && item.1.is_none()) {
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

    pub fn cancel_call(&mut self, call_id: &str) {
        self.queue.retain(|(_, cid, _)| cid.as_deref() != Some(call_id));
        if self.next_reply_slot.as_ref().is_some_and(|(_, cid, _)| cid == call_id) { self.next_reply_slot = None; }
        for item in &mut self.deferred_replies {
            if item.reply_slot.as_ref().is_some_and(|(_, cid, _)| cid == call_id) { item.reply_slot = None; }
        }
        for slot in &mut self.turn_fifo {
            if slot.as_ref().is_some_and(|(_, cid, _, _)| cid == call_id) { *slot = None; }
        }
        if self.active.as_ref().is_some_and(|(_, cid, _, _)| cid.as_deref() == Some(call_id)) {
            self.active = self.queue.pop_front().map(|(c, cid, r)| (c, cid, r, false));
            self.reply_buf.clear();
        }
    }

    pub fn rollback_failed_send(&mut self, caller_id: &str) {
        if self.queue.back().is_some_and(|(c, _, _)| c == caller_id) {
            self.queue.pop_back();
        } else if self.active.as_ref().is_some_and(|(c, _, _, _)| c == caller_id) && self.reply_buf.is_empty() {
            self.active = self.queue.pop_front().map(|(c, cid, r)| (c, cid, r, false));
        }
    }

    pub fn is_answering(&self, target_id: &str) -> bool { self.active.as_ref().is_some_and(|(c, _, _, _)| c == target_id) }
    pub fn active_call_id(&self) -> Option<String> { self.active.as_ref().and_then(|(_, cid, _, _)| cid.clone()) }

    pub fn note_outbound_to(&mut self, target_id: &str) -> Option<(Option<String>, u32)> {
        if let Some((caller, cid, r, sent)) = self.active.as_mut() {
            if caller == target_id {
                *sent = true;
                return Some((cid.clone(), *r));
            }
        }
        None
    }

    pub fn push_line(&mut self, raw_line: &str) {
        let cleaned = lico_text::sanitize(raw_line);
        if self.assistant_buf.len() < 16 * 1024 {
            if !self.assistant_buf.is_empty() { self.assistant_buf.push('\n'); }
            let rem = (16usize * 1024).saturating_sub(self.assistant_buf.len());
            self.assistant_buf.push_str(&lico_text::clip(&cleaned, rem));
        }
        if self.active.is_some() && self.reply_buf.len() < MAX_PEER_REPLY {
            if !self.reply_buf.is_empty() { self.reply_buf.push('\n'); }
            let rem = MAX_PEER_REPLY.saturating_sub(self.reply_buf.len());
            self.reply_buf.push_str(&lico_text::clip(&cleaned, rem));
        }
    }

    pub fn finish(&mut self, self_id: &str, self_label: String) -> Option<PeerDone> {
        let settled_burst_call = self.turn_fifo.pop_front().flatten().and_then(|(_, cid, _, cont)| (!cont).then_some(cid));
        let asst = if std::mem::take(&mut self.sent_in_turn) { String::new() } else { std::mem::take(&mut self.assistant_buf) };
        if let Some((caller_id, call_id, round, explicit_sent)) = self.active.take() {
            let reply_text = std::mem::take(&mut self.reply_buf);
            self.active = self.queue.pop_front().map(|(c, cid, r)| (c, cid, r, false));
            return Some(PeerDone::Reply { caller_id, from_id: self_id.to_string(), from_label: self_label, call_id, round, reply_text, explicit_sent, settled_burst_call, assistant_text: asst });
        }
        if settled_burst_call.is_some() || asst.contains('@') {
            return Some(PeerDone::AssistantTurn { from_id: self_id.to_string(), assistant_text: asst, settled_burst_call });
        }
        None
    }

    pub fn drop_active(&mut self) {
        let _ = self.turn_fifo.pop_front();
        self.active = self.queue.pop_front().map(|(c, cid, r)| (c, cid, r, false));
        self.reply_buf.clear();
        self.assistant_buf.clear();
        self.sent_in_turn = false;
    }
}

#[cfg(test)]
#[path = "peer_turn_tests.rs"]
mod tests;

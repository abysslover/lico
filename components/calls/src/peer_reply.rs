//! Deferred peer-reply queueing and flushing for busy sessions (split out of `calls` so `input` names no call hub).

use std::sync::mpsc::TrySendError;

use lico_core::peer_turn::{DeferredReply, MAX_DEFERRED_REPLIES};
use lico_core::session::{now_secs, InputState, Origin, Session};

/// Queue a peer reply while `s` is busy so it flushes when the active turn completes. An agent that only waits for its own work takes it at once: such a turn may stay open for days (M33-P47).
pub fn try_defer_peer_reply(
    s: &mut Session,
    request_id: &str,
    send_text: &str,
    shown_text: &str,
    origin: Origin,
) -> bool {
    let has_sink = s.claude.is_some() || s.codex.is_some() || s.input_tx.is_some() || s.driver.is_some(); // (`driver`, M25-P06: an `agy` session takes a deferred reply like the others)
    if !s.busy
        || s.resting
        || !has_sink
        || !matches!(origin, Origin::PeerReply | Origin::PeerReplySession(_))
        || s.peer_turn.deferred_replies.len() >= MAX_DEFERRED_REPLIES
    {
        return false;
    }
    s.accept_deferred_peer(request_id, origin, now_secs());
    let reply_slot = s.peer_turn.next_reply_slot.take();
    s.peer_turn.deferred_replies.push_back(DeferredReply {
        request_id: request_id.to_string(),
        send_text: send_text.to_string(),
        shown_text: shown_text.to_string(),
        reply_slot,
    });
    true
}

/// Whether the program was asked to empty its conversation, has not said so (M36-P02), and has an input already. The next one waits here: what is taken up just before the conversation is empty is given to
/// the new one again, and stands before all that waits. agy, whose conversation is made short, gets none (M36-P08).
pub fn one_at_a_time(s: &Session) -> bool {
    s.emptying.is_some() && (s.driver.is_some() || s.busy || lico_core::program::of_link(s).is_some_and(|program| !program.has(s).is_empty()))
}

/// A turn of `s` is over: hand its program the peer replies that were held back. The program of a driver keeps inputs in line by itself, so it gets them also when another input is there
/// already: that one was there at every end of a turn when a third session kept asking, and thirteen messages stood for hours (2026-12-28). The others get one when they rest.
pub fn flush_deferred(s: &mut Session) {
    let resting = s.resting;
    while (!s.busy || s.driver.is_some()) && !one_at_a_time(s) {
        let Some(mut item) = s.peer_turn.deferred_replies.pop_front() else { break };
        let (behind, joins) = (s.busy, s.busy && resting); // (an agent that only waits for its own work takes it into the turn that is open, M33-P47)
        if !behind && s.waiting.is_empty() { s.peer_turn.at_rest(); }
        s.peer_turn.next_reply_slot = item.reply_slot.take();
        let sent = if let Some(link) = s.driver.as_mut() {
            if joins { link.join_input(&item.request_id, &item.send_text) } else { link.send_input(&item.request_id, &item.send_text) }.map(|()| s.set_busy(true))
        } else if let Some(program) = lico_core::program::of_link(s) {
            let busy = s.codex.is_some(); // a Codex turn is marked busy here; a Claude turn marks itself
            program.send_input(s, &item.request_id, &item.send_text, Vec::new()).map(|()| if busy { s.set_busy(true) })
        } else if let Some(tx) = s.input_tx.as_ref() {
            let line = format!("I {} {}", item.request_id, lico_util::hex::hex(item.send_text.as_bytes()));
            match tx.try_send(line) {
                Ok(()) => {
                    s.set_busy(true);
                    Ok(())
                }
                Err(TrySendError::Full(_)) => Err("busy"),
                Err(_) => Err("session_exited"),
            }
        } else {
            Err("session_exited")
        };
        match sent {
            Ok(()) => {
                s.record_flushed_peer(&item.shown_text, now_secs());
                if behind && !joins { s.peer_turn.last_waits(); }
                if behind || s.emptying.is_some() { s.wait(&item.request_id, item.send_text); }
            }
            Err("busy") if behind => {
                item.reply_slot = s.peer_turn.next_reply_slot.take();
                s.peer_turn.deferred_replies.push_front(item); // its line is full: at the next end of a turn
                break;
            }
            Err(_) => {
                s.peer_turn.next_reply_slot = None;
                s.advance_input(&item.request_id, InputState::Failed);
            }
        }
    }
}

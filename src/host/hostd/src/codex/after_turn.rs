//! What a Codex session does when a turn ends (M31-P07x, moved out of `codex`): the program takes no words into the turn that makes the conversation shorter, and ends a turn that runs for it, so both
//! wait here for each other.

use serde_json::json;

use super::{codex_mut, record, rpc, send_input, Pending};
use crate::session::{InputState, Session};

/// What waited for the turn, when none runs and none was asked for: the shortening first (once for all that asked), and the inputs that came meanwhile when that is over.
pub(super) fn go_on(s: &mut Session) -> Result<(), &'static str> {
    let Some(thread) = s.codex_thread.clone() else { return Ok(()) };
    let Some(link) = codex_mut(&mut s.codex) else { return Ok(()) };
    if link.compacting || link.active_turn.is_some() || link.pending.values().any(|p| matches!(p, Pending::Turn(_))) {
        return Ok(());
    }
    if !link.shorten.is_empty() {
        let asked = std::mem::take(&mut link.shorten);
        let first = asked.first().cloned();
        if let Err(code) = rpc(link, "thread/compact/start", json!({"threadId": thread}), Pending::Compact(asked.clone()), first) {
            for request_id in asked {
                s.advance_input(&request_id, InputState::Failed);
            }
            return Err(code);
        }
        link.compacting = true;
        s.set_busy(true);
        s.compacting = true;
        return Ok(());
    }
    for (request_id, text) in std::mem::take(&mut link.held) {
        if send_input(s, &request_id, &text).is_err() {
            s.advance_input(&request_id, InputState::Failed);
            record(s, "[error] an input that waited for the shortening could not be sent: send it once more");
        }
    }
    Ok(())
}

//! What a Codex session does when a turn ends (M31-P07x, moved out of `codex`): the program takes no words into the turn that makes the conversation shorter, and ends a turn that runs for it, so both
//! wait here for each other.

use serde_json::{json, Value};

use super::{codex_mut, record, rpc, send_input, Pending};
use crate::core::Shared;
use crate::session::{tasks::Task, InputState, Session};

/// Tells the agent that a command it left running has ended, which starts its next turn (M31-P10). A conversation over the person's limit is never woken by the host: only the record says it.
pub(super) fn tell(shared: &Shared, session: &str, words: &str) {
    if shared.cfg.registry_dir.parent().is_some_and(|state| crate::guard::over_limit(state, session)) {
        if let Some(found) = crate::core::find(shared, session) {
            record(&mut found.lock().unwrap(), "[background] a command ended; the agent is not told, because the conversation is over your limit: write to it to go on");
        }
        return;
    }
    crate::input::notice(shared, session, "background", words);
}

/// The turn is over: what it left running is counted.
pub(super) fn over(s: &mut Session, status: &str) {
    let Some(link) = codex_mut(&mut s.codex) else { return };
    (link.active_turn, link.compacting) = (None, false);
    link.commands.turn_over(status == "completed");
    let left = link.commands.left();
    let _ = rpc(link, "account/rateLimits/read", json!({"excludeResetCreditDetails": true}), Pending::RateLimits, None);
    count(s, left);
}

pub(super) fn command_ended(s: &mut Session, item: &str, exit: Option<i64>, output: &str) {
    let Some(link) = codex_mut(&mut s.codex) else { return };
    link.commands.ended(item, exit, output, link.active_turn.is_some());
    let left = link.commands.left();
    count(s, left);
}

fn count(s: &mut Session, left: Vec<Task>) {
    s.background = left.len() as u32;
    s.tasks.run_now(left, crate::session::now_secs());
}

/// What waited for the turn, when none runs and none was asked for: the model and the effort chosen while it ran (the next turn carries them, M33-P05), the shortening (once for all that asked), and the inputs that came meanwhile when that is over.
pub(super) fn go_on(s: &mut Session) -> Result<(), &'static str> {
    let Some(thread) = s.codex_thread.clone() else { return Ok(()) };
    let Some(link) = codex_mut(&mut s.codex) else { return Ok(()) };
    if link.compacting || link.active_turn.is_some() || link.pending.values().any(|p| matches!(p, Pending::Turn(_))) {
        return Ok(());
    }
    s.settle_choice();
    let Some(link) = codex_mut(&mut s.codex) else { return Ok(()) };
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
        let pictures = codex_mut(&mut s.codex).and_then(|link| link.held_pictures.remove(&request_id)).unwrap_or_default();
        if send_input(s, &request_id, &text, pictures).is_err() {
            s.advance_input(&request_id, InputState::Failed);
            record(s, "[error] an input that waited for the shortening could not be sent: send it once more");
        }
    }
    Ok(())
}

/// The items of one input: its pictures, in their order, and then its words.
pub(super) fn items(text: &str, pictures: &[String]) -> Value {
    pictures.iter().map(|url| json!({"type": "image", "url": url})).chain(std::iter::once(json!({"type": "text", "text": text, "text_elements": []}))).collect()
}

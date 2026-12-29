//! What a Codex session does when a turn ends (M31-P07x, moved out of `codex`): the program takes no words into the turn that makes the conversation shorter, and ends a turn that runs for it, so both
//! wait here for each other.

use serde_json::{json, Value};

use super::threads::Input;
use super::{codex_mut, codex_ref, record, rpc, send_input, Link, Pending, MAX_OPEN_ITEMS};
use crate::agent_answers;
use crate::core::Shared;
use crate::session::{InputState, Origin, Session};

/// Tells the agent that a command it left running has ended, which starts its next turn (M31-P10). A conversation over the person's limit is never woken by the host: only the record says it.
pub(super) fn tell(shared: &Shared, session: &str, request: &str, words: &str) {
    if over_limit(shared, session) {
        if let Some(found) = crate::core::find(shared, session) {
            record(&mut found.lock().unwrap(), "[background] a command ended; the agent is not told, because the conversation is over your limit: write to it to go on");
        }
        return;
    }
    say(shared, session, request, "background", words);
}

/// The words of the host to the main thread, in the input `request`.
fn say(shared: &Shared, session: &str, request: &str, about: &str, words: &str) {
    let text = format!("[from lico | {} | {about}]\n{words}", crate::transfer_words::hhmm_now());
    if let Err(code) = crate::input::send(shared, session, None, request, &text, Origin::Host, None) {
        eprintln!("lico-host: notice dropped session={session} about={about} cause={code}"); // (an answer of an agent is told after the next turn: `Threads::settle`)
    }
}

fn over_limit(shared: &Shared, session: &str) -> bool {
    shared.cfg.registry_dir.parent().is_some_and(|state| crate::guard::over_limit(state, session))
}

/// The turn is over: what it left running is counted.
pub(super) fn over(s: &mut Session, status: &str) {
    let Some(link) = codex_mut(&mut s.codex) else { return };
    (link.active_turn, link.compacting) = (None, false);
    link.commands.turn_over(status == "completed");
    link.threads.turn_over(status == "completed");
    // words that were put into a turn just before it was stopped are thrown away by the program without a sign (measured with 0.180.0); a turn that came to its own end has read them
    for (request, _) in std::mem::take(&mut link.steered).into_iter().filter(|_| status != "completed") {
        lost(link, &request);
    }
    let _ = rpc(link, "account/rateLimits/read", json!({"excludeResetCreditDetails": true}), Pending::RateLimits, None);
    count(s);
}

fn lost(link: &mut Link, request: &str) {
    link.commands.lost(request);
    link.threads.lost(request);
}

/// The program has put an input into the turn that runs. The model has it when the program says it as an item of the conversation (`heard`), and not yet with the answer to the steer. When that answer comes
/// behind the end of the turn, nobody says any more what became of the words.
pub(super) fn steered(link: &mut Link, request: String, words: String) {
    if link.active_turn.is_none() {
        lost(link, &request);
    } else if link.steered.len() < MAX_OPEN_ITEMS {
        link.steered.push((request, words));
    }
}

/// Words of an input stand in the conversation now.
pub(super) fn heard(s: &mut Session, item: &Value) {
    let Some(link) = codex_mut(&mut s.codex).filter(|link| !link.steered.is_empty()) else { return };
    let said: String = item["content"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str()).collect();
    link.steered.retain(|(_, words)| !said.contains(words.as_str()));
}

/// A command ended. `own`: it is of the main thread, whose model hears of it in the turn that runs; the model of a conversation before hears nothing for this one (M36-P05).
pub(super) fn command_ended(s: &mut Session, params: &Value, own: bool) {
    let Some(link) = codex_mut(&mut s.codex) else { return };
    let item = &params["item"];
    link.commands.ended(item["id"].as_str().unwrap_or(""), item["exitCode"].as_i64(), item["aggregatedOutput"].as_str().unwrap_or(""), own && link.active_turn.is_some());
    count(s);
}

/// A sign of an agent or of a thread nobody has named (M36-P05): `line` stands in the record when an agent began or ended.
pub(super) fn follows(s: &mut Session, line: Option<String>) {
    if let Some(line) = line {
        record(s, &line);
    }
    count(s);
}

/// What runs beside the main thread: the commands its turns left, and the agents that work.
fn count(s: &mut Session) {
    let Some(link) = codex_ref(&s.codex) else { return };
    let mut left = link.commands.left();
    left.extend(link.threads.at_work());
    left.sort_by(|a, b| (a.since, &a.id).cmp(&(b.since, &b.id)));
    s.background = left.len() as u32;
    s.tasks.run_now(left, crate::session::now_secs());
}

/// The words of the host that are on their way to the main thread: the session, the number of the input, what it is about, and the text.
pub(super) type Telling = (String, String, String, String);

/// Looks after the answers of the agents (M36-P05), at every message: which of them the main thread has by now, which it is to be told, and what of it stands on the disk.
pub(super) fn answers(shared: &Shared, s: &mut Session) -> Option<Telling> {
    let link = codex_mut(&mut s.codex)?;
    if !link.threads.has_answers() {
        return None; // (as nearly always: this is asked for every piece of a text)
    }
    let mut threads = std::mem::take(&mut link.threads);
    let link = codex_ref(&s.codex)?;
    let on_the_way = |id: &str| {
        s.waiting.iter().any(|(waits, _)| waits == id) || link.held.iter().any(|(held, _)| held == id) || link.pending.values().any(|asked| matches!(asked, Pending::Turn(turn) | Pending::Steer(turn, ..) if turn == id))
    };
    threads.settle(|id| match s.input_state(id) {
        _ if link.steered.iter().any(|(steered, _)| steered == id) => Input::Waits,
        Some(InputState::Observed) => Input::Taken,
        _ if on_the_way(id) => Input::Waits,
        _ => Input::Lost,
    });
    let turn = s.busy || link.active_turn.is_some() || link.compacting;
    let request = format!("a-{}", lico_util::random::random_hex(8));
    let telling = threads.to_tell(turn, &request).map(|(about, words)| (s.id.clone(), request, about, words));
    if let Some(answers) = threads.to_keep() {
        agent_answers::keep(shared, &s.id, &answers); // (under the lock of the session: a deletion comes before it or after it)
    }
    codex_mut(&mut s.codex)?.threads = threads;
    telling
}

/// Tells the main thread what its agents answered, which starts its next turn. As with a command, a conversation over the person's limit is not woken: the answers wait for its next turn.
/// While the session goes over to an empty conversation they wait for that one (`Session::going_on`), whatever the one before it holds.
pub(super) fn tell_answers(shared: &Shared, (session, request, about, words): Telling) {
    let Some(found) = crate::core::find(shared, &session) else { return };
    if found.lock().unwrap().going_on || !over_limit(shared, &session) {
        return say(shared, &session, &request, &about, &words);
    }
    let mut s = found.lock().unwrap();
    record(&mut s, &format!("[background] {about}: the answer is kept and not told yet, because the conversation is over your limit: write to it to go on"));
    let Some(link) = codex_mut(&mut s.codex) else { return };
    link.threads.over_the_limit(&request);
    if let Some(answers) = link.threads.to_keep() {
        agent_answers::keep(shared, &session, &answers);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_a_program_took_are_the_models_when_they_stand_in_the_conversation() {
        let w = crate::test_shared::world(&[crate::test_shared::ONE]);
        w.with(crate::test_shared::ONE, |s| {
            let (a, b) = std::io::pipe().unwrap();
            let mut link = super::super::served::link(std::sync::mpsc::sync_channel(8).0, lico_procs::pipes(b, a).0, None, "/w".into());
            link.active_turn = Some("t1".into());
            for id in ["c0", "c1", "c2"] {
                link.commands.started(id, id, 5);
            }
            link.commands.answered();
            link.commands.turn_over(true);
            let tell = |link: &mut Link, id: &str| {
                link.commands.ended(id, Some(0), "", false);
                link.commands.to_tell(|| id.into()).unwrap()
            };
            let (one, two, three) = (tell(&mut link, "c0"), tell(&mut link, "c1"), tell(&mut link, "c2"));
            steered(&mut link, one.0, one.1.clone());
            steered(&mut link, two.0, two.1.clone());
            s.codex = Some(Box::new(link));
            heard(s, &json!({"type": "userMessage", "content": [{"type": "text", "text": format!("[from lico]\n{}", one.1)}]}));
            over(s, "interrupted");
            let link = codex_mut(&mut s.codex).unwrap();
            assert_eq!(link.commands.to_tell(|| "again".into()).map(|(_, words)| words), Some(two.1), "the one that was not heard");
            steered(link, three.0, three.1.clone());
            assert_eq!(link.commands.to_tell(|| "late".into()).map(|(_, words)| words), Some(three.1), "the turn was over before the program said yes");
        });
    }
}

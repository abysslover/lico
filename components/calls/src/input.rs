//! The input of a session and the answers to its cards (M28-P07e, moved out of `core` so that the kernel names no module that routes a person's words, takes a pasted
//! picture, defers a peer's reply or answers a request of an agent): `send` hands one input to a session at most once per request id, `status` says what became of
//! it, `approval_answer` answers a card on an agent's row. The state they change (`Session`, the request ids, the queue to the program) stays in `session` and `core`.

use serde_json::json;
use std::sync::mpsc;
use std::sync::Arc;

use lico_core::core::{check_generation, find, Reply, Shared};
use lico_core::session::{compacts, obj, InputState, Origin, State};

/// Dispatch an input at most once per `request_id`; `attachment` names a pasted PNG (`pasted::with_cleanup` removes the file).
pub fn send(shared: &Shared, session: &str, generation: Option<i64>, request_id: &str, text: &str, origin: Origin, attachment: Option<&str>) -> Reply {
    let attachments: Vec<String> = attachment.into_iter().map(str::to_string).collect();
    send_with_attachments(shared, session, generation, request_id, text, origin, &attachments)
}

/// As `send` for words of the host, with a command of the program in front of them (`/swarm`, M33-P40): the program gets both, the record holds the words.
pub fn send_led(shared: &Shared, session: &str, request_id: &str, lead: Option<&str>, text: &str) -> Reply {
    dispatch(shared, session, None, request_id, text, Origin::Host, &[], lead)
}

/// Dispatch an input at most once per `request_id` with zero or more pasted PNG attachment names.
pub fn send_with_attachments(shared: &Shared, session: &str, generation: Option<i64>, request_id: &str, text: &str, origin: Origin, attachments: &[String]) -> Reply {
    dispatch(shared, session, generation, request_id, text, origin, attachments, None)
}

#[allow(clippy::too_many_arguments)]
fn dispatch(shared: &Shared, session: &str, generation: Option<i64>, request_id: &str, text: &str, origin: Origin, attachments: &[String], lead: Option<&str>) -> Reply {
    let has_attachment = !attachments.is_empty();
    let llm_buf = if origin == Origin::Person && !has_attachment {
        match lico_core::hooks::route_person_input(shared, &lico_core::hooks::PersonInput { session, generation, request_id, text }) {
            lico_core::hooks::PersonRoute::Handled(reply) => return reply,
            lico_core::hooks::PersonRoute::Augmented(llm_text) => Some(llm_text),
            lico_core::hooks::PersonRoute::Plain => None,
        }
    } else {
        None
    };
    let llm_buf = lico_core::hooks::input_text(shared, session, origin, text, llm_buf); // the answers that wait, once for each session (M27-P02)
    let llm_buf = match origin {
        Origin::PeerReply | Origin::PeerReplySession(_) => Some(format!("{}\n{}", llm_buf.as_deref().unwrap_or(text), crate::transfer_words::ONLY_THE_PERSON)),
        _ => llm_buf,
    };
    let llm_buf = match lead {
        Some(lead) => Some(format!("{lead}\n{}", llm_buf.as_deref().unwrap_or(text))),
        None => llm_buf,
    };
    let send_text = llm_buf.as_deref().unwrap_or(text);
    let found = find(shared, session).ok_or("unknown_session")?;
    let mut s = found.lock().unwrap();
    if !generation.is_some_and(|g| s.went_on_from > 0 && g == s.went_on_from as i64) { check_generation(&s, generation)?; }
    if let Some(state) = s.input_state(request_id) {
        return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": true})));
    }
    if s.going_on && !has_attachment {
        s.wait(request_id, send_text.to_string()); // its program is being changed (M33-P17): handed over as soon as the new one is there
        s.record_input(request_id, text, origin, lico_core::session::now_secs());
        return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": InputState::Accepted.name(), "duplicate": false})));
    }
    if s.state == State::Disconnected { return Err("session_disconnected"); }
    if s.state == State::Exited { return Err("session_exited"); }
    lico_core::hooks::refuse_input(&s)?; // another process drives this conversation: nothing is sent to a second program on it (M25-P30)
    let ran = s.busy;
    if !ran && s.waiting.is_empty() { s.peer_turn.at_rest(); }
    if s.driver.is_some() {
        if attachments.is_empty() {
            if crate::peer_reply::try_defer_peer_reply(&mut s, request_id, send_text, text, origin) {
                let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
                return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false, "held": true})));
            }
            // the person's words reach a turn that runs; those of another session do too, unless that turn already answers a session: each is owed an answer of its own (M31-P07u)
            let joins = !compacts(text) && (origin == Origin::Person || !s.peer_turn.answers_a_session());
            let link = s.driver.as_mut().unwrap();
            if joins { link.join_input(request_id, send_text)?; } else { link.send_input(request_id, send_text)?; }
            s.set_busy(true);
            s.record_input(request_id, text, origin, lico_core::session::now_secs());
            if !joins { s.peer_turn.last_waits(); }
        } else {
            if !s.driver.as_ref().is_some_and(|l| l.takes_images()) {
                return Err("attachment_unsupported");
            }
            let host = crate::port::host();
            let mut pictures = Vec::with_capacity(attachments.len());
            for name in attachments {
                if let Some(pic) = host.pasted_take(shared, Some(name), true)? {
                    pictures.push(pic);
                }
            }
            let shown = host.pasted_echo_many(text, &pictures);
            let images = pictures
                .into_iter()
                .map(|p| lico_driver::InputImage { mime: p.mime.into(), data: p.base64, size: p.size })
                .collect();
            s.driver.as_mut().unwrap().send_input_with_images(request_id, send_text, images)?;
            s.set_busy(true);
            s.record_input(request_id, &shown, origin, lico_core::session::now_secs());
        }
    } else if let Some(program) = lico_core::program::of_link(&s) {
        let (host, takes) = (crate::port::host(), lico_core::program::takes_picture(&s));
        let mut pictures = Vec::with_capacity(attachments.len());
        for name in attachments {
            pictures.extend(host.pasted_take(shared, Some(name), takes)?);
        }
        let shown_buf = takes.then(|| host.pasted_echo_many(text, &pictures));
        let shown = shown_buf.as_deref().unwrap_or(text);
        if pictures.is_empty() && crate::peer_reply::try_defer_peer_reply(&mut s, request_id, send_text, shown, origin) {
            let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
            return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false, "held": true})));
        }
        program.send_input(&mut s, request_id, send_text, pictures)?; // `shown` is `text` unless pictures went with it (only Claude takes one)
        if ran && origin == Origin::Person && !compacts(text) { program.make_way(&mut s); }
        s.record_input(request_id, shown, origin, lico_core::session::now_secs());
    } else {
        if has_attachment {
            return Err("attachment_unsupported");
        }
        if crate::peer_reply::try_defer_peer_reply(&mut s, request_id, send_text, text, origin) {
            let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
            return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false, "held": true})));
        }
        if s.input_tx.is_none() { return Err("session_exited"); }
        let line = format!("I {request_id} {}", lico_util::hex::hex(text.as_bytes()));
        match s.input_tx.as_ref().map(|tx| tx.try_send(line)) {
            Some(Ok(())) => s.record_input(request_id, text, origin, lico_core::session::now_secs()),
            Some(Err(mpsc::TrySendError::Full(_))) => return Err("busy"),
            _ => return Err("session_exited"),
        }
    }
    if ran {
        s.wait(request_id, if has_attachment { format!("{send_text}\n[{} picture(s) sent with this were lost when Lico was started again: ask for them if you need them]", attachments.len()) } else { send_text.to_string() });
    } else if compacts(text) {
        s.compacting = s.busy;
    }
    let comes_back = origin == Origin::Person && s.tab_closed;
    let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
    let reply = obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false}));
    drop(s);
    if comes_back { lico_core::core::open_tab(shared, &found); } // the person wrote into a tab that was dismissed: it is a tab again, the last one (M29-P20)
    if origin == Origin::Person && !has_attachment { lico_core::hooks::input_sent(shared, session, text); } // the listeners of slash commands hear what was sent, with no lock held, and change nothing of it (M25-P28c-3)
    Ok(reply)
}

pub fn status(shared: &Shared, session: &str, request_id: &str) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    let state = s.input_state(request_id).ok_or("unknown_request")?;
    Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name()})))
}

pub fn approval_answer(shared: &Arc<Shared>, session: &str, generation: i64, approval_id: i64, answer: &str, keep: bool) -> Reply {
    if let Some(done) = crate::pending::answer(shared, session, generation, approval_id, answer, keep) { return done; }
    let found = find(shared, session).ok_or("unknown_session")?;
    let mut s = found.lock().unwrap();
    check_generation(&s, Some(generation))?;
    let position = s.approvals.iter().position(|(n, _)| *n == approval_id).ok_or("unknown_approval")?;
    lico_core::hooks::refuse_input(&s)?; // an answer is a word to the program of a conversation that another process drives (M25-P30)
    if let Some(program) = lico_core::program::of_link(&s) {
        program.answer(&mut s, approval_id, answer == "allow")?;
    } else if let Some(link) = s.driver.as_mut() {
        link.answer(approval_id, answer == "allow")?; // a session of a driver kind that asks the person (`agy`)
    } else {
        match s.input_tx.as_ref().map(|tx| tx.try_send(format!("P {approval_id} {answer}"))) {
            Some(Ok(())) => {}
            Some(Err(mpsc::TrySendError::Full(_))) => return Err("busy"),
            _ => return Err("session_exited"),
        }
    }
    s.approvals.remove(position);
    Ok(obj(json!({"session": s.id, "approval_id": approval_id, "state": "answered"})))
}

/// Ends the turn that runs in a session (M31-P07r); the session goes on, and an input that waits is taken up next. `state` is `stopping` when the program was told, `idle` when no turn runs
/// (it may have ended while the person reached for the key: that is no error). The turn is over when the program says so, as every turn is.
pub fn interrupt(shared: &Shared, session: &str, generation: i64) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    let mut s = found.lock().unwrap();
    check_generation(&s, Some(generation))?;
    match s.state {
        State::Disconnected => return Err("session_disconnected"),
        State::Exited => return Err("session_exited"),
        _ => {}
    }
    lico_core::hooks::refuse_input(&s)?; // a turn of another process on this conversation is not ours to end (M25-P30)
    let state = if !s.busy {
        "idle"
    } else {
        if let Some(program) = lico_core::program::of_link(&s) {
            program.interrupt(&mut s)?;
        } else {
            s.driver.as_mut().ok_or("option_unavailable")?.interrupt()?;
        }
        "stopping"
    };
    Ok(obj(json!({"session": s.id, "generation": s.generation, "state": state})))
}

/// Sends the host's notice for a decided or expired pending request to `session`.
pub fn send_pending_notice(shared: &Shared, session: &str, id: i64, words: &str) {
    notice(shared, session, &format!("approval {id}"), words);
}

/// Says something of the host's own to `session`, under a head line that names what it is about.
pub fn notice(shared: &Shared, session: &str, about: &str, words: &str) {
    let text = format!("[from lico | {} | {about}]\n{words}", crate::transfer_words::hhmm_now());
    if let Err(code) = send(shared, session, None, &format!("n-{}", lico_util::random::random_hex(8)), &text, Origin::Host, None) {
        eprintln!("lico-host: notice dropped session={session} about={about} cause={code}");
    }
}

/// Lets go of what waited for a program that is gone.
pub fn drop_waiting(shared: &Shared, session: &str) {
    if let Some(found) = find(shared, session) {
        found.lock().unwrap().drop_waiting();
    }
}

/// Hands a program that was started again what it had not taken up when the one before it ended (M31-P07x): in the order it was written, before anything else is said to it. The record shows those
/// inputs already, so only a line says that they went once more.
pub fn again(shared: &Shared, session: &str) {
    let Some(found) = find(shared, session) else { return };
    let mut s = found.lock().unwrap();
    if s.waiting.is_empty() {
        return;
    }
    let waiting = s.waiting.len();
    s.append(format!("[sent again] {} that waited when the program was started again", if waiting == 1 { "the input".to_string() } else { format!("the {waiting} inputs") }).into_bytes());
    hand_over(&mut s);
}

/// Gives the program what waits for it, in the order it was written.
pub fn hand_over(s: &mut lico_core::session::Session) {
    let waiting = std::mem::take(&mut s.waiting);
    lico_core::flags::mark_dirty();
    for (request_id, text) in waiting {
        let ran = s.busy;
        let sent = match (lico_core::program::of_link(s), s.driver.is_some()) {
            (Some(program), _) => program.send_input(s, &request_id, &text, Vec::new()),
            (None, true) => s.driver.as_mut().map_or(Err("session_disconnected"), |link| link.send_input(&request_id, &text)),
            (None, false) => s.input_tx.as_ref().and_then(|tx| tx.try_send(format!("I {request_id} {}", lico_util::hex::hex(text.as_bytes()))).ok()).ok_or("session_disconnected"),
        };
        match sent {
            Ok(()) => {
                s.set_busy(true);
                s.track_input(&request_id);
                if ran { s.wait(&request_id, text); } else { s.compacting = compacts(&text); }
            }
            Err(code) => s.append(format!("[error] an input that waited could not be sent again ({code}): send it once more if it still matters").into_bytes()),
        }
    }
}

/// Tells a session whose turn was cut because its program was started again (a new version of the host, M31-P07l; memory given back, M31-P07p) that it goes on: the person has to say nothing. A notice of the host, as the decided requests have.
pub fn carry_on(shared: &Shared, session: &str) {
    let text = format!("[from lico | {} | restart]\nLico started your program again while you were working (a new version, or to give its memory back), and your turn was cut. Go on with that work from where it stopped, without waiting for the person: look first at what is already done, and start again a command of yours that ended with the turn. A request that waited for the person's yes was not kept: ask it again if you still need it.", crate::transfer_words::hhmm_now());
    if let Err(code) = send(shared, session, None, &format!("n-{}", lico_util::random::random_hex(8)), &text, Origin::Host, None) {
        eprintln!("lico-host: notice of the restart dropped session={session} cause={code}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{world, ONE};
    use lico_core::session::State;

    #[test]
    fn what_is_written_while_the_program_is_changed_waits_and_goes_to_the_new_one_in_order_also_with_the_earlier_generation() {
        let w = world(&[ONE]);
        w.with(ONE, |s| (s.state, s.going_on, s.went_on_from, s.generation) = (State::Disconnected, true, 1, 2)); // the earlier program has ended and the new one is not there yet
        for (id, text, generation) in [("r1", "first", 1), ("r2", "second", 2)] {
            let said = send(&w.shared, ONE, Some(generation), id, text, Origin::Person, None).unwrap();
            assert_eq!((said["state"].as_str(), said["duplicate"].as_bool()), (Some("accepted"), Some(false)), "{id}");
        }
        assert_eq!(send(&w.shared, ONE, Some(1), "r1", "first", Origin::Person, None).unwrap()["duplicate"], json!(true), "the same request once more");
        assert_eq!(send(&w.shared, ONE, Some(7), "r3", "x", Origin::Person, None).unwrap_err(), "stale_generation", "any other generation is stale as ever");
        assert!(w.delivered(ONE).is_none(), "nothing is given to a program that is not there");
        w.with(ONE, |s| {
            (s.state, s.going_on) = (State::Running, false);
            hand_over(s);
            let record: Vec<String> = { s.window_after(-1).into_iter().map(|(_, bytes)| String::from_utf8_lossy(&bytes).to_string()).collect() };
            assert!(s.busy && record.iter().filter(|l| l.starts_with(">> ")).count() == 2, "each is in the record once: {record:?}");
        });
        assert_eq!((w.delivered(ONE).as_deref(), w.delivered(ONE).as_deref()), (Some("first"), Some("second")));
    }
}

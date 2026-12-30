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

/// Dispatch an input at most once per `request_id` with zero or more pasted PNG attachment names.
pub fn send_with_attachments(shared: &Shared, session: &str, generation: Option<i64>, request_id: &str, text: &str, origin: Origin, attachments: &[String]) -> Reply {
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
    let resolved_images = if origin == Origin::Person {
        crate::port::host().resolve_image_tokens(shared, session, llm_buf.as_deref().unwrap_or(text))
    } else {
        crate::port::ResolvedImages::default()
    };
    let llm_buf = resolved_images.wire_text.or(llm_buf);
    let local_images = resolved_images.local_images;
    let llm_buf = match origin {
        Origin::PeerReply | Origin::PeerReplySession(_) => Some(format!("{}\n{}", llm_buf.as_deref().unwrap_or(text), crate::transfer_words::ONLY_THE_PERSON)),
        _ => llm_buf,
    };
    let send_text = llm_buf.as_deref().unwrap_or(text);
    let found = find(shared, session).ok_or("unknown_session")?;
    let mut s = found.lock().unwrap();
    if s.made_for_it { return Err("unknown_session"); } // nobody was told of it: what is written is for the one that goes on in it
    if !generation.is_some_and(|g| s.went_on_from > 0 && g == s.went_on_from as i64) { check_generation(&s, generation)?; }
    if let Some(state) = s.input_state(request_id) {
        return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": true})));
    }
    if s.closes { return Err("session_disconnected"); } // the person closed it while its program was changed, and that change is coming to its end
    let shortens = s.driver.is_some() && s.emptying.is_some() && s.state == State::Running && !asks(&s);
    if shortens && has_attachment { return Err("busy"); } // (agy is given nothing while its conversation is made short, and a picture that went would go past the words before it, M36-P08)
    if s.going_on {
        if has_attachment { return Err("busy"); } // a picture is given to a program that is there and is kept nowhere for one that is not: the sender still has it, and is told to send it again
        if !s.wait(request_id, send_text.to_string()) { return Err("busy"); } // its program is being changed (M33-P17): handed over as soon as the new one is there
        s.record_input(request_id, text, origin, lico_core::session::now_secs());
        return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": InputState::Accepted.name(), "duplicate": false})));
    }
    if s.state == State::Disconnected { return Err("session_disconnected"); }
    if s.state == State::Exited { return Err("session_exited"); }
    lico_core::hooks::refuse_input(&s)?; // another process drives this conversation: nothing is sent to a second program on it (M25-P30)
    let opened = lico_core::hooks::opening(shared, &s, text).map(|opening| format!("{opening}\n{send_text}")); // (here, and not with the words above: an input that is refused before this takes nothing with it, M36-P02)
    let send_text = opened.as_deref().unwrap_or(send_text);
    let ran = s.busy;
    if !ran && s.waiting.is_empty() { s.peer_turn.at_rest(); }
    let held_back = !has_attachment && holds_back(&s, text);
    let goes_past = if s.driver.is_some() && !held_back && !compacts(text) && (!ran || s.emptying.is_some()) { let with_it = if ran { has(&s) } else { Vec::new() }; s.waiting.iter().filter(|(id, _)| !with_it.contains(id)).count() } else { 0 }; // (an answer to a question goes past what waits, M36-P08)
    let behind_the_answer = !ran && compacts(text) && asks(&s); // (a question is no place for it: its link keeps it until the question was answered, M36-P08)
    if held_back {
        if !s.wait(request_id, send_text.to_string()) { return Err("busy"); }
        s.record_input(request_id, text, origin, lico_core::session::now_secs());
    } else if s.driver.is_some() {
        if attachments.is_empty() && local_images.is_empty() {
            if crate::peer_reply::try_defer_peer_reply(&mut s, request_id, send_text, text, origin) {
                let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
                return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false, "held": true})));
            }
            // the person's words reach a turn that runs; those of another session do too, unless that turn already answers a session: each is owed an answer of its own (M31-P07u)
            let joins = !compacts(text) && (origin == Origin::Person || !s.peer_turn.answers_a_session());
            let link = s.driver.as_mut().unwrap();
            if joins { link.join_input(request_id, send_text)?; } else { link.send_input(request_id, send_text)?; }
            if !behind_the_answer { s.set_busy(true); }
            s.record_input(request_id, text, origin, lico_core::session::now_secs());
            if goes_past > 0 { s.peer_turn.goes_past(goes_past); }
            if !joins { s.peer_turn.last_waits(); }
        } else if attachments.is_empty() {
            let joins = !compacts(text) && (origin == Origin::Person || !s.peer_turn.answers_a_session());
            let link = s.driver.as_mut().unwrap();
            if link.takes_images() {
                link.send_input_with_images(request_id, send_text, local_images)?;
            } else if joins {
                link.join_input(request_id, send_text)?;
            } else {
                link.send_input(request_id, send_text)?;
            }
            if !behind_the_answer { s.set_busy(true); }
            s.record_input(request_id, text, origin, lico_core::session::now_secs());
            if goes_past > 0 { s.peer_turn.goes_past(goes_past); }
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
    if opened.is_some() { lico_core::hooks::opening_went(shared, &mut s, true); }
    if held_back { // (it waits already)
    } else if ran || behind_the_answer || s.emptying.is_some() { // (what the program has while its conversation is emptied may come to the new one, M36-P02)
        s.wait(request_id, if has_attachment { format!("{send_text}\n[{} picture(s) sent with this were lost when Lico was started again: ask for them if you need them]", attachments.len()) } else { send_text.to_string() });
        if let Some(at) = s.waiting.len().checked_sub(goes_past + 1).filter(|_| goes_past > 0) { s.waiting[at..].rotate_right(1); }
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
        let at_it = s.emptying.is_some() && !asks(&s); // (with no turn open agy may still be at the `/compact` it was given, M36-P08)
        if at_it && s.driver.as_mut().is_some_and(|link| link.interrupt().is_ok()) { "stopping" } else { "idle" }
    } else {
        if let Some(program) = lico_core::program::of_link(&s) {
            program.interrupt(&mut s)?;
        } else {
            s.driver.as_mut().ok_or("option_unavailable")?.interrupt()?;
        }
        s.stopping = true;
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
    lico_core::hooks::sends_again(shared, session);
    let Some(found) = find(shared, session) else { return };
    let mut s = found.lock().unwrap();
    if s.waiting.is_empty() {
        return;
    }
    s.keeps_waiting = false;
    let waiting = s.waiting.len();
    s.append(format!("[sent again] {} that waited when the program was started again", if waiting == 1 { "the input".to_string() } else { format!("the {waiting} inputs") }).into_bytes());
    hand_over(&mut s);
}

/// The program was started for the person or for the memory, and not to go on with a turn that was cut: what waited is let go, as it is in the record. What a change of the program left (M36-P01) is no such thing: nobody ended the session, so it is sent.
pub fn started(shared: &Shared, session: &str) {
    let kept = find(shared, session).is_some_and(|found| found.lock().unwrap().keeps_waiting);
    if kept { again(shared, session) } else { drop_waiting(shared, session) }
}

/// The change of the program of `s` is over, whichever way it went: what it holds goes to the program that runs now, and stays for the next start when none does (M36-P01). What the program that stayed has in
/// its own line already is not given to it again (M36-P02).
pub fn changed(s: &mut lico_core::session::Session) {
    (s.going_on, s.made_for_it, s.cut, s.told) = (false, false, false, None);
    if std::mem::take(&mut s.closes) { return s.ends_closed(); }
    if s.state != State::Running { return s.keep_all(); }
    let inputs = s.waiting.len() + unseen(s);
    if inputs == 0 { return; }
    s.peer_turn.goes_over(inputs);
    if !has(s).is_empty() { s.set_busy(true); }
    s.gone_over = !s.waiting.is_empty();
    hand_over(s);
}

/// The same when a turn is open in the program and goes on (agy, M36-P08): what waited goes into it. What another session asked, or answered, stays a turn of its own, behind it.
pub fn changed_in_a_turn(s: &mut lico_core::session::Session) {
    (s.going_on, s.made_for_it, s.cut, s.told) = (false, false, false, None);
    if std::mem::take(&mut s.closes) { return s.ends_closed(); }
    if s.state != State::Running { return s.keep_all(); }
    let (with_it, waiting) = (has(s), std::mem::take(&mut s.waiting));
    let from = s.peer_turn.turns.len().saturating_sub(waiting.len());
    no_answers(s, &waiting);
    for (at, (request_id, text)) in waiting.into_iter().enumerate() {
        if !with_it.contains(&request_id) {
            if let Err(code) = gives(s, from + at, &request_id, &text) {
                s.append(not_sent_again(code));
                continue;
            }
            s.track_input(&request_id);
        }
        s.wait(&request_id, text);
    }
}

/// What waited was written before the program asked something: it is no answer.
fn no_answers(s: &mut lico_core::session::Session, waiting: &[(String, String)]) {
    if asks(s) { s.driver.as_mut().into_iter().for_each(|link| link.no_answers(waiting.iter().map(|(id, _)| id.clone()).collect())); }
}

/// Gives the program of a driver an input that waited and has the turn `at`, as it would have been given when it was written (`send_with_attachments`): the words of the person go into the turn that is open, so that nothing
/// they write later goes past them. A `/compact` is a turn of its own, and so is all that is not the person's while another session is owed an answer: nothing that it wrote goes past what it asked before.
fn gives(s: &mut lico_core::session::Session, at: usize, request_id: &str, text: &str) -> Result<(), &'static str> {
    let person = s.peer_turn.turns.get(at).is_some_and(|turn| turn.person) && crate::continuation::handoff::of_the_person(text); // (the turn of what the person let another session send counts as theirs)
    let alone = compacts(text) || !person && s.peer_turn.answers_a_session();
    let link = s.driver.as_mut().ok_or("session_disconnected")?;
    if alone { link.send_input(request_id, text)? } else { link.join_input(request_id, text)? }
    if let Some(turn) = s.peer_turn.turns.get_mut(at).filter(|_| alone && at > 0) { turn.own = true; } // (the first is the turn that runs)
    Ok(())
}

fn not_sent_again(code: &str) -> Vec<u8> {
    format!("[error] an input that waited could not be sent again ({code}): send it once more if it still matters").into_bytes()
}

/// A turn is over and the session is not being changed: its program gets what was held back for the time after it.
pub fn turn_ended(s: &mut lico_core::session::Session) {
    if s.emptying.is_some() { hand_over(s); }
    crate::peer_reply::flush_deferred(s);
}

/// While it is not known whether the conversation is emptied (M36-P02) an input goes to the program only when it has no other, and a `/compact` not at all: a new conversation has no use for it. agy, whose
/// conversation is made short (M36-P08), gets none but the answer to a question of its own.
fn holds_back(s: &lico_core::session::Session, text: &str) -> bool {
    s.emptying.is_some() && compacts(text) || crate::peer_reply::one_at_a_time(s) && !asks(s)
}

/// Whether agy asked the person something: the next words are the answer.
fn asks(s: &lico_core::session::Session) -> bool {
    s.driver.as_ref().is_some_and(|link| link.stand().asks)
}

fn has(s: &lico_core::session::Session) -> Vec<String> {
    match &s.driver {
        Some(link) => link.has(),
        None => lico_core::program::of_link(s).map_or(Vec::new(), |program| program.has(s)),
    }
}

/// How many inputs the program has in its own line of which nothing waits here: they were sent while it rested.
pub fn unseen(s: &lico_core::session::Session) -> usize {
    has(s).iter().filter(|id| !s.waiting.iter().any(|(known, _)| known == *id)).count()
}

/// Gives the program what waits for it, in the order it was written.
pub fn hand_over(s: &mut lico_core::session::Session) {
    if s.state != State::Running {
        return s.keep_all(); // (nothing is lost by a program that is not there)
    }
    if s.driver.is_some() {
        if s.emptying.is_some() { return; } // (also with a question open: only what is written after it is the answer)
        if s.peer_turn.turns.len() < s.waiting.len() { s.peer_turn.goes_over(s.waiting.len()); } // (a program that was started again: each has a turn)
    }
    let (with_it, waiting) = (has(s), std::mem::take(&mut s.waiting));
    let from = s.peer_turn.turns.len().saturating_sub(waiting.len());
    no_answers(s, &waiting);
    lico_core::flags::mark_dirty();
    for (at, (request_id, text)) in waiting.into_iter().enumerate() {
        if with_it.contains(&request_id) || holds_back(s, &text) {
            s.wait(&request_id, text);
            continue;
        }
        let ran = s.busy;
        let sent = match (lico_core::program::of_link(s), s.driver.is_some()) {
            (Some(program), _) => program.send_input(s, &request_id, &text, Vec::new()),
            (None, true) => gives(s, from + at, &request_id, &text),
            (None, false) => s.input_tx.as_ref().and_then(|tx| tx.try_send(format!("I {request_id} {}", lico_util::hex::hex(text.as_bytes()))).ok()).ok_or("session_disconnected"),
        };
        match sent {
            Ok(()) => {
                s.set_busy(true);
                s.track_input(&request_id);
                s.compacting |= !ran && compacts(&text);
                if ran || s.emptying.is_some() || s.gone_over { s.wait(&request_id, text); }
            }
            Err(code) => s.append(not_sent_again(code)),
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

    #[test]
    fn what_a_change_left_with_no_program_goes_to_the_next_one_and_what_a_closed_session_held_does_not() {
        let w = world(&[ONE]);
        let refused = send_with_attachments(&w.shared, ONE, None, "p1", "look", Origin::Person, &["a".to_string()]);
        assert!(refused.is_err());
        w.with(ONE, |s| (s.state, s.going_on) = (State::Disconnected, true));
        assert_eq!(send_with_attachments(&w.shared, ONE, None, "p2", "look", Origin::Person, &["a".to_string()]).unwrap_err(), "busy", "a picture cannot wait, and that is what is said");
        send(&w.shared, ONE, None, "r1", "first", Origin::Person, None).unwrap();
        w.with(ONE, |s| { changed(s); assert!(!s.going_on && s.keeps_waiting && s.waiting.len() == 1); });
        assert_eq!(send(&w.shared, ONE, None, "r2", "x", Origin::Person, None).unwrap_err(), "session_disconnected");
        w.with(ONE, |s| s.state = State::Running);
        started(&w.shared, ONE);
        assert_eq!(w.delivered(ONE).as_deref(), Some("first"));
        w.with(ONE, |s| { assert!(!s.keeps_waiting); s.wait("r3", "later".into()); });
        started(&w.shared, ONE);
        assert!(w.delivered(ONE).is_none() && w.with(ONE, |s| s.waiting.is_empty()), "it is in the record and is not sent by itself");
    }

    /// While it is not known whether the conversation is emptied the program has one input at most, and no `/compact`: only then nothing can be given to the new one in another order (M36-P02).
    #[test]
    fn while_the_program_is_emptied_it_has_one_input_at_a_time_and_no_compact() {
        let w = world(&[ONE]);
        w.with(ONE, |s| (s.state, s.emptying) = (State::Running, Some(3)));
        for (id, text) in [("r1", "first"), ("r2", "/compact"), ("r3", "second"), ("r4", "third")] {
            assert_eq!(send(&w.shared, ONE, None, id, text, Origin::Person, None).unwrap()["state"], "accepted", "{id}");
            w.with(ONE, |s| s.set_busy(true)); // (the first of them began a turn)
        }
        let waits = |w: &crate::test_support::World| w.with(ONE, |s| s.waiting.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>());
        assert_eq!((w.delivered(ONE).as_deref(), w.delivered(ONE), waits(&w)), (Some("first"), None, ["r1", "r2", "r3", "r4"].map(String::from).to_vec()), "what the program has stays known here too");
        let ends = |id: &str| w.with(ONE, |s| { s.advance_input(id, InputState::Observed); s.set_busy(false); turn_ended(s); });
        ends("r1");
        assert_eq!((w.delivered(ONE).as_deref(), w.delivered(ONE), waits(&w)), (Some("second"), None, ["r2", "r3", "r4"].map(String::from).to_vec()));
        // the sign came: all goes over, and is kept until it is taken up
        w.with(ONE, |s| {
            s.advance_input("r3", InputState::Observed);
            s.set_busy(false);
            (s.emptying, s.going_on) = (None, true);
            s.needs_no_compact();
            changed(s);
            assert!(s.gone_over && !s.going_on && s.waiting.len() == 1, "{:?}", s.waiting);
        });
        assert_eq!((w.delivered(ONE).as_deref(), w.delivered(ONE)), (Some("third"), None));
        assert!(w.with(ONE, |s| { s.advance_input("r4", InputState::Observed); s.waiting.is_empty() && !s.gone_over }));
    }

    /// A program of a driver kind: what it was given, whether that joins the turn, and how it stands.
    struct Program(std::sync::Arc<std::sync::Mutex<(Vec<String>, lico_driver::Stand)>>);

    impl lico_driver::Link for Program {
        fn send_input(&mut self, _: &str, text: &str) -> Result<(), &'static str> {
            self.0.lock().unwrap().0.push(format!("own {text}"));
            Ok(())
        }
        fn join_input(&mut self, _: &str, text: &str) -> Result<(), &'static str> {
            self.0.lock().unwrap().0.push(format!("joins {text}"));
            Ok(())
        }
        fn stand(&self) -> lico_driver::Stand {
            self.0.lock().unwrap().1
        }
        fn stop(&mut self) {}
        fn purge(&mut self) {}
        fn no_answers(&mut self, request_ids: Vec<String>) {
            self.0.lock().unwrap().0.push(format!("no answers {}", request_ids.join(" ")));
        }
        fn interrupt(&mut self) -> Result<(), &'static str> {
            self.0.lock().unwrap().0.push("stops".into());
            Ok(())
        }
        fn takes_images(&self) -> bool {
            true
        }
        fn alive(&self) -> bool {
            true
        }
    }

    /// agy gets nothing while its conversation is made short, but the answer to a question of its own; then what waited goes into the turn that is open, and what another session asked behind it (M36-P08).
    #[test]
    fn while_the_conversation_of_agy_is_made_short_only_the_answer_to_its_question_reaches_it() {
        let w = world(&[ONE]);
        let program = Program(Default::default());
        let (given, asks) = (program.0.clone(), |given: &std::sync::Mutex<(Vec<String>, lico_driver::Stand)>, asks| given.lock().unwrap().1.asks = asks);
        let taken = || std::mem::take(&mut given.lock().unwrap().0);
        w.with(ONE, |s| { (s.state, s.provider, s.emptying) = (State::Running, "agy", Some(3)); s.driver = Some(Box::new(program)); s.set_busy(true); s.peer_turn.on_record_input(true); });
        for (id, text) in [("r1", "first"), ("r2", "/compact")] { send(&w.shared, ONE, None, id, text, Origin::Person, None).unwrap(); }
        w.with(ONE, |s| { s.peer_turn.begin_call("s1", None, 1); });
        send(&w.shared, ONE, None, "r3", "a question", Origin::Session(1), None).unwrap();
        w.with(ONE, |s| hand_over(s));
        assert!(taken().is_empty() && w.with(ONE, |s| s.waiting.len()) == 3);
        asks(&given, true);
        send(&w.shared, ONE, None, "r4", "left", Origin::Person, None).unwrap();
        assert_eq!(taken(), ["joins left"]);
        send(&w.shared, ONE, None, "r5", "/compact", Origin::Person, None).unwrap();
        assert!(taken().is_empty(), "it is no answer");
        asks(&given, false);
        w.with(ONE, |s| { s.advance_input("r4", InputState::Observed); s.peer_turn.merge_steered_turn(); s.emptying = None; s.needs_no_compact(); changed_in_a_turn(s); });
        assert_eq!(taken(), ["joins first", "own a question"]);
        assert!(w.with(ONE, |s| s.busy && s.waiting.len() == 2 && s.peer_turn.turns.len() == 3 && s.peer_turn.turns[2].own), "kept until the program takes them");
        // with nothing under way a question of the program keeps a `/compact` waiting, and the session is not at work for it
        w.with(ONE, |s| { s.waiting.clear(); s.set_busy(false); });
        asks(&given, true);
        send(&w.shared, ONE, None, "r6", "/compact", Origin::Person, None).unwrap();
        assert_eq!((taken(), w.with(ONE, |s| (s.busy, s.compaction()))), (vec!["own /compact".to_string()], (false, Some("waits"))));
    }

    /// What was left for agy while its conversation was made short, or its program was started again, is no answer to a question that it asked, and goes in the order it was written (M36-P08).
    #[test]
    fn what_waited_is_no_answer_to_agy_and_keeps_its_place_and_its_turn() {
        let w = world(&[ONE]);
        let program = Program(Default::default());
        let given = program.0.clone();
        let taken = || std::mem::take(&mut given.lock().unwrap().0);
        w.with(ONE, |s| { (s.state, s.provider, s.emptying) = (State::Running, "agy", Some(3)); s.driver = Some(Box::new(program)); });
        // the person stops agy, which has no turn open and is still at the `/compact`
        assert_eq!((interrupt(&w.shared, ONE, w.with(ONE, |s| s.generation as i64)).unwrap()["state"].as_str(), taken()), (Some("stopping"), vec!["stops".to_string()]));
        // a picture is not taken past the words that come before it, and is one that the sender still has
        assert_eq!(send_with_attachments(&w.shared, ONE, None, "p1", "look", Origin::Person, &["a".to_string()]).unwrap_err(), "busy");
        w.with(ONE, |s| { for (id, text) in [("r1", "first"), ("r2", "/compact"), ("r3", "second")] { s.peer_turn.on_record_input(true); assert!(s.wait(id, text.into())); } });
        given.lock().unwrap().1.asks = true;
        w.with(ONE, |s| { s.set_busy(true); hand_over(s) });
        assert!(taken().is_empty() && w.with(ONE, |s| s.waiting.len()) == 3, "nothing goes until its conversation is short, also with a question open");
        assert_ne!(send_with_attachments(&w.shared, ONE, None, "p2", "look", Origin::Person, &["a".to_string()]).unwrap_err(), "busy", "a picture may be the answer");
        w.with(ONE, |s| { s.emptying = None; changed_in_a_turn(s); });
        assert_eq!(taken(), ["no answers r1 r2 r3", "joins first", "own /compact", "joins second"]);
        // a program that was started again: nothing of the turns before is left
        given.lock().unwrap().1.asks = false;
        w.with(ONE, |s| {
            s.waiting.clear();
            s.set_busy(false);
            s.peer_turn = Default::default();
            for (id, text) in [("r4", "third"), ("r5", "fourth")] { assert!(s.wait(id, text.into())); }
            hand_over(s);
            assert!(s.busy && s.peer_turn.turns.len() == 2, "each has a turn");
        });
        assert_eq!(taken(), ["joins third", "joins fourth"], "in one row: a later word of the person cannot go past them");
        // what another session wrote stays behind what it asked, as it was written; the words of the person go into the turn that runs, as always
        w.with(ONE, |s| {
            s.waiting.clear();
            s.peer_turn = Default::default();
            s.peer_turn.on_record_input(true);
            s.peer_turn.begin_call("other", Some("call-1".into()), 1);
            s.peer_turn.on_record_question();
            for _ in 0..2 { s.peer_turn.on_record_input(true); }
            for (id, text) in [("r6", "asked"), ("r7", "[from session 'other' (s1) | message]\nsent"), ("r8", "third")] { assert!(s.wait(id, text.into())); }
            changed_in_a_turn(s);
        });
        assert_eq!(taken(), ["own asked", "own [from session 'other' (s1) | message]\nsent", "joins third"]);
    }

    #[test]
    fn a_session_that_the_person_closes_during_the_change_takes_nothing_more_and_starts_later_with_nothing() {
        let w = world(&[ONE]);
        w.with(ONE, |s| (s.state, s.going_on) = (State::Disconnected, true));
        send(&w.shared, ONE, None, "r1", "first", Origin::Person, None).unwrap();
        w.with(ONE, |s| s.closes = true);
        assert_eq!(send(&w.shared, ONE, None, "r2", "x", Origin::Person, None).unwrap_err(), "session_disconnected", "nobody is told that it will be read");
        w.with(ONE, |s| { changed(s); assert!(!s.going_on && !s.closes && !s.keeps_waiting && s.state == State::Disconnected); s.state = State::Running; });
        started(&w.shared, ONE);
        assert!(w.delivered(ONE).is_none(), "work that the person ended does not begin again by itself");
    }

    /// The session that a change makes is nobody's before it goes on: found by its number, for its own program, and in no list and no registry. What is written to it is refused, not lost.
    #[test]
    fn a_session_that_is_made_for_another_one_is_told_to_nobody_and_takes_no_input() {
        let w = world(&[ONE]);
        let aside = std::sync::Arc::new(std::sync::Mutex::new(lico_core::session::Session::new("s00000000000a51de".into(), false, &std::env::temp_dir(), 100, 100)));
        { let mut s = aside.lock().unwrap(); (s.state, s.going_on, s.made_for_it) = (State::Running, true, true); }
        lico_core::core::keep_aside(aside.clone());
        assert!(lico_core::core::find(&w.shared, "s00000000000a51de").is_some() && w.shared.sessions.read().unwrap().len() == 1);
        assert_eq!(send(&w.shared, "s00000000000a51de", None, "r1", "x", Origin::Person, None).unwrap_err(), "unknown_session");
        assert!(aside.lock().unwrap().waiting.is_empty());
        lico_core::core::aside_no_more(&aside);
        assert!(lico_core::core::find(&w.shared, "s00000000000a51de").is_none());
    }

    #[test]
    fn resolve_image_tokens_expands_wire_text_while_keeping_transcript_clean() {
        struct CapLink(Arc<std::sync::Mutex<Vec<(String, usize)>>>, bool);
        impl lico_driver::Link for CapLink {
            fn send_input(&mut self, _: &str, text: &str) -> Result<(), &'static str> {
                self.0.lock().unwrap().push((text.to_string(), 0));
                Ok(())
            }
            fn takes_images(&self) -> bool { self.1 }
            fn send_input_with_images(&mut self, _: &str, text: &str, images: Vec<lico_driver::InputImage>) -> Result<(), &'static str> {
                self.0.lock().unwrap().push((text.to_string(), images.len()));
                Ok(())
            }
            fn stop(&mut self) {}
            fn purge(&mut self) {}
        }
        struct ImageHost(bool);
        impl crate::port::CallsHost for ImageHost {
            fn on_approval_needed(&self, _: &Shared, _: &str, _: Option<&str>, _: Option<&str>) {}
            fn rename_session(&self, _: &Shared, _: &str, _: &str) -> Reply { Err("unavailable") }
            fn claude_home(&self, _: &Shared, _: Option<&str>) -> Option<std::path::PathBuf> { None }
            fn pasted_take(&self, _: &Shared, _: Option<&str>, _: bool) -> Result<Option<lico_core::program::Picture>, &'static str> { Ok(None) }
            fn pasted_echo(&self, text: &str, _: Option<&lico_core::program::Picture>) -> String { text.to_string() }
            fn resolve_image_tokens(&self, _: &Shared, _: &str, text: &str) -> crate::port::ResolvedImages {
                let local_images = if self.0 {
                    vec![lico_driver::InputImage { mime: "image/png".into(), data: "AA==".into(), size: 1 }]
                } else {
                    Vec::new()
                };
                crate::port::ResolvedImages {
                    wire_text: Some(text.replace("[image_00000001]", "[image_00000001: /work/p/.lico/images/image_00000001.png]")),
                    local_images,
                }
            }
        }
        let w = world(&[ONE]);
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        w.with(ONE, |s| s.driver = Some(Box::new(CapLink(log.clone(), true))));
        crate::port::with_host(Arc::new(ImageHost(false)), || {
            send(&w.shared, ONE, None, "img-1", "Look at [image_00000001]", Origin::Person, None).unwrap();
        });
        crate::port::with_host(Arc::new(ImageHost(true)), || {
            send(&w.shared, ONE, None, "img-2", "Vision [image_00000001]", Origin::Person, None).unwrap();
        });
        let got = log.lock().unwrap().clone();
        assert_eq!(got, vec![
            ("Look at [image_00000001: /work/p/.lico/images/image_00000001.png]".to_string(), 0),
            ("Vision [image_00000001: /work/p/.lico/images/image_00000001.png]".to_string(), 1),
        ]);
        w.with(ONE, |s| {
            let record: Vec<String> = s.window_after(-1).into_iter().map(|(_, b)| String::from_utf8_lossy(&b).into_owned()).collect();
            assert!(record.iter().any(|l| l == ">> Look at [image_00000001]"), "transcript must keep clean token: {record:?}");
            assert!(record.iter().any(|l| l == ">> Vision [image_00000001]"), "vision transcript must keep clean token: {record:?}");
        });
    }
}

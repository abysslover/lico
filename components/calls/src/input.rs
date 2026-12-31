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
    let llm_buf = if origin.is_human() && !has_attachment {
        match lico_core::hooks::route_person_input(shared, &lico_core::hooks::PersonInput { session, generation, request_id, text }) {
            lico_core::hooks::PersonRoute::Handled(reply) => return reply,
            lico_core::hooks::PersonRoute::Augmented(llm_text) => Some(llm_text),
            lico_core::hooks::PersonRoute::Plain => None,
        }
    } else {
        None
    };
    let llm_buf = lico_core::hooks::input_text(shared, session, origin, text, llm_buf); // the answers that wait, once for each session (M27-P02)
    let resolved_images = if origin.is_human() {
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
            // the person's words reach a turn that runs; host notices owe no peer reply and join too; those of another session do unless that turn already answers a session (M31-P07u, M33-P99)
            let joins = !compacts(text) && (origin.is_human() || origin == Origin::Host || !s.peer_turn.answers_a_session());
            let link = s.driver.as_mut().unwrap();
            if joins { link.join_input(request_id, send_text)?; } else { link.send_input(request_id, send_text)?; }
            if !behind_the_answer { s.set_busy(true); }
            s.record_input(request_id, text, origin, lico_core::session::now_secs());
            if goes_past > 0 { s.peer_turn.goes_past(goes_past); }
            if !joins { s.peer_turn.last_waits(); }
        } else if attachments.is_empty() {
            let joins = !compacts(text) && (origin.is_human() || origin == Origin::Host || !s.peer_turn.answers_a_session());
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
        if ran && origin.is_human() && !compacts(text) { program.make_way(&mut s); }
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
    let comes_back = origin.is_human() && s.tab_closed;
    let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
    let reply = obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false}));
    drop(s);
    if comes_back { lico_core::core::open_tab(shared, &found); } // the person wrote into a tab that was dismissed: it is a tab again, the last one (M29-P20)
    if origin.is_human() && !has_attachment { lico_core::hooks::input_sent(shared, session, text); } // the listeners of slash commands hear what was sent, with no lock held, and change nothing of it (M25-P28c-3)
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
    let host_notice = text.starts_with("[from lico |");
    let alone = compacts(text) || !(person || host_notice) && s.peer_turn.answers_a_session();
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
#[path = "../../../tests/components/calls/unit/input__tests.rs"]
mod tests;

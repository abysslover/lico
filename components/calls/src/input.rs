//! The input of a session and the answers to its cards (M28-P07e, moved out of `core` so that the kernel names no module that routes a person's words, takes a pasted
//! picture, defers a peer's reply or answers a request of an agent): `send` hands one input to a session at most once per request id, `status` says what became of
//! it, `approval_answer` answers a card on an agent's row. The state they change (`Session`, the request ids, the queue to the program) stays in `session` and `core`.

use serde_json::json;
use std::sync::mpsc;
use std::sync::Arc;

use lico_core::core::{check_generation, find, Reply, Shared};
use lico_core::session::{obj, InputState, Origin, State};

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
    let send_text = llm_buf.as_deref().unwrap_or(text);
    let found = find(shared, session).ok_or("unknown_session")?;
    let mut s = found.lock().unwrap();
    check_generation(&s, generation)?;
    if let Some(state) = s.input_state(request_id) {
        return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": true})));
    }
    if s.state == State::Disconnected { return Err("session_disconnected"); }
    if s.state == State::Exited { return Err("session_exited"); }
    lico_core::hooks::refuse_input(&s)?; // another process drives this conversation: nothing is sent to a second program on it (M25-P30)
    if s.driver.is_some() {
        if attachments.is_empty() {
            if crate::peer_reply::try_defer_peer_reply(&mut s, request_id, send_text, text, origin) {
                let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
                return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false})));
            }
            s.driver.as_mut().unwrap().send_input(request_id, send_text)?;
            s.set_busy(true);
            s.record_input(request_id, text, origin, lico_core::session::now_secs());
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
        if attachments.len() > 1 {
            return Err("attachment_unsupported");
        }
        let attachment = attachments.first().map(String::as_str);
        let picture = crate::port::host().pasted_take(shared, attachment, lico_core::program::takes_picture(&s))?;
        let shown_buf = lico_core::program::takes_picture(&s).then(|| crate::port::host().pasted_echo(text, picture.as_ref()));
        let shown = shown_buf.as_deref().unwrap_or(text);
        if picture.is_none() && crate::peer_reply::try_defer_peer_reply(&mut s, request_id, send_text, shown, origin) {
            let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
            return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false})));
        }
        program.send_input(&mut s, request_id, send_text, picture)?; // `shown` is `text` unless a picture went with it (only Claude takes one)
        s.record_input(request_id, shown, origin, lico_core::session::now_secs());
    } else {
        if has_attachment {
            return Err("attachment_unsupported");
        }
        if crate::peer_reply::try_defer_peer_reply(&mut s, request_id, send_text, text, origin) {
            let state = s.input_state(request_id).unwrap_or(InputState::Accepted);
            return Ok(obj(json!({"session": s.id, "request_id": request_id, "state": state.name(), "duplicate": false})));
        }
        if s.input_tx.is_none() { return Err("session_exited"); }
        let line = format!("I {request_id} {}", lico_util::hex::hex(text.as_bytes()));
        match s.input_tx.as_ref().map(|tx| tx.try_send(line)) {
            Some(Ok(())) => s.record_input(request_id, text, origin, lico_core::session::now_secs()),
            Some(Err(mpsc::TrySendError::Full(_))) => return Err("busy"),
            _ => return Err("session_exited"),
        }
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

/// Sends the host's notice for a decided or expired pending request to `session`.
pub fn send_pending_notice(shared: &Shared, session: &str, id: i64, words: &str) {
    let text = format!("[from lico | {} | approval {id}]\n{words}", crate::transfer_words::hhmm_now());
    if let Err(code) = send(shared, session, None, &format!("n-{}", lico_util::random::random_hex(8)), &text, Origin::Host, None) {
        eprintln!("lico-host: notice dropped session={session} approval={id} cause={code}");
    }
}

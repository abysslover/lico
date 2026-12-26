//! The calls of an agent that act, on the tool connection: `send` (S03b, with the person's approval from S04); `create` (S04c) is in `create` and `history` (S07) in `history`. The caller is the
//! session of the token and nobody else (no argument names it). The limits of AC-04 are kept here, in memory and nowhere else: calls per minute of one session, and (in
//! `transfer`) the depth. What the agent asks for does not happen at the call: the call leaves a card on the agent's row (`pending`) and happens when the person says yes.

use serde_json::{Map, Value};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::json;

use lico_host_guard::call_limits::{card_line, counted, refusal, takes_part, window, Window, MAX_HOPS};
use lico_core::core::{self, Shared};
use lico_core::hooks::{AfterPeerDeliver, ExplicitPeerReply, PeerDeliver};
use lico_text::leads;
use lico_core::peer_turn::PeerDone;
use crate::pending::{self, Asked, Request};
use lico_core::session::obj;
use crate::transfer::{self, By};

pub use crate::peer_reply::flush_deferred;
#[cfg(any(test, feature = "testing"))]
pub use crate::peer_reply::try_defer_peer_reply;

const LABEL_CHARS: usize = 60;

/// The tool `send`: the text of `arguments` to the session `to`, from the session that holds the token. The text is not sent at the call, unless the person has
/// allowed this session to send to that one for as long as it lives (`keep`): the call asks the person and says so.
pub fn send(shared: &Shared, caller: &str, arguments: &Map<String, Value>) -> Result<String, String> {
    pending::sweep(shared, caller);
    send_with(shared, caller, arguments, window(), Instant::now(), pending::held_text())
}

pub fn send_with(shared: &Shared, caller: &str, arguments: &Map<String, Value>, window: &Mutex<Window>, now: Instant, held: &Arc<AtomicUsize>) -> Result<String, String> {
    counted(window, caller, now)?;
    let raw_to = arguments.get("to").and_then(Value::as_str).filter(|to| !to.is_empty() && to.chars().count() <= 64);
    let text = arguments.get("text").and_then(Value::as_str).filter(|text| !text.is_empty());
    let (Some(raw_to), Some(text)) = (raw_to, text) else { return Err(refusal(shared, caller, "bad_request")) };
    // the text is cleaned here, once: the card, the pages of it, the window, the command, the record and the receiver all get this string
    let cleaned = leads::agent_text(text);
    let (stripped_done, marked_done) = crate::call_room::strip_call_done(cleaned.text.as_str());
    let text = if marked_done && !stripped_done.is_empty() && !lico_core::wire::shows_nothing(&stripped_done) {
        stripped_done.as_str()
    } else {
        cleaned.text.as_str()
    };
    let removed = cleaned.removed;
    if text.is_empty() || lico_core::wire::shows_nothing(text) {
        return Err(refusal(shared, caller, "bad_request"));
    }
    let to_owned = crate::mention::resolve_agent_target(shared, caller, raw_to).map_err(|code| refusal(shared, caller, code))?;
    let to = to_owned.as_str();
    if to == caller {
        return Err("bad_request: a session cannot send to itself".into());
    }
    // the tool connection is for provider sessions (Claude and Codex): an agent does not send to synthetic non-provider sessions
    if core::find(shared, to).is_some_and(|found| {
        let s = found.lock().unwrap();
        !s.purged && !takes_part(s.provider)
    }) {
        return Err("not_allowed: agents send to provider sessions only; that session is not one".into());
    }
    // what is already known to be refused is refused now, so that the person is not asked for a send that could not happen
    let label = receiver_label(shared, caller, to).map_err(|code| refusal(shared, caller, code))?;
    let burst_step = crate::call_room::check_or_advance_burst(shared, caller, to)?;
    let burst_allowed = burst_step.as_ref().is_some_and(|(cid, _)| crate::call_room::is_owner_authorized(shared, cid));
    if pending::may(shared, caller, "send", to) || peer_reply_authorized(shared, caller, to) || burst_allowed {
        AUTHORIZED_SEND.with(|c| c.set(true));
        BURST_ROUND.with(|c| c.set(burst_step.as_ref().map_or(0, |(_, r)| *r)));
        CALL_DONE_FLAG.with(|c| c.set(marked_done));
        let sent_res = transfer::send(shared, Some(caller), to, "text", text, By::Session);
        AUTHORIZED_SEND.with(|c| c.set(false));
        BURST_ROUND.with(|c| c.set(0));
        CALL_DONE_FLAG.with(|c| c.set(false));
        return match sent_res {
            Ok(done) => Ok(json!({"sent": true, "to": to, "delivery": done["delivery"], "size": done["size"], "receiver": done["receiver"]}).to_string()),
            Err(code) => Err(refusal(shared, caller, code)),
        };
    }
    let (card, who) = (send_card(&label, to, text, removed), format!("session '{label}' ({})", transfer::id7(to)));
    let asked = pending::ask(shared, caller, &Request { tool: "send", target: to, who: &who, card: &card, text }, pending::now(), held)?;
    let (id, again) = match asked {
        Asked::New(id) => (id, false),
        Asked::Again(id) => (id, true),
    };
    let mut reply = json!({
        "status": "pending", "approval_id": id,
        "message": format!("Nothing was sent yet. The person has been asked to approve this send to {who}. Lico will tell you here when they decide; you can end your turn. A restart of Lico drops the request."),
    });
    if again {
        reply["already_pending"] = json!(true);
    }
    Ok(reply.to_string())
}

/// Whether `to` can take a send from `caller` at all, and what it is called: the answers `transfer::send` would give at the question, so that they come at the call.
fn receiver_label(shared: &Shared, caller: &str, to: &str) -> Result<String, &'static str> {
    if core::find(shared, caller).map_or(0, |found| found.lock().unwrap().incoming_hops) + 1 > MAX_HOPS {
        return Err("chain_depth");
    }
    let found = core::find(shared, to).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    match s.state {
        _ if s.purged => return Err("unknown_session"),
        lico_core::session::State::Disconnected => return Err("session_disconnected"),
        lico_core::session::State::Exited => return Err("session_exited"),
        lico_core::session::State::Running => {}
    }
    Ok(transfer::session_label(&s).chars().take(LABEL_CHARS).collect())
}

/// The line on the card of a send: to whom, how much, and the start of the text, in one line of at most `CARD_CHARS`.
fn send_card(label: &str, to: &str, text: &str, removed: usize) -> String {
    card_line(&format!("send to '{label}' ({})", transfer::id7(to)), text, removed)
}

thread_local! {
    static AUTHORIZED_SEND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static BURST_ROUND: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static CALL_DONE_FLAG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn peer_reply_authorized(shared: &Shared, caller: &str, to: &str) -> bool {
    let (answering, call_id) = core::find(shared, caller).map_or((false, None), |f| {
        let s = f.lock().unwrap();
        (s.busy && s.peer_turn.is_answering(to), s.peer_turn.call_id_with(to))
    });
    let call_ok = call_id.as_deref().is_some_and(|cid| crate::call_room::is_owner_authorized(shared, cid));
    answering && (call_ok || pending::may(shared, to, "send", caller))
}

pub fn before_peer_deliver(shared: &Shared, deliver: &PeerDeliver<'_>) -> Option<(Option<String>, u32)> {
    if !deliver.by_session { return None; }
    let caller_id = deliver.from?;
    let to = deliver.to;
    let authorized = AUTHORIZED_SEND.with(|c| c.get());
    let reply_meta = core::find(shared, caller_id).and_then(|found| found.lock().unwrap().peer_turn.note_outbound_to(to));
    if reply_meta.is_none() && !lico_core::flags::is_create_prompt() {
        let round = BURST_ROUND.with(|c| c.get());
        let cid_opt = crate::call_room::peek_pair_call_id(shared, caller_id, to);
        if let Some(found) = core::find(shared, to) {
            let mut s = found.lock().unwrap();
            if takes_part(s.provider) {
                s.peer_turn.begin_call(caller_id, cid_opt, round.max(1));
            }
        }
    }
    authorized.then_some(reply_meta).flatten()
}

pub fn format_explicit_peer_reply(shared: &Shared, reply: &ExplicitPeerReply<'_>) -> String {
    let (sender_id, sender_label, to, call_id_opt, call_round, hhmm, text) = (reply.sender_id, reply.sender_label, reply.to, reply.call_id, reply.call_round, reply.hhmm, reply.text);
    let (_, flag_done) = (BURST_ROUND.with(|c| c.replace(0)), CALL_DONE_FLAG.with(|c| c.replace(false)));
    let (stripped, extra_done) = crate::call_room::strip_call_done(text);
    let marked_done = flag_done || extra_done;
    let trimmed = stripped.trim();
    let clean_text = if trimmed.is_empty() || lico_core::wire::shows_nothing(trimmed) { text } else { trimmed };
    let both_providers = [sender_id, to]
        .into_iter()
        .all(|id| core::find(shared, id).is_some_and(|f| takes_part(f.lock().unwrap().provider)));
    let call_meta = both_providers.then(|| {
        crate::call_room::record_peer_reply(shared, call_id_opt, to, sender_id, sender_label, call_round.max(1), clean_text, marked_done)
    }).flatten();
    if let Some((_, ref cid, r, _)) = call_meta {
        if let Some(found_to) = core::find(shared, to) {
            let eff_r = if marked_done { crate::call_room::MAX_CALL_ROUNDS } else { r };
            found_to.lock().unwrap().peer_turn.next_reply_slot = Some((sender_id.to_string(), cid.clone(), eff_r));
        }
    }
    let call_suffix = match &call_meta {
        Some((_, cid, r, _)) => format!(" | call {} round {r}/{}", crate::call_room::call_id7(cid), crate::call_room::MAX_CALL_ROUNDS),
        None => String::new(),
    };
    let head = format!("[peer reply from '{}' ({}) | {} | {}{}]", sender_label, transfer::id7(sender_id), hhmm, lico_util::size::size_text(clean_text.len()), call_suffix);
    format!("{head}\n{}", transfer::defused(clean_text))
}

pub fn after_peer_deliver(shared: &Shared, outcome: &AfterPeerDeliver<'_>) {
    let (from, to, text, by_session, ok, explicit_recorded, input_ok) = (outcome.from, outcome.to, outcome.text, outcome.by_session, outcome.ok, outcome.explicit_recorded, outcome.input_ok);
    if explicit_recorded {
        if !input_ok {
            if let Some(found_to) = core::find(shared, to) {
                found_to.lock().unwrap().peer_turn.next_reply_slot = None;
            }
        }
        return;
    }
    let (round, marked_done) = (BURST_ROUND.with(|c| c.replace(0)), CALL_DONE_FLAG.with(|c| c.replace(false)));
    if lico_core::flags::is_create_prompt() {
        return;
    }
    if !ok && by_session {
        if let (Some(caller_id), Some(found)) = (from, core::find(shared, to)) {
            found.lock().unwrap().peer_turn.rollback_failed_send(caller_id);
        }
        return;
    }
    if ok && by_session {
        if let Some(sender) = from {
            let both_providers = [sender, to].into_iter().all(|id| {
                core::find(shared, id).is_some_and(|f| takes_part(f.lock().unwrap().provider))
            });
            if both_providers {
                if let Some((cid, r)) = crate::call_room::record_session_transfer(shared, sender, to, text, round, marked_done) {
                    if let Some(found_to) = core::find(shared, to) {
                        found_to.lock().unwrap().peer_turn.attach_call(sender, cid, r);
                    }
                }
            }
        }
    }
}

/// Scan an assistant's completed turn output (outside fenced code blocks) for column-0 `@ExactSessionName <msg>`
/// paragraphs and dispatch them via `calls::send` when `mcp__lico__send` was not already invoked in that turn.
pub fn dispatch_assistant_mentions(shared: &Shared, from_id: &str, exclude_peer: Option<&str>, assistant_text: &str) {
    if !assistant_text.contains('@') {
        return;
    }
    let is_provider = core::find(shared, from_id).is_some_and(|f| takes_part(f.lock().unwrap().provider));
    if !is_provider {
        return;
    }
    let mut in_fence = false;
    let mut dispatches: Vec<(String, String, String)> = Vec::new();
    let lines: Vec<&str> = assistant_text.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            i += 1;
            continue;
        }
        if !in_fence && !line.starts_with(char::is_whitespace) && line.starts_with('@') {
            if let Some((tok, rest)) = crate::mention::consume_at_token(line) {
                let valid_sep = rest.starts_with(char::is_whitespace) || rest.starts_with(':') || rest.starts_with(',');
                if valid_sep {
                    if let Some((tid, tname)) = crate::mention::resolve_explicit_named_peer(shared, from_id, tok) {
                        if exclude_peer != Some(tid.as_str()) && !dispatches.iter().any(|(id, _, _)| id == &tid) {
                            let first_msg = rest.trim_start_matches([':', ',']).trim();
                            let mut para = Vec::new();
                            if !first_msg.is_empty() {
                                para.push(first_msg);
                            }
                            let mut j = i + 1;
                            while j < lines.len() {
                                let nl = lines[j];
                                let nt = nl.trim();
                                if nt.is_empty() || nt.starts_with("```") || nt.starts_with("~~~") || (!nl.starts_with(char::is_whitespace) && nl.starts_with('@')) {
                                    break;
                                }
                                para.push(nl);
                                j += 1;
                            }
                            let body = para.join("\n").trim().to_string();
                            if !body.is_empty() && dispatches.len() < 4 {
                                dispatches.push((tid, tname, body));
                            }
                            i = j;
                            continue;
                        }
                    }
                }
            }
        }
        i += 1;
    }
    for (tid, tname, body) in dispatches {
        let args = obj(json!({"to": tid, "text": body}));
        if let Ok(ans) = send(shared, from_id, &args) {
            if ans.contains("\"sent\":true") {
                if let Some(cid) = crate::call_room::peek_pair_call_id(shared, from_id, &tid) {
                    let from_lbl = core::find(shared, from_id)
                        .map(|f| transfer::session_label(&f.lock().unwrap()))
                        .unwrap_or_else(|| transfer::id7(from_id).to_string());
                    let title = format!("{from_lbl} / {tname}");
                    crate::call_room::append_call_summary_card(
                        shared,
                        from_id,
                        &title,
                        &cid,
                        &format!("@{tname} ({})", transfer::id7(&tid)),
                    );
                }
            }
        }
    }
}

pub fn deliver_peer_reply(shared: &Shared, done: Option<PeerDone>) {
    let Some(done) = done else { return };
    let (caller_id, from_id, from_label, call_id, round, reply_text, explicit_sent, settled, assistant_text, also) = match done {
        PeerDone::AssistantTurn { from_id, assistant_text, settled } => {
            settled.iter().for_each(|cid| crate::call_room::settle_call_idle(shared, cid));
            dispatch_assistant_mentions(shared, &from_id, None, &assistant_text);
            return;
        }
        PeerDone::Reply { caller_id, from_id, from_label, call_id, round, reply_text, explicit_sent, settled, assistant_text, also } => {
            (caller_id, from_id, from_label, call_id, round, reply_text, explicit_sent, settled, assistant_text, also)
        }
    };
    settled.iter().for_each(|cid| crate::call_room::settle_call_idle(shared, cid));
    for ((caller_id, call_id, round), reply_text) in also {
        let (from_id, from_label) = (from_id.clone(), from_label.clone());
        deliver_peer_reply(shared, Some(PeerDone::Reply { caller_id, from_id, from_label, call_id, round, reply_text, explicit_sent: false, settled: Vec::new(), assistant_text: String::new(), also: Vec::new() }));
    }
    if !assistant_text.is_empty() {
        dispatch_assistant_mentions(shared, &from_id, Some(&caller_id), &assistant_text);
    }
    if explicit_sent || reply_text.trim().is_empty() { return; }
    let cleaned = leads::agent_text(&reply_text).text;
    if cleaned.trim().is_empty() || lico_core::wire::shows_nothing(&cleaned) { return; }
    let (stripped, marked_done) = crate::call_room::strip_call_done(&cleaned);
    let trimmed = stripped.trim();
    if marked_done && (trimmed.is_empty() || lico_core::wire::shows_nothing(trimmed)) {
        if let Some(cid) = call_id.as_deref() { crate::call_room::settle_call_idle(shared, cid); }
        return;
    }
    let display_clean = if trimmed.is_empty() || lico_core::wire::shows_nothing(trimmed) { cleaned } else { trimmed.to_string() };
    let call_meta = crate::call_room::record_peer_reply(shared, call_id.as_deref(), &caller_id, &from_id, &from_label, round, &display_clean, marked_done);
    if caller_id.is_empty() || caller_id == "owner" || call_meta.as_ref().is_some_and(|m| m.3) { return; }
    if let Some((_, ref cid, r, _)) = call_meta {
        if let Some(found_caller) = core::find(shared, &caller_id) {
            let eff_r = if marked_done { crate::call_room::MAX_CALL_ROUNDS } else { r };
            found_caller.lock().unwrap().peer_turn.next_reply_slot = Some((from_id.clone(), cid.clone(), eff_r));
        }
    }
    let body = lico_text::clip(&transfer::defused(&display_clean), 56 * 1024);
    let call_suffix = match &call_meta {
        Some((_, cid, r, _)) => format!(" | call {} round {r}/{}", crate::call_room::call_id7(cid), crate::call_room::MAX_CALL_ROUNDS),
        None => String::new(),
    };
    let head = format!("[peer reply from '{}' ({}) | {} | {}{}]", from_label, transfer::id7(&from_id), transfer::hhmm_now(), lico_util::size::size_text(display_clean.len()), call_suffix);
    let payload = format!("{head}\n{body}");
    let req_id = format!("pr-{}", lico_util::random::random_hex(8));
    if crate::input::send(shared, &caller_id, None, &req_id, &payload, lico_core::session::Origin::PeerReply, None).is_err() {
        if let Some(found_caller) = core::find(shared, &caller_id) { found_caller.lock().unwrap().peer_turn.next_reply_slot = None; }
    }
}

/// What the person's yes does for a `send` request of `caller`. Err: the refusal the host gives now, in the words the model reads.
pub fn perform_send(shared: &Shared, caller: &str, target: &str, who: &str, text: &str) -> Result<String, String> {
    match transfer::send(shared, Some(caller), target, "text", text, By::Session) {
        Ok(done) => Ok(format!(
            "{} delivered to {who} ({}); the receiver was {} (its `[peer reply from ...]` will arrive in a separate turn once it finishes; acknowledge delivery briefly without assuming the reply was missed)",
            lico_util::size::size_text(text.len()),
            done["delivery"].as_str().unwrap_or("inline"),
            done["receiver"].as_str().unwrap_or("idle")
        )),
        Err(code) => Err(refusal(shared, caller, code)),
    }
}

#[cfg(test)]
pub mod tests;

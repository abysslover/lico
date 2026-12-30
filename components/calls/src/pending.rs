//! What an agent asks for that the person must allow first (S04): the request waits in the host's memory, a card on the agent's own row shows it, and it happens
//! when the person answers that card. Nothing here is stored on disk: a restart of Lico drops the requests, and the agent's next call asks again.
//!
//! The state is kept per session, in the `Session` of the agent that asked, so that no lock but that session's is held while the request is read or changed. What the
//! decision does (send the text, make a session) is done after every lock is dropped, by `calls::perform`; the agent is told what became of its request by a
//! notice from the host (`Origin::Host`), once per decision.

use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use lico_core::core::{self, Reply, Shared};
use lico_core::pending_state::{Held, Record, EXPIRY};
use lico_core::session::{now_secs, obj, Session, State, MAX_APPROVALS};

/// Requests of one session that wait for the person at the same time.
pub const PER_SESSION: usize = 8;
/// Bytes of request text that wait for the person, over all sessions.
pub const TOTAL_TEXT: usize = 1 << 20;
pub const MAX_KEPT: usize = 8;

/// The bytes of text held for decisions, over the whole host.
pub fn held_text() -> &'static Arc<AtomicUsize> {
    static HELD: OnceLock<Arc<AtomicUsize>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

pub fn now() -> u64 {
    now_secs()
}

/// What an agent asks for.
pub struct Request<'a> {
    pub tool: &'static str,
    pub target: &'a str,
    pub who: &'a str,  // the target as the person is shown it, e.g. `session 'reader' (s111111)`; for a creation, what it would make
    pub card: &'a str, // the line on the card
    pub text: &'a str,
}

#[derive(Debug, PartialEq)]
pub enum Asked {
    New(i64),
    Again(i64),
}

/// Whether the person has allowed `caller` this tool towards this target for as long as the session lives.
pub fn kept(shared: &Shared, caller: &str, tool: &str, target: &str) -> bool {
    core::find(shared, caller).is_some_and(|found| found.lock().unwrap().pending.keeps.iter().any(|(kept, to)| *kept == tool && to == target))
}

/// Whether `caller` may use `send` or `history` towards this target now with no card: the person's standing word in the settings (M31-P07j), or their yes for this session. Only the second makes a Call
/// Room theirs (`call_room` asks `kept`), so switching the setting off has every session ask again.
pub fn may(shared: &Shared, caller: &str, tool: &str, target: &str) -> bool {
    unasked(shared) || kept(shared, caller, tool, target)
}

/// Whether what an agent asks for is done with no question to the person: their standing word in the settings, on unless they switched it off (M31-P07x, the owner's words of 2026-12-26: only a
/// decision of the Dashboard is theirs to see). The control of the person's own screen is no part of it: that always asks.
pub fn unasked(shared: &Shared) -> bool {
    crate::port::host().talk_allowed(shared)
}

/// Put a request on the row of `caller`: a card the person can answer, and the text kept until they do. An identical request that already waits is that one.
/// Err: the refusal, in the words the model reads.
pub fn ask(shared: &Shared, caller: &str, request: &Request, now: u64, held: &Arc<AtomicUsize>) -> Result<Asked, String> {
    let found = core::find(shared, caller).ok_or("session_exited: this session has ended")?;
    let mut s = found.lock().unwrap();
    if s.purged || s.state != State::Running {
        return Err("session_exited: this session has ended".into());
    }
    if let Some(same) = s.pending.records.iter().find(|r| r.tool == request.tool && r.target == request.target && r.text == request.text) {
        return Ok(Asked::Again(same.id));
    }
    if s.pending.records.len() >= PER_SESSION {
        return Err(format!("send_limit: {PER_SESSION} requests of yours already wait for the person; wait until they have decided, or tell them"));
    }
    if s.approvals.len() >= MAX_APPROVALS {
        return Err("send_limit: too many questions wait for the person on this session; try again after they have answered".into());
    }
    let bytes = request.text.len();
    if held.fetch_add(bytes, Ordering::Relaxed) + bytes > TOTAL_TEXT {
        held.fetch_sub(bytes, Ordering::Relaxed);
        return Err("send_limit: too much text already waits for the person (1 MiB over all sessions); try again after they have decided".into());
    }
    let held = Held { total: held.clone(), bytes };
    s.approval_counter += 1;
    let id = s.approval_counter;
    s.add_card(id, request.tool, request.card);
    s.pending.records.push(Record { id, tool: request.tool, target: request.target.to_string(), who: request.who.to_string(), text: request.text.to_string(), expires: now + EXPIRY, _held: held });
    let notify_meta = (s.id.clone(), s.settings.name.clone(), s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone()));
    drop(s);
    eprintln!("{}", log_line(caller, request.tool, id, "asked", bytes));
    crate::port::host().on_approval_needed(shared, &notify_meta.0, notify_meta.1.as_deref(), notify_meta.2.as_deref());
    Ok(Asked::New(id))
}

/// The person's answer to a card. None: the card is not one of these requests (the program's own approvals go the other way).
pub fn answer(shared: &Arc<Shared>, session: &str, generation: i64, id: i64, answer: &str, keep: bool) -> Option<Reply> {
    answer_at(shared, session, generation, id, answer, keep, now())
}

fn answer_at(shared: &Arc<Shared>, session: &str, generation: i64, id: i64, answer: &str, keep: bool, now: u64) -> Option<Reply> {
    let found = core::find(shared, session)?;
    let (record, expired) = {
        let mut s = found.lock().unwrap();
        let Some(position) = s.pending.records.iter().position(|r| r.id == id) else {
            return (keep && s.approvals.iter().any(|(n, _)| *n == id)).then_some(Err("bad_request")); // only an agent's request can be remembered, not the program's own question
        };
        if let Err(code) = core::check_generation(&s, Some(generation)) {
            return Some(Err(code));
        }
        let expired = s.pending.records[position].expires <= now;
        if !expired {
            if s.stands() == State::Disconnected {
                return Some(Err("session_disconnected")); // the word could not reach it; the request waits for it to come back
            }
            if keep && (answer != "allow" || !matches!(s.pending.records[position].tool, "send" | "history")) {
                return Some(Err("bad_request")); // only a yes can be remembered, and only for a send or a history: a session is made once for each yes
            }
        }
        let record = s.pending.records.remove(position);
        s.approvals.retain(|(n, _)| *n != id);
        if keep && !expired {
            let allowed = (record.tool, record.target.clone());
            if !s.pending.keeps.contains(&allowed) {
                if s.pending.keeps.len() >= MAX_KEPT {
                    s.pending.keeps.remove(0);
                }
                s.pending.keeps.push(allowed);
            }
        }
        (record, expired)
    };
    // every lock is dropped: what the yes does takes the locks of the sessions it touches, one at a time
    if expired {
        eprintln!("{}", log_line(session, record.tool, id, "expired", record.text.len()));
        notify(shared, session, id, &record.expired_words());
        return Some(Err("expired"));
    }
    let (outcome, reason, words) = if answer != "allow" {
        ("declined", None, record.declined_words())
    } else {
        match lico_core::hooks::perform(shared, &lico_core::hooks::PerformRequest { caller: session, id, tool: record.tool, target: &record.target, who: &record.who, text: &record.text })
            .unwrap_or_else(|| Err(lico_host_guard::call_limits::refusal("refused")))
        {
            Ok(done) if lico_core::pending_state::starts_later(record.tool) => ("done", None, format!("approved: {done}")), // a yes that allows or starts, not a thing already done
            Ok(done) => ("done", None, format!("approved and done: {done}")),
            Err(refused) => ("not_done", refused.split(": ").next().map(str::to_string), format!("not done: {refused}")),
        }
    };
    eprintln!("{}", log_line(session, record.tool, id, outcome, record.text.len()));
    notify(shared, session, id, &words);
    let mut reply = obj(json!({"session": session, "approval_id": id, "state": "answered", "outcome": outcome}));
    if let Some(reason) = reason {
        reply.insert("reason".into(), json!(reason));
    }
    Some(Ok(reply))
}

/// The longest page of a request's text that one `approval.text` returns, in bytes.
pub const PAGE: usize = 16 * 1024;

/// One page of the text that waits behind a request, for the person who has to decide on it.
/// A page is cut on a character boundary (so `limit` of 4 always holds one character) and `next` is where the following page starts, null at the end.
pub fn text_page(shared: &Shared, session: &str, generation: i64, id: i64, offset: usize, limit: usize) -> Reply {
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    core::check_generation(&s, Some(generation))?;
    let record = s.pending.records.iter().find(|r| r.id == id).ok_or("unknown_approval")?;
    if record.expires <= now() {
        return Err("expired");
    }
    let (text, total) = (&record.text, record.text.len());
    if offset > total || !text.is_char_boundary(offset) {
        return Err("bad_request");
    }
    let mut end = (offset + limit.min(PAGE)).min(total);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Ok(obj(json!({"session": s.id, "approval_id": id, "text": &text[offset..end], "offset": offset, "next": (end < total).then_some(end), "total": total})))
}

/// The host's word to the session that asked, once per decision. It is input like a person's but written by the host: it opens no card and is answered by no notice.
pub fn notify(shared: &Shared, session: &str, id: i64, words: &str) {
    lico_core::hooks::pending_notice(shared, session, id, words);
}

/// The one line the host logs for a request: who, what, which, and how it stands; never the text.
fn log_line(session: &str, tool: &str, id: i64, state: &str, size: usize) -> String {
    format!("lico-host: request session={session} tool={tool} approval={id} state={state} size={size}")
}

/// Drop the requests of `session` that have waited too long, and tell it.
pub fn sweep(shared: &Shared, session: &str) {
    sweep_at(shared, session, now());
}

pub fn sweep_all(shared: &Shared) {
    let list: Vec<Arc<Mutex<Session>>> = shared.sessions.read().unwrap().clone();
    let at = now();
    for found in list {
        sweep_in(shared, &found, at);
    }
}

fn sweep_at(shared: &Shared, session: &str, now: u64) {
    if let Some(found) = core::find(shared, session) {
        sweep_in(shared, &found, now);
    }
}

fn sweep_in(shared: &Shared, found: &Arc<Mutex<Session>>, now: u64) {
    let (session, gone) = {
        let mut s = found.lock().unwrap();
        if !s.pending.records.iter().any(|r| r.expires <= now) {
            return;
        }
        let (gone, rest): (Vec<Record>, Vec<Record>) = std::mem::take(&mut s.pending.records).into_iter().partition(|r| r.expires <= now);
        s.pending.records = rest;
        s.approvals.retain(|(n, _)| !gone.iter().any(|r| r.id == *n));
        (s.id.clone(), gone)
    };
    for record in gone {
        eprintln!("{}", log_line(&session, record.tool, record.id, "expired", record.text.len()));
        notify(shared, &session, record.id, &record.expired_words());
    }
}

/// The approvals of a status entry: the program's, and the host's own marked with the tool they are for; and what is allowed for the session.
pub fn annotate(entry: &mut Value, s: &Session) {
    let card = |(n, prompt): &(i64, String)| {
        let mut card = json!({"approval_id": n, "prompt": prompt});
        if let Some(tool) = s.pending.records.iter().find(|r| r.id == *n).map(|r| r.tool) {
            card["tool"] = json!(tool);
        }
        card
    };
    if !s.approvals.is_empty() {
        entry["approvals"] = Value::Array(s.approvals.iter().map(card).collect());
    }
    if !s.pending.keeps.is_empty() {
        entry["allowed"] = Value::Array(s.pending.keeps.iter().map(|(tool, to)| json!({"tool": tool, "to": to})).collect()); // what the person said yes to for as long as the session lives
    }
}

#[cfg(test)]
#[path = "../../../tests/components/calls/unit/pending__tests.rs"]
mod tests;

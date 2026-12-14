//! One session's text to another (S03a): `transfer.send`.
//!
//! The host writes the header, never the sender: `[from session 'NAME' (ID7) | HH:MM | KIND | SIZE]`, or `[from the person | …]` when no session sent it. Up to 4096 bytes the text
//! follows the header in the same input; more is stored as a file in the receiver's own folder (`handoff`) and the input names it, shows its first lines and says how to read it.
//! A line of the text that begins like a header gets a space (`leads::defuse`), so that no line but the host's own does, in what the program receives and in the history.
//! The reply says how the text was delivered and what the receiver was doing, never where the file is. A chain of sessions that each forward the one before is cut after
//! four steps unless a person is in it (`MAX_HOPS`); a receiver keeps the deepest count it was given in the last ten minutes (`HOPS_MEMORY`), so a third session's short
//! text does not start the count again. Each transfer is one line in the host's log: who, whom, how much, how; never the text.
//!
//! The whole conversation of a session (`hand_over`, S05) is a transfer too: the host reads the program's own record (`lico-claude-record`), and the text is always a file in the receiver's folder.
//! Only a person asks for it, and the session whose conversation it is must be named: nobody can have it read for them by saying so in a tool call.
//! An `agy` session hands over only the number of its conversation (`M25-P09`, the owner's words of 2026-11-26): the host reads no record and stores no file, and the note says so.

use serde_json::json;
use std::path::PathBuf;
#[cfg(test)]
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::core::{self, Reply, Shared};
use crate::session::{obj, Origin, Session, State};
use lico_util::size::size_text;
use lico_util::time::{civil, utc_offset};

pub use crate::transfer_words::{
    failure_line, header, id7, label, line_count, lines_word, log_line, notice, session_label, By, INLINE_MAX, MAX_BODY, MAX_HOPS,
};
#[cfg(test)]
pub(crate) use crate::transfer_words::{first_lines, FIRST_BYTES};
pub(crate) use crate::transfer_words::{defused, hhmm_now, stamp};

fn receiver_state(s: &Session) -> &'static str {
    if s.waits_for_person() {
        "waiting_for_approval"
    } else if s.busy {
        "busy"
    } else {
        "idle"
    }
}

// ---------------------------------------------------------------------------------- the operation
struct Party {
    id: String,
    label: String,
    hops: u32,
}

fn party(shared: &Shared, id: &str) -> Result<Party, &'static str> {
    let found = core::find(shared, id).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    if s.purged {
        return Err("unknown_session");
    }
    Ok(Party { id: s.id.clone(), label: session_label(&s), hops: s.incoming_hops })
}

/// The receiver as a transfer needs it: what it is doing, how it is called and its provider; refused when it cannot take an input.
fn receiver_of(shared: &Shared, to: &str) -> Result<(&'static str, String, &'static str), &'static str> {
    let found = core::find(shared, to).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    match s.state {
        _ if s.purged => return Err("unknown_session"),
        State::Disconnected => return Err("session_disconnected"),
        State::Exited => return Err("session_exited"),
        State::Running => {}
    }
    Ok((receiver_state(&s), session_label(&s), s.provider))
}

/// Send `text` from `from` (none: a person) to session `to`. `kind` is `text` or `lines`. Nothing is queued, stored or logged for a transfer that is refused.
pub fn send(shared: &Shared, from: Option<&str>, to: &str, kind: &str, text: &str, by: By) -> Reply {
    if !matches!(kind, "text" | "lines") {
        return Err("bad_request"); // a conversation is not something a text can be called: only `hand_over` makes one
    }
    deliver(shared, from, to, kind, text, by, false)
}

/// `whole`: the text is a whole conversation, which is a file whatever its size.
fn deliver(shared: &Shared, from: Option<&str>, to: &str, kind: &str, text: &str, by: By, whole: bool) -> Reply {
    if text.is_empty() || from == Some(to) || (by == By::Session && from.is_none()) {
        return Err("bad_request");
    }
    if text.len() > MAX_BODY {
        return Err("too_large");
    }
    let sender = from.map(|id| party(shared, id)).transpose()?;
    let hops = match (&sender, by) {
        (Some(sender), By::Session) => sender.hops + 1,
        _ => 0, // a person is in it: the count starts again
    };
    if hops > MAX_HOPS {
        return Err("chain_depth");
    }
    let (receiver, receiver_label, provider) = receiver_of(shared, to)?;
    let now = crate::session::now_secs() as i64;
    let at = civil(now, utc_offset(now));
    let hhmm = format!("{:02}:{:02}", at.hour, at.minute);
    let who = sender.as_ref().map(|s| (s.label.as_str(), s.id.as_str()));
    let (body, plain) = (defused(text), size_text(text.len()));
    let stored = if text.len() <= INLINE_MAX && !whole {
        None
    } else {
        let size = format!("{plain}, {}", lines_word(line_count(text)));
        let (head, from_text) = (header(who, &hhmm, kind, &size), who.map_or("the person".to_string(), |(label, id)| format!("session '{label}' ({})", id7(id))));
        let when = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", at.year, at.month, at.day, at.hour, at.minute, at.second);
        let content = format!("# Handoff: {0}\nfrom: {from_text}\nto: session '{receiver_label}' ({1})\nwhen: {when}\nkind: {0}\nsize: {size}\n\n{body}", crate::transfer_words::kind_word(kind), id7(to));
        let (date, time) = (format!("{:04}{:02}{:02}", at.year, at.month, at.day), format!("{:02}{:02}{:02}", at.hour, at.minute, at.second));
        let path = crate::handoff::store(&shared.cfg.handoff_dir, to, &date, &time, who.map_or("person", |(_, id)| id7(id)), crate::transfer_words::kind_word(kind), content.as_bytes()).map_err(|e| {
            eprintln!("{}", failure_line(to, e.kind()));
            "busy"
        })?;
        crate::handoff::sweep(&shared.cfg.handoff_dir, now as u64);
        Some((notice(&head, &path, text, &plain, provider, crate::hooks::tool_works(to)), path))
    };
    let sender_id = sender.as_ref().map(|s| s.id.as_str());
    let reply_meta = crate::hooks::before_peer_deliver(
        shared,
        &crate::hooks::PeerDeliver { from: sender_id, to, by_session: by == By::Session },
    );
    let is_reply = reply_meta.is_some();
    let (delivered, explicit_recorded) = match (&stored, &reply_meta, who) {
        (Some((notice, _)), _, _) => (notice.clone(), false),
        (None, Some((call_id_opt, call_round)), Some((sender_label, sid))) => match crate::hooks::format_explicit_peer_reply(
            shared,
            &crate::hooks::ExplicitPeerReply {
                sender_id: sid,
                sender_label,
                to,
                call_id: call_id_opt.as_deref(),
                call_round: *call_round,
                hhmm: &hhmm,
                text,
            },
        ) {
            Some(formatted) => (formatted, true),
            None => (format!("{}\n{body}", header(who, &hhmm, kind, &plain)), false),
        },
        (None, _, _) => (format!("{}\n{body}", header(who, &hhmm, kind, &plain)), false),
    };
    let request_id = format!("x-{}", lico_util::random::random_hex(8));
    let origin = if is_reply { Origin::PeerReplySession(hops) } else if sender.is_some() { Origin::Session(hops) } else { Origin::Person };
    let res = crate::input::send(shared, to, None, &request_id, &delivered, origin, None);
    crate::hooks::after_peer_deliver(
        shared,
        &crate::hooks::AfterPeerDeliver {
            from: sender_id,
            to,
            text,
            by_session: by == By::Session,
            ok: res.is_ok() || is_reply,
            explicit_recorded,
            input_ok: res.is_ok(),
        },
    );
    let file_path = stored.map(|(_, path)| path);
    drop(delivered);
    drop(body);
    if text.len() > INLINE_MAX || whole {
        lico_util::heap::trim_heap();
    }
    if let Err(code) = res {
        if let Some(path) = &file_path {
            let _ = std::fs::remove_file(path);
        }
        return Err(code);
    }
    let delivery = if file_path.is_some() { "file" } else { "inline" };
    eprintln!("{}", log_line(from, to, kind, text.len(), delivery, hops));
    Ok(obj(json!({"to": to, "request_id": request_id, "kind": kind, "delivery": delivery, "size": text.len(), "receiver": receiver, "hops": hops})))
}

// ---------------------------------------------------------------------------------- the whole conversation
const READERS: usize = 2; // records read at once: each read is one stream of up to 1 GiB and a text of up to 32 MiB in memory
static READING: AtomicUsize = AtomicUsize::new(0);

/// A place among the `most` reads that may run at once, given back when it is dropped.
pub(crate) struct Reading<'a>(&'a AtomicUsize);

pub(crate) fn take(gate: &AtomicUsize, most: usize) -> Option<Reading<'_>> {
    gate.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < most).then_some(n + 1)).ok().map(|_| Reading(gate))
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Where the record of session `id` is to be looked for: the home the host gave its program and the id the program told the host. A session of another provider has no record of this layout;
/// one whose program has not spoken has no id yet. Any state will do: the conversation of a closed session is still its own.
fn recorded(shared: &Shared, id: &str) -> Result<(PathBuf, String), &'static str> {
    let (account, thread) = {
        let found = core::find(shared, id).ok_or("unknown_session")?;
        let s = found.lock().unwrap();
        if s.purged {
            return Err("unknown_session");
        }
        if s.provider != "claude" {
            return Err("bad_request");
        }
        (s.account.clone(), s.codex_thread.clone().ok_or("no_conversation_yet")?)
    };
    Ok((crate::claude_home::home_of(shared, account.as_deref(), &crate::chats_port::HostAccountsPort).ok_or("busy")?, thread))
}

/// The number the program of an `agy` session gave its conversation, to be handed over instead of the text (`M25-P09`): none when `id` is not an `agy` session (it is a Claude one, or nothing),
/// `no_conversation_yet` when the program has not told one, `bad_request` for one of a shape the host does not keep (so that nothing odd is written into another session's input).
fn agy_number(shared: &Shared, id: &str) -> Option<Result<String, &'static str>> {
    let found = core::find(shared, id)?;
    let s = found.lock().unwrap();
    if s.purged || s.provider != "agy" {
        return None;
    }
    Some(match s.codex_thread.as_deref() {
        None => Err("no_conversation_yet"),
        Some(number) if lico_util::shape::valid_provider_session(number) => Ok(number.to_string()),
        Some(_) => Err("bad_request"),
    })
}

/// What the receiver of an `agy` conversation's number is told, under the host's own header: the number and that nothing else is given.
fn agy_note(number: &str) -> String {
    format!("agy conversation number: {number}\n(only the number is given: the text of the conversation is not sent)")
}

/// The whole conversation of session `from`, read from its program's record and handed to session `to` as a file in `to`'s own folder. The receiver is looked at before the record is opened;
/// no lock is held while it is read. From an `agy` session it is only the number of the conversation, as a short note in the input.
pub fn hand_over(shared: &Shared, from: &str, to: &str) -> Reply {
    hand_over_gated(shared, from, to, &READING)
}

/// `hand_over` with the gate of reads given, so that a test can fill it without every other test seeing it full.
pub(crate) fn hand_over_gated(shared: &Shared, from: &str, to: &str, gate: &AtomicUsize) -> Reply {
    if from == to {
        return Err("bad_request");
    }
    if let Some(number) = agy_number(shared, from) {
        let number = number?;
        receiver_of(shared, to)?;
        return deliver(shared, Some(from), to, "conversation", &agy_note(&number), By::Person, false);
    }
    let (home, id) = recorded(shared, from)?;
    receiver_of(shared, to)?;
    let reading = take(gate, READERS).ok_or("busy")?;
    let text = lico_claude_record::read(&home, &id, MAX_BODY).map_err(lico_claude_record::Fault::code)?;
    drop(reading);
    let reply = deliver(shared, Some(from), to, "conversation", &text, By::Person, true);
    drop(text);
    lico_util::heap::trim_heap();
    reply
}

#[cfg(test)]
#[path = "transfer/tests.rs"]
pub(crate) mod tests;
#[cfg(test)]
#[path = "transfer/conversation_tests.rs"]
mod conversation_tests;

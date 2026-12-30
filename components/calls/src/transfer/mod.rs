//! One session's text to another (S03a): `transfer.send`.
//!
//! The host writes the header, never the sender: `[from session 'NAME' (ID7) | HH:MM | KIND | SIZE]`, or `[from the person | …]` when no session sent it. Up to 4096 bytes the text
//! follows the header in the same input; more is stored as a file in the project it came from, or in the receiver's own folder when there is none (`handoff::put`), and the input names it, shows its first lines and says how to read it.
//! A line of the text that begins like a header gets a space (`leads::defuse`), so that no line but the host's own does, in what the program receives and in the history.
//! The reply says how the text was delivered and what the receiver was doing, never where the file is. How many sessions in a row passed a text on
//! without a person is counted for the reply and the log (`hops`) and limits nothing (M33-P08, the owner's words of 2026-12-27); the person stops an exchange with Hang up (`call_room`). Each transfer is one line in the host's log: who, whom, how much, how; never the text.
//!
//! The whole conversation of a session (`hand_over`, S05) is a transfer too: by default, Claude reads the program's own record (`lico-claude-record`) and `agy` hands over only its conversation number (`M25-P09`);
//! with `hand_over_full` (`full: true`), the host renders Lico's own session log (`continuation::build`) for `claude`, `agy`, `codex`, and `local` (with any earlier context IDs noted) as a file in the receiver's folder.
//! Only a person asks for it, and the session whose conversation it is must be named: nobody can have it read for them by saying so in a tool call.

use serde_json::json;
use std::path::PathBuf;
#[cfg(test)]
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use lico_core::core::{self, Reply, Shared};
use lico_core::session::{obj, Origin, Session, State};
use lico_host_guard::{handoff, project_file};
use lico_util::size::size_text;
use lico_util::time::{civil, utc_offset};

pub use crate::transfer_words::{
    folder_of, header, id7, label, line_count, lines_word, log_line, notice, project_of, session_label, By, INLINE_MAX, MAX_BODY,
};
pub(crate) use crate::transfer_words::failure_line;
#[cfg(test)]
pub(crate) use crate::transfer_words::{first_lines, FIRST_BYTES};
pub use crate::transfer_words::{defused, hhmm_now, kind_word, stamp};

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
    folder: String,
    project: Option<PathBuf>,
}

fn party(shared: &Shared, id: &str) -> Result<Party, &'static str> {
    let found = core::find(shared, id).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    if s.purged {
        return Err("unknown_session");
    }
    Ok(Party { id: s.id.clone(), label: session_label(&s), hops: s.incoming_hops, folder: folder_of(&s), project: project_of(&s) })
}

/// The receiver as a transfer needs it: what it is doing, how it is called and its provider; refused when it cannot take an input.
fn receiver_of(shared: &Shared, to: &str) -> Result<(&'static str, String, &'static str), &'static str> {
    let found = core::find(shared, to).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    match s.stands() {
        _ if s.purged => return Err("unknown_session"),
        State::Disconnected => return Err("session_disconnected"),
        State::Exited => return Err("session_exited"),
        State::Running => {}
    }
    Ok((receiver_state(&s), session_label(&s), s.provider))
}

/// Send `text` from `from` (none: a person) to session `to`. `kind` is `text`, `lines`, or `broadcast`. Nothing is queued, stored or logged for a transfer that is refused.
pub fn send(shared: &Shared, from: Option<&str>, to: &str, kind: &str, text: &str, by: By) -> Reply {
    if !matches!(kind, "text" | "lines" | "broadcast") {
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
    let (receiver, receiver_label, provider) = receiver_of(shared, to)?;
    let now = lico_core::session::now_secs() as i64;
    let at = civil(now, utc_offset(now));
    let hhmm = format!("{:02}:{:02}", at.hour, at.minute);
    let who = sender.as_ref().map(|s| (s.label.as_str(), s.id.as_str()));
    let (body, plain) = (defused(text), size_text(text.len()));
    let stored = if text.len() <= INLINE_MAX && !whole {
        None
    } else {
        let size = format!("{plain}, {}", lines_word(line_count(text)));
        let (head, from_text) = (header(who, &hhmm, kind, &size), sender.as_ref().map_or("the person".to_string(), |s| format!("session '{}' ({})\nfrom folder: {}", s.label, id7(&s.id), s.folder)));
        let target = party(shared, to)?;
        let when = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", at.year, at.month, at.day, at.hour, at.minute, at.second);
        let content = format!("# Handoff: {0}\nfrom: {from_text}\nto: session '{receiver_label}' ({1})\nto folder: {2}\nwhen: {when}\nkind: {0}\nsize: {size}\n\n{body}", crate::transfer_words::kind_word(kind), id7(to), target.folder);
        let (date, time) = (format!("{:04}{:02}{:02}", at.year, at.month, at.day), format!("{:02}{:02}{:02}", at.hour, at.minute, at.second));
        // what the person sends by hand belongs to the project it is sent into
        let title = project_file::title(sender.as_ref().map_or("person", |s| &s.label), &receiver_label);
        let origin = handoff::Origin { project: sender.as_ref().map_or(target.project.as_deref(), |s| s.project.as_deref()), title: &title };
        let path = handoff::put(&shared.cfg.handoff_dir, &origin, to, &date, &time, who.map_or("person", |(_, id)| id7(id)), crate::transfer_words::kind_word(kind), content.as_bytes()).map_err(|e| {
            eprintln!("{}", failure_line(to, e.kind()));
            "busy"
        })?;
        handoff::sweep(&shared.cfg.handoff_dir, now as u64);
        Some((notice(&head, &path, text, &plain, provider, lico_core::hooks::tool_works(to)), path))
    };
    let sender_id = sender.as_ref().map(|s| s.id.as_str());
    let is_broadcast = kind == "broadcast";
    let reply_meta = if is_broadcast {
        None
    } else {
        lico_core::hooks::before_peer_deliver(
            shared,
            &lico_core::hooks::PeerDeliver { from: sender_id, to, by_session: by == By::Session },
        )
    };
    let is_reply = reply_meta.is_some();
    let (delivered, explicit_recorded) = match (&stored, &reply_meta, who) {
        (Some((notice, _)), _, _) => (notice.clone(), false),
        (None, Some((call_id_opt, call_round)), Some((sender_label, sid))) => match lico_core::hooks::format_explicit_peer_reply(
            shared,
            &lico_core::hooks::ExplicitPeerReply {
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
    let origin = if is_reply || (is_broadcast && sender.is_some()) {
        Origin::PeerReplySession(hops)
    } else if is_broadcast {
        Origin::PeerReply
    } else if sender.is_some() {
        Origin::Session(hops)
    } else {
        Origin::Person
    };
    let res = crate::input::send(shared, to, None, &request_id, &delivered, origin, None);
    if !is_broadcast {
        lico_core::hooks::after_peer_deliver(
            shared,
            &lico_core::hooks::AfterPeerDeliver {
                from: sender_id,
                to,
                text,
                by_session: by == By::Session,
                ok: res.is_ok() || is_reply,
                explicit_recorded,
                input_ok: res.is_ok(),
            },
        );
    }
    let file_path = stored.map(|(_, path)| path);
    drop(delivered);
    drop(body);
    if text.len() > INLINE_MAX || whole {
        lico_util::heap::trim_heap();
    }
    let held = res.as_ref().is_ok_and(|taken| taken.contains_key("held"));
    if let Err(code) = res {
        if let Some(path) = &file_path {
            project_file::take_back(path);
        }
        return Err(code);
    }
    if let Some(from) = sender_id {
        note_sent(shared, from, &receiver_label, to, &hhmm, text.len(), (!whole).then_some(text));
    }
    let delivery = if file_path.is_some() { "file" } else { "inline" };
    eprintln!("{}", log_line(from, to, kind, text.len(), delivery, hops));
    let mut reply = obj(json!({"to": to, "request_id": request_id, "kind": kind, "delivery": delivery, "size": text.len(), "receiver": receiver, "hops": hops}));
    if held {
        reply.insert("held".into(), json!(crate::transfer_words::HELD));
    }
    Ok(reply)
}

/// Writes into the history of `from` that a text of it was delivered to another session, by the agent (its tool, a line `@NAME`, `lico session send`) or by the person's Send to: what was said to
/// whom is seen where it was said (M33-P14). A whole conversation is only named. Nothing is written before it is delivered.
pub fn note_sent(shared: &Shared, from: &str, label: &str, to: &str, hhmm: &str, bytes: usize, text: Option<&str>) {
    let Some(found) = core::find(shared, from) else { return };
    let mut s = found.lock().unwrap();
    if s.purged || !s.text_mode {
        return;
    }
    let head = crate::transfer_words::sent_header(label, to, hhmm, bytes);
    for line in lico_core::echo::records_sent(&head, text) {
        s.append(line.into_bytes());
    }
}

// ---------------------------------------------------------------------------------- the whole conversation
const READERS: usize = 2; // records read at once: each read is one stream of up to 1 GiB and a text of up to 32 MiB in memory
static READING: AtomicUsize = AtomicUsize::new(0);

/// A place among the `most` reads that may run at once, given back when it is dropped.
pub struct Reading<'a>(&'a AtomicUsize);

pub fn take(gate: &AtomicUsize, most: usize) -> Option<Reading<'_>> {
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
    Ok((crate::port::host().claude_home(shared, account.as_deref()).ok_or("busy")?, thread))
}

/// The number the program of an `agy` session gave its conversation, to be handed over instead of the text (`M25-P09`).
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

const LOG_PAGE: i64 = 1000;
const LOG_RAW_CAP: usize = 24 << 20;
const FULL_FILE_CAP: usize = 8 << 20;

struct LogSource {
    id: String,
    label: String,
    provider: &'static str,
    folder: Option<String>,
    oldest: i64,
    last: i64,
    view: lico_core::session::LogView,
    earlier: Vec<String>,
}

fn log_source(shared: &Shared, id: &str) -> Result<LogSource, &'static str> {
    let found = core::find(shared, id).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    if s.purged {
        return Err("unknown_session");
    }
    if !matches!(s.provider, "claude" | "agy" | "codex" | "local") {
        return Err("bad_request");
    }
    let earlier = s.earlier.iter().map(|e| format!("{}:{}", e.provider, e.conversation)).collect();
    Ok(LogSource {
        id: s.id.clone(),
        label: session_label(&s),
        provider: s.provider,
        folder: s.settings.cwd.clone(),
        oldest: s.oldest(),
        last: s.last_seq(),
        view: s.log_view(),
        earlier,
    })
}

fn read_log_records(src: &LogSource) -> Result<(Vec<(i64, Vec<u8>)>, i64), &'static str> {
    let floor = src.oldest.max(0);
    let (mut pages, mut bytes, mut until) = (Vec::new(), 0usize, src.last + 1);
    while until > floor && bytes < LOG_RAW_CAP {
        let from = (until - LOG_PAGE).max(floor);
        let page = src.view.read(from, until, LOG_PAGE as usize).map_err(|_| "busy")?;
        bytes += page.iter().map(|r| r.1.len()).sum::<usize>();
        pages.push(page);
        until = from;
    }
    Ok((pages.into_iter().rev().flatten().collect(), until.max(floor)))
}

fn read_log_times(shared: &Shared, id: &str, first: i64, last: i64) -> (Vec<(i64, u64)>, Vec<(i64, u64)>) {
    let Some(found) = core::find(shared, id) else { return (Vec::new(), Vec::new()) };
    let (mut runs, mut approx) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
    let mut from = first;
    for _ in 0..1000 {
        let answer = found.lock().unwrap().stamps(from, last + 1);
        let full = answer.runs.len() + answer.approx.len() >= lico_core::stamps::MAX_REPLY;
        let reached = answer.runs.iter().chain(answer.approx.iter()).map(|r| r.0).max();
        runs.extend(answer.runs);
        approx.extend(answer.approx);
        match reached {
            Some(at) if full && at + 1 > from => from = at + 1,
            _ => break,
        }
    }
    (runs.into_iter().collect(), approx.into_iter().collect())
}

/// The whole conversation of session `from`, read from Claude's record (or the `agy` conversation number, `M25-P09`) and handed to `to`.
pub fn hand_over(shared: &Shared, from: &str, to: &str) -> Reply {
    hand_over_gated(shared, from, to, &READING)
}

/// Full conversation transfer from Lico's own session log (`continuation::build`) for `claude`, `agy`, `codex`, and `local`, delivered as a file in `to`'s folder.
pub fn hand_over_full(shared: &Shared, from: &str, to: &str) -> Reply {
    hand_over_full_gated(shared, from, to, &READING)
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

pub(crate) fn hand_over_full_gated(shared: &Shared, from: &str, to: &str, gate: &AtomicUsize) -> Reply {
    if from == to {
        return Err("bad_request");
    }
    let src = log_source(shared, from)?;
    receiver_of(shared, to)?;
    let reading = take(gate, READERS).ok_or("busy")?;
    let (records, first) = read_log_records(&src)?;
    let (runs, approx) = read_log_times(shared, &src.id, first, src.last);
    let now = lico_core::session::now_secs() as i64;
    let offset = utc_offset(now);
    let head = crate::continuation::Head {
        id: &src.id,
        label: &src.label,
        provider: src.provider,
        folder: src.folder.as_deref(),
        oldest: first.max(src.oldest),
        code: "",
        offset,
        outside: false,
    };
    let mut built = crate::continuation::build(&head, &records, &crate::continuation::Times { runs: &runs, approx: &approx }, FULL_FILE_CAP);
    drop((records, runs, approx, reading));
    if built.shown == 0 {
        return Err("no_conversation_yet");
    }
    if !src.earlier.is_empty() {
        built.text.push_str(&format!("\n---\nEarlier contexts of this session: {}\n", src.earlier.join(", ")));
    }
    let reply = deliver(shared, Some(from), to, "conversation", &built.text, By::Person, true);
    drop(built);
    lico_util::heap::trim_heap();
    reply
}

#[cfg(test)]
#[path = "../../../../tests/components/calls/unit/transfer/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../../../../tests/components/calls/unit/transfer/conversation_tests.rs"]
mod conversation_tests;

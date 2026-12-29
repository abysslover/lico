//! What Claude Code runs in the background, and the conversation that is emptied while it goes on (M33-P24, M36-P02). Measured with 2.1.358: `/clear` as a user message begins an empty conversation in the
//! program that runs, in about 20 ms; its commands, sub-agents, workflows, monitors and timers go on, and their ends come to the new conversation. A message with `shouldQuery: false` is put into it without a
//! turn. Both go out in one breath with the priority `now`: they come before everything that waits in the program's own line, and a turn that runs is ended for them.
//!
//! The order the program answers in: `conversation_reset` with the number of our `/clear` (the sure sign; the conversation it names is a wrong one), `init` with the right one, an empty `result`, then for the
//! words `init` and an empty `result` again; `command_lifecycle` says when each begins and is over. None of it is a turn, so none of it is recorded. A turn that is ended for it says so before.

use std::sync::mpsc::{self, Receiver, SyncSender};

use serde_json::{json, Value};

use super::{claude_mut, conversation_named, make_way, new_uuid, send, Link};
use crate::core::Shared;
use crate::program::Emptied;
use crate::session::{tasks::Task, Session};

/// How far an emptying has come.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Asked,
    Emptied,
    /// This build of the program does not know the command: what is still to come of our messages is no turn either.
    Refused,
}

/// An emptying that was asked for, until the program is over with all of our messages.
pub(super) struct Anew {
    clear: String,
    /// The numbers of our messages that the program is not over with, and the one it handles now.
    open: Vec<String>,
    at: Option<String>,
    stage: Stage,
    /// The turn that ran when it was asked for has not ended.
    ran: bool,
    /// (none: the build of the host before this one asked)
    tell: Option<SyncSender<Emptied>>,
}

impl Anew {
    pub(super) fn asked(&self) -> bool {
        self.stage == Stage::Asked
    }

    /// As words for the next build of the host.
    pub(super) fn said(&self) -> Value {
        let stage = match self.stage { Stage::Asked => 0, Stage::Emptied => 1, Stage::Refused => 2 };
        json!({"clear": self.clear, "open": self.open, "at": self.at, "stage": stage, "ran": self.ran})
    }

    pub(super) fn of(said: &Value) -> Option<Anew> {
        let stage = match said["stage"].as_u64()? { 0 => Stage::Asked, 1 => Stage::Emptied, _ => Stage::Refused };
        let open = said["open"].as_array()?.iter().filter_map(|one| one.as_str().map(str::to_string)).collect();
        Some(Anew { clear: said["clear"].as_str()?.to_string(), open, at: said["at"].as_str().map(str::to_string), stage, ran: said["ran"] == true, tell: None })
    }
}

fn message(uuid: &str, text: &str, turn: bool) -> Value {
    let mut made = json!({"type": "user", "uuid": uuid, "parent_tool_use_id": null, "message": {"role": "user", "content": [{"type": "text", "text": text}]}});
    if !turn { made["shouldQuery"] = json!(false); }
    made
}

/// What the program was asked to let go of: an input that waits in its own line, or the words for a new conversation that does not come.
const BACK: &str = "lico-back-";
const WORDS: &str = "lico-words-";
const STILL: &str = "[from lico]\nThe hand-over above came to nothing: this conversation was not emptied. Nothing of it is lost, and everything goes on as before.";

/// Asks the program to let go of a message of ours that waits in its own line (`taken_back` hears the answer).
fn take_back(link: &Link, what: &str, uuid: &str) {
    let _ = send(link, json!({"type": "control_request", "request_id": format!("{what}{uuid}"), "request": {"subtype": "cancel_async_message", "message_uuid": uuid}}), None);
}

pub(super) fn taken_back(s: &mut Session, response: &Value) {
    let (Some(id), cancelled) = (response["request_id"].as_str(), response["response"]["cancelled"] == true) else { return };
    let Some(link) = claude_mut(&mut s.claude) else { return };
    if let Some(uuid) = id.strip_prefix(BACK).filter(|_| cancelled) {
        link.pending_inputs.remove(uuid);
        link.words_wait &= !link.pending_inputs.is_empty();
    } else if let Some(uuid) = id.strip_prefix(WORDS) {
        if !cancelled { return adds(s, STILL); } // (the program had put them into the conversation already)
        if let Some(anew) = link.anew.as_mut() { anew.open.retain(|one| one != uuid); }
        over(link); // (nothing more is said of them)
    }
}

/// The program is over with all of our messages.
fn over(link: &mut Link) {
    if link.anew.as_ref().is_some_and(|anew| anew.open.is_empty()) {
        link.anew = None;
        link.context.again();
    }
}

pub(super) fn begin(s: &mut Session, opening: &str, cuts: bool) -> Result<Receiver<Emptied>, &'static str> {
    let (runs, wait): (bool, Vec<String>) = (s.busy, s.waiting.iter().map(|(id, _)| id.clone()).collect());
    let link = claude_mut(&mut s.claude).ok_or("session_disconnected")?;
    if link.anew.as_ref().is_some_and(|anew| anew.stage != Stage::Refused) {
        return Err("busy");
    }
    for (uuid, _) in link.pending_inputs.iter().filter(|(_, id)| wait.contains(id)) { take_back(link, BACK, uuid); } // (what the host has too is given to the new conversation by the host: behind the words, in its order)
    if runs { make_way(link); } // (the command that runs in the turn goes on without it)
    let (clear, words) = (new_uuid(), new_uuid());
    let (mut first, mut second) = (message(&clear, "/clear", true), message(&words, opening, false));
    (first["priority"], second["priority"]) = (json!("now"), json!("now"));
    link.tx.try_send((format!("{first}\n{second}"), None)).map_err(|_| "busy")?; // (one piece: never the one without the other)
    let (tell, told) = mpsc::sync_channel(1);
    link.anew = Some(Anew { open: vec![clear.clone(), words], clear, at: None, stage: Stage::Asked, ran: cuts, tell: Some(tell) });
    Ok(told)
}

/// Something the new conversation is to know too, with no turn for it.
pub(super) fn adds(s: &mut Session, text: &str) {
    let Some(link) = claude_mut(&mut s.claude) else { return };
    let uuid = new_uuid();
    if send(link, message(&uuid, text, false), None).is_ok() {
        let none = || Anew { clear: String::new(), open: vec![], at: None, stage: Stage::Refused, ran: false, tell: None };
        link.anew.get_or_insert_with(none).open.push(uuid); // (no turn, whatever the program says of it)
    }
}

/// Whether `message` belongs to an emptying and is no part of a turn.
pub(super) fn heard(shared: &Shared, s: &mut Session, message: &Value) -> bool {
    let Some(link) = claude_mut(&mut s.claude) else { return false };
    let Some(anew) = link.anew.as_mut() else { return false };
    let ours = |key: &str| message[key].as_str().filter(|uuid| anew.open.iter().any(|one| one == uuid)).map(str::to_string);
    match message["type"].as_str() {
        Some("conversation_reset") if anew.asked() && message["user_message_uuid"].as_str() == Some(&anew.clear) => {
            anew.stage = Stage::Emptied;
            ends(shared, s, Emptied::Yes);
        }
        Some("system") if message["subtype"] == "init" && anew.at.is_some() => conversation_named(s, message),
        Some("result") if anew.at.is_some() => {}
        Some("user") if ours("uuid").is_some() => {}
        Some("command_lifecycle") => {
            let Some(uuid) = ours("command_uuid") else { return false };
            match message["state"].as_str() {
                Some("queued") => {}
                Some("started") => anew.at = Some(uuid),
                _ => {
                    anew.at = None;
                    anew.open.retain(|one| *one != uuid);
                    let refused = anew.asked() && uuid == anew.clear;
                    if refused { anew.stage = Stage::Refused; }
                    let left = anew.open.clone();
                    if refused {
                        left.iter().for_each(|uuid| take_back(link, WORDS, uuid)); // (the words are for a conversation that does not come)
                        ends(shared, s, Emptied::No);
                    }
                    if let Some(link) = claude_mut(&mut s.claude) { over(link); }
                }
            }
        }
        _ => return false,
    }
    true
}

/// The program said what became of it. The host does its part in this very step, before anything else of the program is read.
fn ends(shared: &Shared, s: &mut Session, how: Emptied) {
    let Some(link) = claude_mut(&mut s.claude) else { return };
    let (given, tell) = (link.held.lets_go(), link.anew.as_mut().and_then(|anew| anew.tell.take()));
    crate::hooks::emptied(shared, s, given, how == Emptied::Yes);
    if let Some(tell) = tell { let _ = tell.try_send(how); }
}

/// The result of a turn that the program ended for an emptying of ours, before it: the host's own doing, and neither the person's stop nor an answer.
pub(super) fn ended_for_it(s: &mut Session, message: &Value) -> bool {
    let Some(link) = claude_mut(&mut s.claude).filter(|link| link.anew.as_ref().is_some_and(Anew::asked) && !link.held.stops) else { return false };
    if !message["terminal_reason"].as_str().is_some_and(|why| why.starts_with("aborted") || why == "hook_stopped") { return false; }
    (link.step, link.turn_issue) = (Default::default(), None);
    link.held.cut();
    s.set_busy(false);
    true
}

/// A turn ended by itself, or by the person, before the emptying came: no work was cut by it.
pub(super) fn ended_before_it(s: &mut Session) {
    let ran = claude_mut(&mut s.claude).and_then(|link| link.anew.as_mut()).is_some_and(|anew| std::mem::take(&mut anew.ran));
    if ran { s.cut = false; }
}

/// The background tasks that run, from the program's word that they changed, which names all of them; the ones it keeps for itself (`ambient`) are not the person's.
pub(super) fn background_of(message: &Value) -> Vec<Task> {
    let kind = |t: &Value| match t["task_type"].as_str() {
        Some("local_bash") => "command",
        Some(kind) if kind.contains("agent") => "agent",
        _ => "task",
    };
    let text = |t: &Value, key: &str| t[key].as_str().unwrap_or("").to_string();
    let one = |t: &Value| Task { id: text(t, "task_id"), what: text(t, "description"), kind: kind(t), since: t["start_time"].as_u64().unwrap_or(0) / 1000 };
    message["tasks"].as_array().into_iter().flatten().filter(|t| t["ambient"] != true).map(one).collect()
}

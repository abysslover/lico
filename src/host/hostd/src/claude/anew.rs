//! What Claude Code runs in the background, and the conversation that is emptied while it goes on (M33-P24). Measured with 2.1.358: `/clear` as a user message begins an empty conversation in the program that
//! runs, in about 20 ms; its commands, sub-agents and watches go on, and their ends come to the new conversation. A message with `shouldQuery: false` is put into it without a turn. So the end of the earlier
//! conversation stands there before the first of those ends comes, and no second program is needed.
//!
//! The order the program answers in: `conversation_reset`, `init` with the new number, an empty `result`, then for the words `init` and an empty `result` again; `command_lifecycle` says that each is done. None
//! of it is a turn, so none of it is recorded.

use std::sync::mpsc::{self, Receiver, SyncSender};

use serde_json::{json, Value};

use super::{claude_mut, conversation_named, new_uuid, send};
use crate::program::{Emptied, Then};
use crate::session::{tasks::Task, Session};

/// An emptying that was asked for and is not done.
pub(super) struct Anew {
    clear: String, // the numbers of the two messages
    words: String,
    emptied: bool,
    turned: bool, // a turn of the program's own ended before it, so the words do not know of it
    then: Option<Then>,
    tell: SyncSender<Emptied>,
}

pub(super) fn begin(s: &mut Session, opening: &str, then: Then) -> Result<Receiver<Emptied>, &'static str> {
    let link = claude_mut(&mut s.claude).ok_or("session_disconnected")?;
    if link.anew.is_some() {
        return Err("busy");
    }
    let (clear, words) = (new_uuid(), new_uuid());
    let message = |uuid: &str, text: &str| json!({"type": "user", "uuid": uuid, "parent_tool_use_id": null, "message": {"role": "user", "content": [{"type": "text", "text": text}]}});
    let mut put = message(&words, opening);
    put["shouldQuery"] = json!(false);
    send(link, message(&clear, "/clear"), None)?;
    send(link, put, None)?;
    let (tell, told) = mpsc::sync_channel(1);
    link.anew = Some(Anew { clear, words, emptied: false, turned: false, then: Some(then), tell });
    Ok(told)
}

/// Whether `message` belongs to an emptying and is no part of a turn.
pub(super) fn heard(s: &mut Session, message: &Value) -> bool {
    let Some(link) = claude_mut(&mut s.claude) else { return false };
    let Some(anew) = link.anew.as_mut() else { return false };
    let is = |key: &str, uuid: &str| message[key].as_str() == Some(uuid);
    let no_turn = || message["result"].as_str().unwrap_or("").is_empty() && message["num_turns"].as_u64().unwrap_or(0) == 0;
    match message["type"].as_str() {
        Some("conversation_reset") if is("user_message_uuid", &anew.clear) => {
            anew.emptied = true;
            if let Some(then) = anew.then.take() {
                then(s, true); // (the words are behind it in the program's own queue)
            }
        }
        Some("system") if anew.emptied && message["subtype"] == "init" => conversation_named(s, message),
        Some("user") if is("uuid", &anew.words) || is("uuid", &anew.clear) => {}
        Some("result") if anew.emptied && no_turn() => {}
        Some("result") if !anew.emptied => {
            anew.turned = true;
            return false;
        }
        Some("command_lifecycle") if is("command_uuid", &anew.clear) || is("command_uuid", &anew.words) => {
            let over = !matches!(message["state"].as_str(), Some("queued" | "started"));
            if over && (is("command_uuid", &anew.words) || !anew.emptied) {
                let said = match (anew.emptied, anew.turned) {
                    (false, _) => Emptied::No, // this build of the program does not know the command
                    (true, true) => Emptied::AfterATurn,
                    (true, false) => Emptied::Yes,
                };
                let _ = anew.tell.try_send(said);
                link.anew = None;
                link.context.again();
            }
        }
        _ => return false,
    }
    true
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

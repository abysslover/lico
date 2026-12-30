//! What a Codex program says, line by line (moved out of `codex` by M36-P05): its answers to what the host asked, its own requests, and its notifications. Each of the last two is sorted by the thread
//! it names (`threads`): only the main thread is the conversation of the session.

use std::sync::{Arc, Mutex};

use lico_text::{clip, lines, sanitize};
use serde_json::{json, Value};

use super::after_turn::{self, go_on};
use super::threads::{Whose, SHORTER};
use super::{anew, codex_mut, codex_ref, goal, offers, record, record_agent, record_text, rpc, send, start_turn, start_words, thread_params, Pending, MAX_OPEN_ITEMS, MAX_PROMPT, MAX_RECORD, MAX_SAID};
use crate::core::Shared;
use crate::session::{InputState, Session, MAX_APPROVALS};

/// A line the reader could not hold, said in the record with its size, so that a person sees that the program said something there.
pub(super) fn omitted(session: &Arc<Mutex<Session>>, pid: u32, bytes: usize) {
    let mut s = session.lock().unwrap();
    if s.agent_pid == pid {
        record(&mut s, &lines::omitted_line(bytes));
    }
}

pub(super) fn handle_message(shared: &Shared, session: &Arc<Mutex<Session>>, pid: u32, message: &Value, cwd: &str) {
    let mut s = session.lock().unwrap();
    if s.agent_pid != pid {
        return; // a close or a purge zeroed it and a resume may have put another process there: what a helper of the old one prints is read and ignored
    }
    s.heard();
    let method = message.get("method").and_then(Value::as_str);
    // an id is a number or a short string: it is echoed back to the provider, so it must stay small
    if !message.get("id").map_or(true, |id| id.is_i64() || id.as_str().map_or(false, |s| s.len() <= 64)) {
        return;
    }
    let ran = codex_ref(&s.codex).is_some_and(|link| link.active_turn.is_some());
    let mut notify_event: Option<(bool, String, Option<String>, Option<String>)> = None;
    let mut peer_done = None;
    match (method, message.get("id")) {
        (None, Some(id)) => response(shared, &mut s, id, message, cwd),
        (Some(method), Some(id)) => {
            if server_request(&mut s, id.clone(), method, message.get("params").unwrap_or(&Value::Null)) {
                notify_event = Some((true, s.id.clone(), s.settings.name.clone(), s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone())));
            }
        }
        (Some(method), None) => {
            let params = message.get("params").unwrap_or(&Value::Null);
            if notification(&mut s, method, params) {
                if params.pointer("/turn/status").and_then(Value::as_str) == Some("completed") {
                    let label = crate::transfer::session_label(&s);
                    let sid = s.id.clone();
                    peer_done = s.peer_turn.finish(&sid, label);
                } else {
                    let sid = s.id.clone();
                    peer_done = s.peer_turn.drop_active(&sid);
                }
                crate::calls::flush_deferred(&mut s);
                notify_event = Some((false, s.id.clone(), s.settings.name.clone(), s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone())));
            }
        }
        _ => {}
    }
    if turn_begins(&s, method, message, ran) {
        // a turn of the main thread runs (that of an agent takes up nothing of the hand-over): the conversation is the one a later start takes up, before anything it was told is let go of below
        let id = s.id.clone();
        drop(s);
        crate::hooks::turn_began(shared, &id);
        s = session.lock().unwrap();
    }
    let here = s.agent_pid == pid;
    let told = codex_mut(&mut s.codex).filter(|_| here).and_then(|link| link.commands.to_tell(|| format!("n-{}", lico_util::random::random_hex(8)))).map(|told| (s.id.clone(), told));
    let answers = if here { after_turn::answers(shared, &mut s) } else { None };
    drop(s);
    crate::calls::deliver_peer_reply(shared, peer_done);
    if let Some((id, (request, words))) = told {
        after_turn::tell(shared, &id, &request, &words);
    }
    if let Some(answers) = answers {
        after_turn::tell_answers(shared, answers);
    }
    if let Some((is_approval, id, name, cwd)) = notify_event {
        if is_approval {
            crate::notify::on_approval_needed(shared, &id, name.as_deref(), cwd.as_deref());
        } else {
            crate::notify::on_turn_finished(shared, &id, name.as_deref(), cwd.as_deref());
        }
    }
}

/// Whether a turn of the main thread has begun with this message: the program answers what asked for it, and says that it runs. Whichever comes first is the beginning: with the answer the input is the model's, and
/// the host tells it to nobody again.
fn turn_begins(s: &Session, method: Option<&str>, message: &Value, ran: bool) -> bool {
    match method {
        None => !ran && codex_ref(&s.codex).is_some_and(|link| link.active_turn.is_some()),
        Some("turn/started") => whose(s, message.get("params").unwrap_or(&Value::Null)).is_some_and(|(whose, _)| whose == Whose::Main),
        _ => false,
    }
}

fn response(shared: &Shared, s: &mut Session, id: &Value, message: &Value, cwd: &str) {
    let Some(rpc_id) = id.as_i64() else { return };
    let Some(link) = codex_mut(&mut s.codex) else { return };
    let Some(pending) = link.pending.remove(&rpc_id) else { return };
    let failed = message.get("error").map(|e| e.get("message").and_then(Value::as_str).unwrap_or("error").to_string());
    match pending {
        Pending::Init => {
            let _ = send(link, json!({"method": "initialized"}), None);
            let (mode, resumed) = (s.mode, s.codex_thread.clone());
            let _ = match resumed {
                Some(thread) => goal::open(s, &thread),
                None => rpc(codex_mut(&mut s.codex).unwrap(), "thread/start", thread_params(mode, cwd, None), Pending::ThreadStart, None),
            };
        }
        Pending::ThreadStart | Pending::ThreadResume => {
            if let Some(thread) = message.pointer("/result/thread/id").and_then(Value::as_str) {
                s.holds(thread);
                offers::opened(s, &message["result"]);
                if let Some(link) = codex_mut(&mut s.codex) {
                    link.ready = true;
                    let _ = rpc(link, "account/rateLimits/read", json!({"excludeResetCreditDetails": true}), Pending::RateLimits, None);
                    offers::ask(link, cwd);
                }
                goal::opened(shared, s, thread);
            } else if let Some(reason) = failed {
                // its own words (a provider that is no longer configured, a thread it cannot find) are said in the record, and the wait of the start ends here (`M25-P35`)
                record(s, &start_words::refused(&reason, s.codex_thread.is_some()));
                if !goal::not_opened(s) {
                    if let Some(link) = codex_mut(&mut s.codex) { link.refused = true; }
                }
            }
        }
        Pending::Anew(asked) => anew::opened(s, asked, message),
        Pending::Goal(step) => goal::answered(s, step, &message["result"], failed, cwd),
        Pending::Models if failed.is_none() => offers::models(s, &message["result"]),
        Pending::Skills if failed.is_none() => offers::skills(s, &message["result"]),
        Pending::Models | Pending::Skills => {}
        Pending::RateLimits => {
            if failed.is_none() {
                if let Some(res) = message.get("result") {
                    let key = crate::quota::session_key(s.provider, s.account.as_deref());
                    crate::quota::observe_codex(&key, res);
                }
            }
        }
        Pending::Interrupt => {
            if let Some(reason) = failed {
                record(s, &format!("[error] the turn was not stopped: {reason}"));
            }
        }
        Pending::Compact(asked) => {
            for rid in asked {
                s.advance_input(&rid, if failed.is_some() { InputState::Failed } else { InputState::Observed });
            }
            if let Some(reason) = failed {
                record(s, &format!("[error] the conversation was not made shorter: {reason}"));
                if let Some(link) = codex_mut(&mut s.codex) { link.compacting = false; }
                s.set_busy(false);
                let _ = go_on(s);
            }
        }
        Pending::Steer(rid, text, pictures) if failed.is_some() => {
            // the turn ended before the steer arrived and the provider refused it, so nothing was
            // applied: the input starts a turn of its own (and is still never sent twice)
            let (thread, mode, choice) = (s.codex_thread.clone().unwrap_or_default(), s.mode, offers::chosen(s));
            if let Some(link) = codex_mut(&mut s.codex) {
                link.active_turn = None;
                let input = after_turn::items(&text, &pictures);
                if start_turn(link, mode, choice, &thread, input, Pending::Turn(rid.clone()), None).is_err() {
                    s.advance_input(&rid, InputState::Failed);
                } else {
                    s.set_busy(true);
                }
            }
        }
        Pending::Turn(rid) => match failed {
            None => {
                if let Some((turn, link)) = message.pointer("/result/turn/id").and_then(Value::as_str).zip(codex_mut(&mut s.codex)) { link.active_turn = Some(turn.to_string()); }
                s.advance_input(&rid, InputState::Observed);
            }
            Some(reason) => {
                s.set_busy(false);
                s.advance_input(&rid, InputState::Failed);
                record(s, &format!("[input refused] {reason}"));
                crate::hooks::opening_went(shared, s, false); // (a hand-over that this input had goes with the next one, M36-P02)
                let _ = go_on(s);
                crate::calls::flush_deferred(s);
            }
        },
        Pending::Steer(rid, text, _) => match failed {
            None => {
                s.peer_turn.merge_steered_turn();
                if let Some(link) = codex_mut(&mut s.codex) {
                    after_turn::steered(link, rid.clone(), text);
                    if let Some(turn) = message.pointer("/result/turn/id").and_then(Value::as_str) { link.active_turn = Some(turn.to_string()); }
                }
                s.advance_input(&rid, InputState::Observed);
            }
            Some(reason) => { s.advance_input(&rid, InputState::Failed); record(s, &format!("[input refused] {reason}")); }
        },
    }
}

fn server_request(s: &mut Session, id: Value, method: &str, params: &Value) -> bool {
    let who = whose(s, params).and_then(|(whose, _)| codex_ref(&s.codex)?.threads.who(whose, params));
    let Some(link) = codex_mut(&mut s.codex) else { return false };
    let approval = matches!(method, "item/commandExecution/requestApproval" | "item/fileChange/requestApproval");
    if approval {
        if lines::has_cut(params) {
            // a person is never asked to approve what the reader had to cut
            let _ = send(link, json!({"id": id, "error": {"code": -32000, "message": "request too large"}}), None);
            return false;
        }
        let prompt = if method.ends_with("commandExecution/requestApproval") {
            format!("run: {}", params.get("command").and_then(Value::as_str).unwrap_or("a command"))
        } else {
            let reason = params.get("reason").and_then(Value::as_str).map(|r| format!(": {r}")).unwrap_or_default();
            format!("change files{reason}")
        };
        let prompt = who.map_or(prompt.clone(), |who| format!("{who}: {prompt}")); // (the answer goes to this request, whichever thread asks: its number is of the whole program)
        if link.approval_map.values().any(|known| *known == id) {
            return false; // the provider repeated a request id: one approval, never two
        }
        if s.approvals.len() >= MAX_APPROVALS {
            // more than a person can answer: refuse to the provider instead of holding it
            let _ = send(link, json!({"id": id, "error": {"code": -32000, "message": "too many pending approvals"}}), None);
            return false;
        }
        let shown = sanitize(&prompt);
        let shown = if shown.chars().count() > MAX_PROMPT { format!("{}…", shown.chars().take(MAX_PROMPT - 1).collect::<String>()) } else { shown };
        if s.mode == "auto" {
            if send(link, json!({"id": id, "result": {"decision": "accept"}}), None).is_ok() {
                record(s, &format!("[auto-allowed] {shown}")); // a turn in this mode is told never to ask; when it asks all the same, no window comes up
            }
            return false;
        }
        s.approval_counter += 1;
        let number = s.approval_counter;
        link.approval_map.insert(number, id);
        s.add_approval(number, shown);
        true
    } else {
        // tokens, tools, attestations, elicitations and permission grants are not supplied by this client
        let _ = send(link, json!({"id": id, "error": {"code": -32601, "message": "unsupported by this client"}}), None);
        false
    }
}

fn flush(s: &mut Session, item: &str, is_agent_msg: bool) {
    let item = clip(item, 128);
    let item = item.as_str();
    let rest = codex_mut(&mut s.codex).and_then(|l| l.buffers.remove(item)).unwrap_or_default();
    if !rest.is_empty() {
        record_agent(s, rest.trim_end_matches('\r'), is_agent_msg);
    }
}

/// Writes out every line that has no end yet: the conversation goes on in another one, and what follows is not of it.
pub(super) fn flush_all(s: &mut Session) {
    let mut open: Vec<(String, String)> = codex_mut(&mut s.codex)
        .map(|link| {
            link.streamed.clear();
            link.buffers.drain().collect()
        })
        .unwrap_or_default();
    open.sort();
    for (_, rest) in open.into_iter().filter(|(_, rest)| !rest.is_empty()) {
        record_agent(s, rest.trim_end_matches('\r'), false);
    }
}

fn delta(s: &mut Session, item: &str, text: &str, is_agent_msg: bool) {
    let item = clip(item, 128);
    let item = item.as_str();
    let Some(link) = codex_mut(&mut s.codex) else { return };
    let whole = format!("{}{}", link.buffers.get(item).map(String::as_str).unwrap_or(""), text);
    let mut parts: Vec<&str> = whole.split('\n').collect();
    let mut rest = parts.pop().unwrap_or("").to_string();
    // a partial line is kept only up to one record (half of one for what the agent says, so that the piece that takes it over the bound is not cut); a longer one is written out now
    let mut lines: Vec<String> = parts.into_iter().map(|p| p.trim_end_matches('\r').to_string()).collect();
    if rest.len() >= if is_agent_msg { MAX_SAID / 2 } else { MAX_RECORD } {
        lines.push(std::mem::take(&mut rest));
    }
    link.buffers.insert(item.to_string(), rest);
    if link.buffers.len() > MAX_OPEN_ITEMS {
        // too many items with an open line: write out every partial line and start again
        lines.extend(link.buffers.drain().map(|(_, partial)| partial).filter(|partial| !partial.is_empty()));
    }
    for line in lines {
        record_agent(s, &line, is_agent_msg);
    }
}

/// Whose the message is, and the number of the main thread.
fn whose(s: &Session, params: &Value) -> Option<(Whose, Option<String>)> {
    let link = codex_ref(&s.codex)?;
    let main = s.codex_thread.clone();
    Some((link.threads.whose(main.as_deref(), link.active_turn.as_deref(), |thread| before(&s.earlier, thread), params), main))
}

/// Whether the session went on from the conversation `thread`.
fn before(earlier: &[crate::kept::Earlier], thread: &str) -> bool {
    earlier.iter().any(|one| one.provider == "codex" && one.conversation == thread)
}

/// Sorts a notification (M36-P05): true when the turn of the main thread is over.
fn notification(s: &mut Session, method: &str, params: &Value) -> bool {
    let Some((whose, main)) = whose(s, params) else { return false };
    let now = crate::session::now_secs();
    if method == "thread/tokenUsage/updated" {
        crate::tokens::observe_codex(&s.id, method, params, whose == Whose::Main);
    }
    if matches!(method, "item/started" | "item/completed" | "thread/started") {
        let earlier = &s.earlier;
        let line = codex_mut(&mut s.codex).and_then(|link| link.threads.names(main.as_deref(), |thread| before(earlier, thread), params, now));
        after_turn::follows(s, line);
    }
    match whose {
        Whose::Main => return main_says(s, method, params),
        _ if method == "serverRequest/resolved" => resolved(s, params),
        // what the conversation before left running is told to this one by the host alone: its own thread is asked nothing more
        Whose::Holder if method == "item/completed" && params.pointer("/item/type").is_some_and(|kind| kind == "commandExecution") => after_turn::command_ended(s, params, false),
        Whose::Holder => {}
        Whose::Agent | Whose::Unknown => {
            let line = codex_mut(&mut s.codex).and_then(|link| link.threads.hears(method, params, main.as_deref(), now));
            after_turn::follows(s, line);
        }
    }
    false
}

/// A question was answered, or is asked no more.
fn resolved(s: &mut Session, params: &Value) {
    if let (Some(link), Some(resolved)) = (codex_mut(&mut s.codex), params.get("requestId")) {
        let numbers: Vec<i64> = link.approval_map.iter().filter(|(_, v)| *v == resolved).map(|(n, _)| *n).collect();
        for number in numbers {
            link.approval_map.remove(&number);
            s.approvals.retain(|(n, _)| *n != number);
        }
    }
}

/// A notification of the main thread, or of the program as a whole.
fn main_says(s: &mut Session, method: &str, params: &Value) -> bool {
    let text = |p: &str| params.pointer(p).and_then(Value::as_str).unwrap_or("").to_string();
    match method {
        "item/agentMessage/delta" | "item/commandExecution/outputDelta" => {
            let item_id = text("/itemId");
            let raw = text("/delta");
            let shown = lines::shown(&raw);
            let is_agent = method == "item/agentMessage/delta";
            if !is_agent && !shown.is_empty() {
                if let Some(link) = codex_mut(&mut s.codex) {
                    if link.streamed.len() >= MAX_OPEN_ITEMS {
                        link.streamed.clear();
                    }
                    link.streamed.insert(clip(&item_id, 128));
                }
            }
            delta(s, &item_id, &shown, is_agent);
        }
        "item/started" => match text("/item/type").as_str() {
            SHORTER => {
                if let Some(link) = codex_mut(&mut s.codex) { link.threads.shorter(None, true); }
            }
            "userMessage" => after_turn::heard(s, &params["item"]),
            "commandExecution" => {
                record_text(s, "$ ", &text("/item/command"));
                if let Some(link) = codex_mut(&mut s.codex) {
                    link.commands.started(&text("/item/id"), &text("/item/command"), crate::session::now_secs());
                }
            }
            "fileChange" => {
                let count = params.pointer("/item/changes").and_then(Value::as_array).map_or(0, Vec::len);
                record(s, &format!("[patch] {count} change(s)"));
            }
            "mcpToolCall" => {
                let srv = clip(&sanitize(&text("/item/server")), 24);
                let tool = clip(&sanitize(&text("/item/tool")), 40);
                record(s, &format!("[tool] mcp__{srv}__{tool}"));
                if srv == "lico" && tool == "send" {
                    if let (Some(to), Some(txt)) = (
                        params.pointer("/item/arguments/to").and_then(Value::as_str),
                        params.pointer("/item/arguments/text").and_then(Value::as_str),
                    ) {
                        let first = sanitize(txt.lines().find(|l| !l.trim().is_empty()).unwrap_or(""));
                        if !to.is_empty() && !first.is_empty() {
                            record(s, &format!("> [to {}] {}", crate::transfer::id7(&sanitize(to)), clip(&first, 240)));
                        }
                    }
                }
            }
            _ => {}
        },
        "item/completed" => {
            let item_type = text("/item/type");
            flush(s, &text("/item/id"), item_type == "agentMessage");
            match item_type.as_str() {
                SHORTER => {
                    record(s, crate::tokens::COMPACTED);
                    if let Some(link) = codex_mut(&mut s.codex) {
                        link.threads.shorter(None, false);
                        link.commands.shorter();
                    }
                }
                "userMessage" => after_turn::heard(s, &params["item"]),
                "commandExecution" => {
                    let item_id = text("/item/id");
                    let was_streamed = codex_mut(&mut s.codex).is_some_and(|l| l.streamed.remove(&clip(&item_id, 128)));
                    if !was_streamed {
                        if let Some(agg) = params.pointer("/item/aggregatedOutput").and_then(Value::as_str).filter(|agg| !agg.is_empty()) {
                            let shown = lines::shown(agg);
                            if !shown.is_empty() {
                                delta(s, &item_id, &shown, false);
                                flush(s, &item_id, false);
                            }
                        }
                    }
                    let exit = params.pointer("/item/exitCode").and_then(Value::as_i64);
                    record(s, &exit.map_or("[exit unknown]".to_string(), |code| format!("[exit {code}]")));
                    after_turn::command_ended(s, params, true);
                }
                "mcpToolCall" => {
                    let is_err = params.pointer("/item/error").is_some_and(|v| !v.is_null())
                        || params.pointer("/item/result/isError") == Some(&Value::Bool(true));
                    if is_err {
                        record(s, "[tool error]");
                    }
                    let out = params
                        .pointer("/item/error/message")
                        .and_then(Value::as_str)
                        .or_else(|| params.pointer("/item/result/content/0/text").and_then(Value::as_str))
                        .unwrap_or("");
                    if !out.is_empty() {
                        record_text(s, "> ", out);
                    }
                }
                _ => {}
            }
        }
        "turn/started" => {
            if let Some(link) = codex_mut(&mut s.codex) {
                link.active_turn = params.pointer("/turn/id").and_then(Value::as_str).map(str::to_string);
                link.threads.turn_began();
            }
            s.set_busy(true);
            record(s, "[turn started]");
        }
        "turn/completed" => {
            crate::tokens::observe_codex(&s.id, method, params, true);
            if text("/turn/status") == "completed" { s.model_answered(); } // (before a choice that waited is taken)
            after_turn::over(s, &text("/turn/status"));
            s.set_busy(false);
            record(s, &format!("[turn {}]", text("/turn/status")));
            s.mark_finished();
            let _ = go_on(s);
            return true;
        }
        "thread/tokenUsage/updated" => {
            if let Some(link) = codex_mut(&mut s.codex) {
                if link.threads.asked(None) { link.commands.answered(); }
            }
        }
        "account/rateLimits/updated" => {
            let key = crate::quota::session_key(s.provider, s.account.as_deref());
            crate::quota::observe_codex(&key, params);
        }
        "thread/goal/updated" => goal::said(s, &params["goal"]),
        "thread/goal/cleared" => goal::said(s, &Value::Null),
        "error" => record_text(s, "[error] ", &text("/error/message")),
        "serverRequest/resolved" => resolved(s, params),
        _ => {} // thread state and everything else is not shown
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_shared::{world, ONE};

    /// An answer of an agent goes with the first input of a new conversation, behind the hand-over. When the program has taken that input, the host may end at any moment: either both stand on the disk still, or
    /// the conversation that has them is the one of the session.
    #[test]
    fn the_answer_of_an_agent_and_the_hand_over_are_let_go_of_together_when_the_first_turn_is_taken() {
        let w = world(&[ONE]);
        let session = crate::core::find(&w.shared, ONE).unwrap();
        let words = crate::ipc::smooth::place(&w.shared, ONE).unwrap();
        std::fs::create_dir_all(words.parent().unwrap()).unwrap();
        std::fs::write(&words, "3\nthe hand-over\n").unwrap();
        std::fs::write(words.with_extension("given"), "7").unwrap();
        let answer = json!({"who": "agent one", "thread": "a1", "status": "completed", "text": "done", "words": "done", "told": "a-1", "quiet": false});
        crate::agent_answers::keep(&w.shared, ONE, std::slice::from_ref(&answer));
        w.with(ONE, |s| {
            let (a, b) = std::io::pipe().unwrap();
            let mut link = super::super::served::link(std::sync::mpsc::sync_channel(8).0, lico_procs::pipes(b, a).0, None, "/w".into());
            link.threads = super::super::threads::Threads::after(&[answer], true, |_| true);
            link.pending.insert(5, Pending::Turn("a-1".into()));
            s.codex = Some(Box::new(link));
            (s.state, s.agent_pid, s.provider, s.codex_thread, s.begins_anew) = (crate::session::State::Running, 7, "codex", Some("new".into()), true);
            s.track_input("a-1");
        });
        let stand = || (words.exists(), !crate::agent_answers::kept(&w.shared, ONE).is_empty(), w.with(ONE, |s| s.begins_anew));
        handle_message(&w.shared, &session, 7, &json!({"method": "turn/started", "params": {"threadId": "a1", "turn": {"id": "of-an-agent"}}}), "/w");
        assert_eq!(stand(), (true, true, true), "the turn of an agent takes nothing up");
        handle_message(&w.shared, &session, 7, &json!({"id": 5, "result": {"turn": {"id": "t1"}}}), "/w");
        assert_eq!(stand(), (false, false, false), "the input is the model's: the conversation that has it is the one a later start takes up");
    }

    /// Codex says in its answer to `turn/start` that it does not take the input. The hand-over that went with it was read by nobody: the next input has it, in the words for the program that goes on.
    #[test]
    fn a_turn_that_is_refused_leaves_the_hand_over_for_the_next_input() {
        let w = world(&[ONE]);
        let session = crate::core::find(&w.shared, ONE).unwrap();
        let words = crate::ipc::smooth::place(&w.shared, ONE).unwrap();
        std::fs::create_dir_all(words.parent().unwrap()).unwrap();
        std::fs::write(&words, "3\nfor a later one").unwrap();
        std::fs::write(words.with_extension("same"), "7\nfor the one that runs").unwrap();
        w.with(ONE, |s| {
            let (a, b) = std::io::pipe().unwrap();
            let mut link = super::super::served::link(std::sync::mpsc::sync_channel(8).0, lico_procs::pipes(b, a).0, None, "/w".into());
            link.pending.insert(5, Pending::Turn("r1".into()));
            s.codex = Some(Box::new(link));
            (s.state, s.agent_pid, s.provider, s.codex_thread, s.begins_anew) = (crate::session::State::Running, 7, "codex", Some("new".into()), true);
            s.track_input("r1");
        });
        let next = || w.with(ONE, |s| crate::hooks::opening(&w.shared, s, "go on"));
        assert_eq!(next().as_deref(), Some("for the one that runs"));
        w.with(ONE, |s| crate::hooks::opening_went(&w.shared, s, true));
        assert_eq!(next(), None, "it went with the input");
        handle_message(&w.shared, &session, 7, &json!({"id": 5, "error": {"message": "no"}}), "/w");
        assert_eq!(next().as_deref(), Some("for the one that runs"));
        assert!(words.exists() && w.with(ONE, |s| s.begins_anew));
    }

    fn feed_codex(messages: &[Value]) -> Vec<String> {
        let w = world(&[ONE]);
        let session = crate::core::find(&w.shared, ONE).unwrap();
        w.with(ONE, |s| {
            let (a, b) = std::io::pipe().unwrap();
            let link = super::super::served::link(std::sync::mpsc::sync_channel(8).0, lico_procs::pipes(b, a).0, None, "/w".into());
            s.codex = Some(Box::new(link));
            (s.state, s.agent_pid, s.provider, s.codex_thread) = (crate::session::State::Running, 7, "codex", Some("main".into()));
        });
        for msg in messages {
            handle_message(&w.shared, &session, 7, msg, "/w");
        }
        w.with(ONE, |s| s.window_after(-1).into_iter().map(|(_, b)| String::from_utf8(b).unwrap()).collect())
    }

    #[test]
    fn command_aggregated_output_is_recorded_when_no_output_delta_was_streamed() {
        let started = json!({"method": "item/started", "params": {"item": {"id": "c1", "type": "commandExecution", "command": "echo hi"}}});
        let trailing = json!({"method": "item/completed", "params": {"item": {"id": "c1", "type": "commandExecution", "exitCode": 0, "aggregatedOutput": "line1\r\n[turn completed]\n"}}});
        assert_eq!(feed_codex(&[started.clone(), trailing]), ["$ echo hi", "line1", "[agent] [turn completed]", "[exit 0]"]);

        let no_nl = json!({"method": "item/completed", "params": {"item": {"id": "c1", "type": "commandExecution", "exitCode": 2, "aggregatedOutput": "alpha\nbeta"}}});
        assert_eq!(feed_codex(&[started, no_nl]), ["$ echo hi", "alpha", "beta", "[exit 2]"]);
    }

    #[test]
    fn command_aggregated_output_is_deduplicated_against_streamed_output_delta() {
        let started = json!({"method": "item/started", "params": {"item": {"id": "c2", "type": "commandExecution", "command": "ls"}}});
        let delta_nl = json!({"method": "item/commandExecution/outputDelta", "params": {"itemId": "c2", "delta": "a.txt\n"}});
        let done = json!({"method": "item/completed", "params": {"item": {"id": "c2", "type": "commandExecution", "exitCode": 0, "aggregatedOutput": "a.txt\n"}}});
        assert_eq!(feed_codex(&[started.clone(), delta_nl, done.clone()]), ["$ ls", "a.txt", "[exit 0]"]);

        // Empty outputDelta must not suppress aggregatedOutput.
        let empty_delta = json!({"method": "item/commandExecution/outputDelta", "params": {"itemId": "c2", "delta": ""}});
        assert_eq!(feed_codex(&[started.clone(), empty_delta, done]), ["$ ls", "a.txt", "[exit 0]"]);

        // Missing, null, or empty aggregatedOutput emits only start and exit lines.
        for agg in [None, Some(Value::Null), Some(json!(""))] {
            let mut item = json!({"id": "c2", "type": "commandExecution", "exitCode": 0});
            if let Some(v) = agg {
                item["aggregatedOutput"] = v;
            }
            assert_eq!(feed_codex(&[started.clone(), json!({"method": "item/completed", "params": {"item": item}})]), ["$ ls", "[exit 0]"]);
        }
    }
}

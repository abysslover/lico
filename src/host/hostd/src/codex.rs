//! The Codex app-server adapter: one provider process per session, JSON lines on its
//! standard input and output. Provider messages become one-line host records and
//! approvals (the rules of `lico_protocol/codex_mapping.py`, which this must match);
//! host inputs become exactly one `turn/start` or `turn/steer` per request id; a provider
//! that goes away is reported as disconnected, never as idle.

use serde_json::{json, Value};
use lico_os::Bare as _;
use std::any::Any;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

mod anew;
mod after_turn;
mod start_words;
mod goal;
mod left_running;
mod offers;
mod served;
use after_turn::go_on;

use crate::core::{self, Shared};
use crate::session::{InputState, Session, State, MAX_APPROVALS};
use lico_text::{clip, lines, sanitize};

const MAX_PROVIDER_LINE: usize = 256 * 1024;
const MAX_RECORD: usize = 4096;
/// The longest line of what the agent says: a paragraph is one line, and what is over the bound is nowhere to be seen (`M31-P07q`; it was `MAX_RECORD`).
const MAX_SAID: usize = lico_core::wire::MAX_INPUT_TEXT;
const MAX_PROMPT: usize = 200;
const MAX_OPEN_ITEMS: usize = 64; // partial lines kept at once
const READY_WAIT: Duration = Duration::from_secs(10);

enum Pending {
    Init,
    ThreadStart,
    ThreadResume,
    RateLimits,
    Models, // `model/list` (M25-P14): what the program offers for the model and the effort of a session
    Skills, // `skills/list` (M31-P07y)
    Turn(String),
    Compact(Vec<String>), // `thread/compact/start` (M31-P07v): every request it answers
    Interrupt, // `turn/interrupt` (M31-P07r): the turn's own end says what came of it
    Steer(String, String, Vec<String>), // request id, its text and its pictures (data addresses): a refused steer starts a turn instead
    Anew(anew::Asked), // `thread/start` in a program that runs: the conversation goes on in an empty context
    Goal(goal::Step), // `thread/goal/*` and `thread/settings/update` (M31-P13)
}

pub struct Link {
    tx: SyncSender<crate::program::Out>,
    pipes: lico_procs::Pipes,
    key: Option<String>, // of the tool connection of this process
    cwd: String,
    pub active_turn: Option<String>,
    shorten: Vec<String>, // `/compact` was asked for while a turn runs (the request ids): sent when the turn ends, as the program would end the turn for it (measured with 0.179.0)
    compacting: bool, // the program was asked to make the conversation shorter and has not ended that turn: it takes no words into it
    held: Vec<(String, String)>, // the inputs of that time (request id and text): sent when it ends
    held_pictures: HashMap<String, Vec<String>>, // and their pictures
    next_rpc: i64,
    pending: HashMap<i64, Pending>,
    pub approval_map: HashMap<i64, Value>,
    buffers: HashMap<String, String>,
    commands: left_running::Commands,
    pub ready: bool,
    goal_waits: bool, // a goal at work was paused while the conversation is opened (M31-P13)
    refused: bool, // the program answered the thread it was asked for with an error: it will not go on (`M25-P35`)
}

/// The link of the session, kept in the session as an `Any` so that the session names no adapter (`program`).
fn codex_ref(slot: &Option<Box<dyn Any + Send>>) -> Option<&Link> {
    slot.as_deref().and_then(|l| l.downcast_ref())
}

fn codex_mut(slot: &mut Option<Box<dyn Any + Send>>) -> Option<&mut Link> {
    slot.as_deref_mut().and_then(|l| l.downcast_mut())
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

pub fn note(s: &mut Session, line: &str) {
    record(s, line);
}

fn record(s: &mut Session, line: &str) {
    s.append(clip(&sanitize(line), MAX_RECORD).into_bytes());
}

/// A record line of `prefix` and `text`; the note of a text the reader cut is a line of its own.
fn record_text(s: &mut Session, prefix: &str, text: &str) {
    for line in lines::with_note(prefix, text) {
        record(s, &line);
    }
}

/// A line of what the agent said or a command printed: tagged when it begins like a record of the host (see `leads`).
fn record_agent(s: &mut Session, line: &str, is_agent_msg: bool) {
    if is_agent_msg {
        s.peer_turn.push_line(line);
    }
    s.append(lico_text::leads::agent_record(line, if is_agent_msg { MAX_SAID } else { MAX_RECORD }).into_bytes());
}

// ------------------------------------------------------------------- sending
fn send(link: &Link, line: Value, request_id: Option<String>) -> Result<(), &'static str> {
    match link.tx.try_send((line.to_string(), request_id)) {
        Ok(()) => Ok(()),
        Err(mpsc::TrySendError::Full(_)) => Err("busy"),
        Err(mpsc::TrySendError::Disconnected(_)) => Err("session_disconnected"),
    }
}

fn rpc(link: &mut Link, method: &str, params: Value, pending: Pending, request_id: Option<String>) -> Result<(), &'static str> {
    link.next_rpc += 1;
    let id = link.next_rpc;
    send(link, json!({"id": id, "method": method, "params": params}), request_id)?;
    link.pending.insert(id, pending);
    Ok(())
}

/// What a mode lets a turn do: the approval policy, and the sandbox policy the turn runs under. The mode lives in the turns and never in the thread: a thread
/// that starts or resumes with a sandbox that can write makes Codex trust the folder it was given, and then the folder's own `.codex/config.toml` (MCP servers,
/// notify, hooks, model providers) runs as the owner's own settings (Codex 0.164.0). A turn-level override does not do that, so every thread is `read-only`.
/// Auto: nothing asks and nothing is sandboxed (owner rule of 2026-10-25). Default: the provider asks, and a command runs read-only.
fn turn_settings(mode: &str) -> (&'static str, Value) {
    if mode == "default" {
        ("untrusted", json!({"type": "readOnly"}))
    } else {
        ("never", json!({"type": "dangerFullAccess"}))
    }
}

/// The parameters of `thread/start`, or of `thread/resume` when `thread` is given.
fn thread_params(mode: &str, cwd: &str, thread: Option<&str>) -> Value {
    let mut params = json!({"cwd": cwd, "approvalPolicy": turn_settings(mode).0, "sandbox": "read-only", "approvalsReviewer": "user"});
    if let Some(thread) = thread {
        params["threadId"] = json!(thread);
        params["excludeTurns"] = json!(true);
    }
    params
}

/// A `turn/start` with the settings of the session's mode and the person's choice of model and effort (`ipc/choices.rs`: the program keeps what a turn is given "for this turn and the
/// ones after it"). The one place that starts a turn, so none can start without them.
fn start_turn(link: &mut Link, mode: &str, choice: (Option<String>, Option<String>), thread: &str, input: Value, pending: Pending, request_id: Option<String>) -> Result<(), &'static str> {
    let (policy, sandbox) = turn_settings(mode);
    let mut params = json!({"threadId": thread, "input": input, "approvalPolicy": policy, "sandboxPolicy": sandbox});
    if let Some(model) = choice.0 {
        params["model"] = json!(model);
    }
    if let Some(effort) = choice.1 {
        params["effort"] = json!(effort);
    }
    rpc(link, "turn/start", params, pending, request_id)
}

/// One host input becomes one provider turn, or steers the turn that is running.
pub fn send_input(s: &mut Session, request_id: &str, text: &str, pictures: Vec<String>) -> Result<(), &'static str> {
    if !codex_ref(&s.codex).ok_or("session_disconnected")?.ready {
        return Err("busy");
    }
    match pictures.is_empty().then(|| goal::take(s, request_id, text)).flatten() {
        Some(done) => done,
        None => words(s, request_id, text, pictures),
    }
}

/// The words of an input as they stand, for the agent.
fn words(s: &mut Session, request_id: &str, text: &str, pictures: Vec<String>) -> Result<(), &'static str> {
    let thread = s.codex_thread.clone().ok_or("busy")?;
    let (mode, choice) = (s.mode, offers::chosen(s));
    let link = codex_mut(&mut s.codex).ok_or("session_disconnected")?;
    if crate::session::compacts(text) {
        link.shorten.push(request_id.to_string());
        return go_on(s);
    }
    if link.compacting {
        link.held.push((request_id.to_string(), text.to_string()));
        link.held_pictures.insert(request_id.to_string(), pictures);
        return Ok(());
    }
    let input = after_turn::items(text, &pictures);
    match link.active_turn.clone() {
        Some(turn) => rpc(link, "turn/steer", json!({"threadId": thread, "expectedTurnId": turn, "input": input}), Pending::Steer(request_id.to_string(), text.to_string(), pictures), Some(request_id.to_string())),
        None => {
            start_turn(link, mode, choice, &thread, input, Pending::Turn(request_id.to_string()), Some(request_id.to_string()))?;
            s.set_busy(true); // from here on: a `/compact` that follows at once waits for this turn
            Ok(())
        }
    }
}

/// A host approval answer becomes the provider's decision for exactly that request.
pub fn answer(s: &mut Session, number: i64, allow: bool) -> Result<(), &'static str> {
    let link = codex_mut(&mut s.codex).ok_or("session_disconnected")?;
    let request_id = link.approval_map.get(&number).cloned().ok_or("unknown_approval")?;
    let decision = if allow { "accept" } else { "decline" };
    send(link, json!({"id": request_id, "result": {"decision": decision}}), None)?;
    link.approval_map.remove(&number);
    Ok(())
}

/// Ends the turn that runs; the program then says `turn/completed` with the status `interrupted`. A turn that was asked for and has not begun has no number yet: `busy`.
fn interrupt(s: &mut Session) -> Result<(), &'static str> {
    let thread = s.codex_thread.clone().ok_or("busy")?;
    let link = codex_mut(&mut s.codex).ok_or("session_disconnected")?;
    let turn = link.active_turn.clone().ok_or("busy")?;
    goal::stop(s, &thread)?;
    let link = codex_mut(&mut s.codex).ok_or("session_disconnected")?;
    rpc(link, "turn/interrupt", json!({"threadId": thread, "turnId": turn}), Pending::Interrupt, None)
}

// ----------------------------------------------------------------- the process
fn spawn_provider(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Result<(), &'static str> {
    let (session_id, generation, bound, purged) = {
        let s = session.lock().unwrap();
        (s.id.clone(), s.generation, s.account.clone(), s.purged)
    };
    if purged {
        return Err("busy"); // a deleted session gets no workspace and no process
    }
    let remote_acct = bound
        .as_deref()
        .and_then(|acc| crate::accounts::of(shared).lock().unwrap().ssh_host(acc).map(|h| (acc.to_string(), h)));
    let mut mcp_key: Option<String> = None;
    let (mut command, cwd): (Command, String) = if let Some((account, host)) = remote_acct {
        let remote_cwd = crate::ssh_remote::ensure_remote_workspace(shared, &host, session)?;
        let cmd = crate::ssh_remote::remote_codex_command(shared, &host, &account, &remote_cwd)?;
        (cmd, remote_cwd)
    } else {
        let workspace = crate::folders::working_dir(shared, session)?;
        let acct_homes = match &bound {
            Some(account) => Some(crate::accounts::of(shared).lock().unwrap().homes(account).ok_or("busy")?),
            None => None,
        };
        let attach_mcp = shared.cfg.codex_args.first().map(String::as_str) == Some("app-server")
            || shared.cfg.codex_args.iter().any(|a| a == "--lico-mcp");
        let issued = if attach_mcp {
            crate::handoff::inbox(&shared.cfg.handoff_dir, &session_id).map_err(|_| "busy")?;
            Some(crate::tools::issue_codex(shared, &session_id, generation)?)
        } else {
            None
        };
        let mut command = Command::new(lico_os::resolve_program(&shared.cfg.codex));
        for arg in &shared.cfg.codex_args {
            if arg != "--lico-mcp" {
                command.arg(arg);
            }
        }
        command.current_dir(&workspace).env_bare();
        for key in ["PATH", "LANG"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        command.env("LICO_SESSION", &session_id); // the id of its own session, so that what the program starts can name the session it runs in (`M31-P04`): a name of Lico's own, nothing of the host
        if let Some((key, port, bearer)) = issued {
            command
                .arg("-c")
                .arg(format!("mcp_servers.lico.url=\"http://127.0.0.1:{port}/mcp\""))
                .arg("-c")
                .arg("mcp_servers.lico.bearer_token_env_var=\"LICO_MCP_TOKEN\"")
                .arg("-c")
                .arg("shell_environment_policy.exclude=[\"LICO_MCP_TOKEN\"]")
                .env("LICO_MCP_TOKEN", bearer)
                .env("NO_PROXY", "127.0.0.1,localhost,::1")
                .env("no_proxy", "127.0.0.1,localhost,::1");
            mcp_key = Some(key);
            if let Some(words) = start_words::setting(session.lock().unwrap().settings.cwd.is_some(), acct_homes.as_ref().map(|h| h.provider_home.as_path())) {
                command.arg("-c").arg(words); // where the person decides (M31-P15)
            }
        }
        match acct_homes {
            // a session bound to an account sees only that account's private home: its own HOME and its own provider home
            Some(homes) => {
                command.env_home(&homes.home).env(homes.variable, homes.provider_home).envs(bound.as_deref().map(|account| crate::account_keys::given(shared, account)).unwrap_or_default());
            }
            // a session without an account keeps the host's own provider home (the owner's, as before accounts existed), and is given three names of the desktop session
            // with it, when the host has them (`M31-P01`, as a session of Claude Code: the runtime folder of the login, the session bus, the socket of the ssh agent)
            None => {
                for key in ["HOME", "CODEX_HOME", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "SSH_AUTH_SOCK"] {
                    if let Some(value) = std::env::var_os(key) {
                        command.env(key, value);
                    }
                }
            }
        }
        crate::session_tmp::apply(shared, "codex", &session_id, &mut command);
        (command, workspace.to_string_lossy().to_string())
    };
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = match core::spawn_provider_process(command) {
        Ok(c) => c,
        Err(_) => {
            if let Some(ref k) = mcp_key {
                crate::tools::release(k);
            }
            return Err("busy");
        }
    };
    let pid = child.id();
    let (Some(stdout), Some(stdin)) = (child.stdout.take(), child.stdin.take()) else {
        unsafe { kill(-(pid as i32), 9) };
        let _ = child.wait();
        if let Some(ref k) = mcp_key {
            crate::tools::release(k);
        }
        return Err("busy");
    };
    let (pipes, input, output) = lico_procs::pipes(stdin, stdout);
    let (tx, rx) = mpsc::sync_channel(served::QUEUE);
    let mut link = served::link(tx, pipes, mcp_key.clone(), cwd.clone());
    let init = json!({"clientInfo": {"name": "lico", "title": "Lico", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {"experimentalApi": true}}); // `thread/settings/update` (M31-P13)
    if rpc(&mut link, "initialize", init, Pending::Init, None).is_err() {
        unsafe { kill(-(pid as i32), 9) };
        let _ = child.wait();
        if let Some(ref k) = mcp_key {
            crate::tools::release(k);
        }
        return Err("busy");
    }
    {
        let mut s = session.lock().unwrap();
        if s.purged {
            // the session was purged while this process started: it is stopped, never attached
            drop(s);
            unsafe { kill(-(pid as i32), 9) };
            let _ = child.wait();
            if let Some(ref k) = mcp_key {
                crate::tools::release(k);
            }
            return Err("busy");
        }
        s.agent_pid = pid;
        s.process_group = true;
        s.provider = "codex";
        s.codex = Some(Box::new(link));
        s.set_state(State::Running);
        if let Some(thread) = &resume {
            s.codex_thread = Some(thread.clone());
        }
        crate::tokens::on_codex_spawn(&s.id);
    }
    served::serve(shared, session, pid, mcp_key, cwd, rx, input, output);
    let deadline = Instant::now() + READY_WAIT;
    while Instant::now() < deadline {
        let (ready, refused) = codex_ref(&session.lock().unwrap().codex).map_or((false, false), |l| (l.ready, l.refused));
        if ready {
            return Ok(());
        }
        if refused {
            break;
        }
        if session.lock().unwrap().state != State::Running {
            return Err("busy");
        }
        thread::sleep(Duration::from_millis(5));
    }
    // never ready: the process is stopped and the session is left as it was before (disconnected to resume, nothing to create)
    let mut s = session.lock().unwrap();
    let refused = codex_ref(&s.codex).is_some_and(|l| l.refused);
    s.stop_process();
    s.codex = None;
    s.drop_program_approvals();
    s.set_state(if resume.is_some() { State::Disconnected } else { State::Exited });
    Err(if refused { "refused" } else { "busy" })
}

/// `refused` is told apart from `busy` inside this file only: a start of a session that the program refused, and a reconnect it refused, are `busy` for the caller at once (not after the wait).
fn outside(done: Result<(), &'static str>) -> Result<(), &'static str> {
    done.map_err(|code| if code == "refused" { "busy" } else { code })
}

pub fn start_with_resume(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Result<(), &'static str> {
    // a conversation the program will not resume still opens: disconnected, with what was said (seeded before the start) and the program's words; a start that it refused is `busy`
    let from_a_card = resume.is_some();
    match spawn_provider(shared, session, resume) {
        Err("refused") if from_a_card => Ok(()),
        done => outside(done),
    }
}

/// Bring a disconnected session back: a new provider process resumes the same thread, and
/// the execution generation moves on so every older target is stale.
pub fn resume(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
    let thread = {
        let s = session.lock().unwrap();
        if s.state != State::Disconnected {
            return Err("busy");
        }
        s.to_open()
    };
    outside(spawn_provider(shared, session, thread))?;
    let mut s = session.lock().unwrap();
    record(&mut s, "[provider reconnected]");
    Ok(())
}

// ------------------------------------------------------------------- messages
/// A line the reader could not hold, said in the record with its size, so that a person sees that the program said something there.
fn omitted(session: &Arc<Mutex<Session>>, pid: u32, bytes: usize) {
    let mut s = session.lock().unwrap();
    if s.agent_pid == pid {
        record(&mut s, &lines::omitted_line(bytes));
    }
}

fn handle_message(shared: &Shared, session: &Arc<Mutex<Session>>, pid: u32, message: &Value, cwd: &str) {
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
    let told = codex_mut(&mut s.codex).and_then(|link| link.commands.to_tell()).map(|words| (s.id.clone(), words));
    drop(s);
    crate::calls::deliver_peer_reply(shared, peer_done);
    if let Some((id, words)) = told {
        after_turn::tell(shared, &id, &words);
    }
    if let Some((is_approval, id, name, cwd)) = notify_event {
        if is_approval {
            crate::notify::on_approval_needed(shared, &id, name.as_deref(), cwd.as_deref());
        } else {
            crate::notify::on_turn_finished(shared, &id, name.as_deref(), cwd.as_deref());
        }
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
                s.codex_thread = Some(thread.to_string());
                crate::flags::mark_dirty();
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
                let _ = go_on(s);
                crate::calls::flush_deferred(s);
            }
        },
        Pending::Steer(rid, ..) => match failed {
            None => {
                s.peer_turn.merge_steered_turn();
                if let Some((turn, link)) = message.pointer("/result/turn/id").and_then(Value::as_str).zip(codex_mut(&mut s.codex)) { link.active_turn = Some(turn.to_string()); }
                s.advance_input(&rid, InputState::Observed);
            }
            Some(reason) => { s.advance_input(&rid, InputState::Failed); record(s, &format!("[input refused] {reason}")); }
        },
    }
}

fn server_request(s: &mut Session, id: Value, method: &str, params: &Value) -> bool {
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

fn notification(s: &mut Session, method: &str, params: &Value) -> bool {
    let text = |p: &str| params.pointer(p).and_then(Value::as_str).unwrap_or("").to_string();
    match method {
        "item/agentMessage/delta" | "item/commandExecution/outputDelta" => {
            delta(s, &text("/itemId"), &lines::shown(&text("/delta")), method == "item/agentMessage/delta")
        }
        "item/started" => match text("/item/type").as_str() {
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
                "contextCompaction" => record(s, crate::tokens::COMPACTED),
                "commandExecution" => {
                    let exit = params.pointer("/item/exitCode").and_then(Value::as_i64);
                    record(s, &exit.map_or("[exit unknown]".to_string(), |code| format!("[exit {code}]")));
                    after_turn::command_ended(s, &text("/item/id"), exit, &text("/item/aggregatedOutput"));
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
            }
            s.set_busy(true);
            record(s, "[turn started]");
        }
        "turn/completed" => {
            crate::tokens::observe_codex(&s.id, method, params);
            after_turn::over(s, &text("/turn/status"));
            s.set_busy(false);
            record(s, &format!("[turn {}]", text("/turn/status")));
            s.mark_finished();
            let _ = go_on(s);
            return true;
        }
        "thread/tokenUsage/updated" => {
            crate::tokens::observe_codex(&s.id, method, params);
            if let Some(link) = codex_mut(&mut s.codex) {
                link.commands.answered();
            }
        }
        "account/rateLimits/updated" => {
            let key = crate::quota::session_key(s.provider, s.account.as_deref());
            crate::quota::observe_codex(&key, params);
        }
        "thread/goal/updated" => goal::said(s, &params["goal"]),
        "thread/goal/cleared" => goal::said(s, &Value::Null),
        "error" => record_text(s, "[error] ", &text("/error/message")),
        "serverRequest/resolved" => {
            if let (Some(link), Some(resolved)) = (codex_mut(&mut s.codex), params.get("requestId")) {
                let numbers: Vec<i64> = link.approval_map.iter().filter(|(_, v)| *v == resolved).map(|(n, _)| *n).collect();
                for number in numbers {
                    link.approval_map.remove(&number);
                    s.approvals.retain(|(n, _)| *n != number);
                }
            }
        }
        _ => {} // thread state and everything else is not shown
    }
    false
}

/// The Codex program behind the port the host owns (`program`).
pub struct Codex;

impl crate::program::Program for Codex {
    fn kind(&self) -> &'static str {
        "codex"
    }
    fn note(&self, s: &mut Session, line: &str) {
        note(s, line);
    }
    fn send_input(&self, s: &mut Session, request_id: &str, text: &str, pictures: Vec<crate::program::Picture>) -> Result<(), &'static str> {
        send_input(s, request_id, text, pictures.into_iter().map(|p| format!("data:{};base64,{}", p.mime, p.base64)).collect())
    }
    fn answer(&self, s: &mut Session, number: i64, allow: bool) -> Result<(), &'static str> {
        answer(s, number, allow)
    }
    fn interrupt(&self, s: &mut Session) -> Result<(), &'static str> {
        interrupt(s)
    }
    fn begin_anew(&self, s: &mut Session, _opening: &str, then: crate::program::Then) -> Result<mpsc::Receiver<crate::program::Emptied>, &'static str> {
        anew::begin(s, then)
    }
    fn start(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Result<(), &'static str> {
        start_with_resume(&host(shared)?, session, resume)
    }
    fn resume(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
        resume(&host(shared)?, session)
    }
    /// Codex has no separate restart: a disconnected session starts again on its own thread, as `bots_ops` always did.
    fn restart_after_change(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
        let thread = {
            let s = session.lock().unwrap();
            if s.state != State::Disconnected {
                return Err("busy");
            }
            s.codex_thread.clone()
        };
        start_with_resume(&host(shared)?, session, thread)
    }
    fn hand_over(&self, session: &Arc<Mutex<Session>>, until: Instant) -> Option<lico_driver::Given> {
        served::hand_over(session, until)
    }
    fn take_over(&self, shared: &lico_driver::Opaque, session: &Arc<Mutex<Session>>, pid: u32, given: &Value, input: std::fs::File, output: std::fs::File) -> Result<(), &'static str> {
        served::take_over(&host(shared)?, session, pid, given, input, output)
    }
}

/// The host's shared state behind the opaque handle of the port; a handle that is not the host's is a fault of the caller.
fn host(shared: &lico_driver::Opaque) -> Result<Arc<Shared>, &'static str> {
    shared.clone().downcast::<Shared>().map_err(|_| "engine_failed")
}

/// Puts the Codex program in the registry of the port (`lib.rs`: `register_programs`).
pub fn register() {
    crate::program::register(Arc::new(Codex));
}

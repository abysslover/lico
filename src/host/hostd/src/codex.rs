//! The Codex app-server adapter: one provider process per session, JSON lines on its
//! standard input and output. Provider messages become one-line host records and
//! approvals (the rules of `lico_protocol/codex_mapping.py`, which this must match);
//! host inputs become exactly one `turn/start` or `turn/steer` per request id; a provider
//! that goes away is reported as disconnected, never as idle.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::core::{self, Shared};
use crate::lines::{self, Line};
use crate::session::MAX_APPROVALS;
use crate::session::{InputState, Session, State};

const MAX_PROVIDER_LINE: usize = 256 * 1024;
const MAX_RECORD: usize = 4096;
const MAX_PROMPT: usize = 200;
const MAX_OPEN_ITEMS: usize = 64; // partial lines kept at once
const READY_WAIT: Duration = Duration::from_secs(10);

enum Pending {
    Init,
    ThreadStart,
    ThreadResume,
    RateLimits,
    Models, // `model/list` (M25-P14): what the program offers for the model and the effort of a session
    Turn(String),
    Steer(String, String), // request id and its text: a refused steer starts a turn instead
}

pub struct Link {
    tx: SyncSender<(String, Option<String>)>,
    pub active_turn: Option<String>,
    next_rpc: i64,
    pending: HashMap<i64, Pending>,
    pub approval_map: HashMap<i64, Value>,
    buffers: HashMap<String, String>,
    pub ready: bool,
    refused: bool, // the program answered the thread it was asked for with an error: it will not go on (`M25-P35`)
}

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

// ------------------------------------------------------------------ sanitizing
/// Characters that are removed from provider text: controls, and those that draw nothing or reorder what is drawn, so that a line cannot look like another
/// one (a forged lead behind a zero-width space, a tag or a bidi override). U+200C and U+200D are kept on purpose: Persian and Indic scripts need the
/// non-joiner and the joiner, and an emoji sequence (family, flag, skin tone) is joined by U+200D; they draw nothing alone but never hide a lead.
pub(crate) fn dropped(code: u32) -> bool {
    code <= 8 || code == 0x0b || code == 0x0c || (0x0e..=0x1f).contains(&code) || (0x7f..=0x9f).contains(&code)
        || code == 0x061c || code == 0x200b || code == 0x200e || code == 0x200f || code == 0x2028 || code == 0x2029
        || (0x202a..=0x202e).contains(&code) || (0x2060..=0x2064).contains(&code) || (0x2066..=0x2069).contains(&code)
        || code == 0xfeff || (0xe0000..=0xe007f).contains(&code)
}

/// Remove terminal escape sequences and control characters from untrusted provider text; a tab or a line break becomes a space (a record is one line).
pub fn sanitize(text: &str) -> String {
    strip(text, false)
}

/// The same, but a tab and a line feed stay: the text of an agent that a person reads and a session receives (`leads::agent_text`).
pub(crate) fn strip(text: &str, keep_breaks: bool) -> String {
    // 1. OSC sequences: ESC ] ... (BEL | ESC \)
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\u{1b}' && chars.get(i + 1) == Some(&']') {
            let mut j = i + 2;
            let mut end = None;
            while j < chars.len() {
                if chars[j] == '\u{7}' {
                    end = Some(j + 1);
                    break;
                }
                if chars[j] == '\u{1b}' {
                    if chars.get(j + 1) == Some(&'\\') {
                        end = Some(j + 2);
                    }
                    break;
                }
                j += 1;
            }
            if let Some(e) = end {
                i = e;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    // 2. CSI sequences: ESC [ params intermediates final
    let chars = out;
    let mut out: Vec<char> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\u{1b}' && chars.get(i + 1) == Some(&'[') {
            let mut j = i + 2;
            while j < chars.len() && "0123456789;?".contains(chars[j]) {
                j += 1;
            }
            while j < chars.len() && (' '..='/').contains(&chars[j]) {
                j += 1;
            }
            if j < chars.len() && ('@'..='~').contains(&chars[j]) {
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    // 3. other two-character escapes, 4. control characters
    let chars = out;
    let mut result = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\u{1b}' && chars.get(i + 1).map_or(false, |n| ('@'..='_').contains(n)) {
            i += 2;
            continue;
        }
        let code = c as u32;
        if keep_breaks && (c == '\t' || c == '\n') {
            result.push(c);
        } else if c == '\t' || c == '\n' || c == '\r' {
            result.push(' '); // a record is one line: a line break inside it would forge a second record
        } else if !dropped(code) {
            result.push(c);
        }
        i += 1;
    }
    result
}

pub fn clip(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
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
    s.append(crate::leads::agent_record(line, MAX_RECORD).into_bytes());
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

/// What the person chose for the model and the effort (`ipc/choices.rs`): every turn the host starts carries it, the first of a message and the one that replaces a steer the program refused.
fn chosen(s: &Session) -> (Option<String>, Option<String>) {
    (s.offered.model.clone(), s.offered.effort.clone())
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
pub fn send_input(s: &mut Session, request_id: &str, text: &str) -> Result<(), &'static str> {
    let thread = s.codex_thread.clone().ok_or("busy")?;
    let (mode, choice) = (s.mode, chosen(s));
    let link = s.codex.as_mut().ok_or("session_disconnected")?;
    if !link.ready {
        return Err("busy");
    }
    let input = json!([{"type": "text", "text": text, "text_elements": []}]);
    match link.active_turn.clone() {
        Some(turn) => rpc(link, "turn/steer", json!({"threadId": thread, "expectedTurnId": turn, "input": input}), Pending::Steer(request_id.to_string(), text.to_string()), Some(request_id.to_string())),
        None => start_turn(link, mode, choice, &thread, input, Pending::Turn(request_id.to_string()), Some(request_id.to_string())),
    }
}

/// A host approval answer becomes the provider's decision for exactly that request.
pub fn answer(s: &mut Session, number: i64, allow: bool) -> Result<(), &'static str> {
    let link = s.codex.as_mut().ok_or("session_disconnected")?;
    let request_id = link.approval_map.get(&number).cloned().ok_or("unknown_approval")?;
    let decision = if allow { "accept" } else { "decline" };
    send(link, json!({"id": request_id, "result": {"decision": decision}}), None)?;
    link.approval_map.remove(&number);
    Ok(())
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
        .and_then(|acc| shared.accounts.lock().unwrap().ssh_host(acc).map(|h| (acc.to_string(), h)));
    let mut mcp_key: Option<String> = None;
    let (mut command, cwd): (Command, String) = if let Some((account, host)) = remote_acct {
        let remote_cwd = crate::ssh_remote::ensure_remote_workspace(shared, &host, session)?;
        let cmd = crate::ssh_remote::remote_codex_command(shared, &host, &account, &remote_cwd)?;
        (cmd, remote_cwd)
    } else {
        let workspace = crate::folders::working_dir(shared, session)?;
        let acct_homes = match &bound {
            Some(account) => Some(shared.accounts.lock().unwrap().homes(account).ok_or("busy")?),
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
        let mut command = Command::new(&shared.cfg.codex);
        for arg in &shared.cfg.codex_args {
            if arg != "--lico-mcp" {
                command.arg(arg);
            }
        }
        command.current_dir(&workspace).env_clear();
        for key in ["PATH", "LANG"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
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
        }
        match acct_homes {
            // a session bound to an account sees only that account's private home: its own HOME and its own provider home
            Some(homes) => {
                command.env("HOME", homes.home).env(homes.variable, homes.provider_home);
            }
            // a session without an account keeps the host's own provider home (the owner's, as before accounts existed)
            None => {
                for key in ["HOME", "CODEX_HOME"] {
                    if let Some(value) = std::env::var_os(key) {
                        command.env(key, value);
                    }
                }
            }
        }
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
    let (Some(stdout), Some(mut stdin)) = (child.stdout.take(), child.stdin.take()) else {
        unsafe { kill(-(pid as i32), 9) };
        let _ = child.wait();
        if let Some(ref k) = mcp_key {
            crate::tools::release(k);
        }
        return Err("busy");
    };
    let (tx, rx) = mpsc::sync_channel::<(String, Option<String>)>(1024);
    let mut link = Link { tx, active_turn: None, next_rpc: 0, pending: HashMap::new(), approval_map: HashMap::new(), buffers: HashMap::new(), ready: false, refused: false };
    let init = json!({"clientInfo": {"name": "lico", "title": "Lico", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {}});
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
        s.codex = Some(link);
        s.set_state(State::Running);
        if let Some(thread) = &resume {
            s.codex_thread = Some(thread.clone());
        }
        crate::tokens::on_codex_spawn(&s.id);
    }
    let writer_session = session.clone();
    thread::spawn(move || {
        for (line, request_id) in rx {
            if stdin.write_all(line.as_bytes()).and_then(|_| stdin.write_all(b"\n")).and_then(|_| stdin.flush()).is_err() {
                return;
            }
            if let Some(rid) = request_id {
                writer_session.lock().unwrap().advance_input(&rid, InputState::Submitted);
            }
        }
    });
    let reader_session = session.clone();
    let reader_shared = shared.clone();
    let reader_key = mcp_key.clone();
    thread::spawn(move || {
        for line in lines::lines(stdout, MAX_PROVIDER_LINE) {
            match line {
                Line::Text { text, bytes } => match serde_json::from_str::<Value>(&text) {
                    Ok(message) => handle_message(&reader_shared, &reader_session, pid, &message, &cwd),
                    Err(_) if bytes > MAX_PROVIDER_LINE => omitted(&reader_session, pid, bytes), // too long to hold, and what was held is not a whole message
                    Err(_) => {}
                },
                Line::Skipped { bytes } => omitted(&reader_session, pid, bytes),
            }
        }
        unsafe { kill(-(pid as i32), 9) }; // its output ended: nothing of it, helpers included, is kept alive
        let _ = child.wait();
        if let Some(ref k) = reader_key {
            crate::tools::release(k);
        }
        let mut s = reader_session.lock().unwrap();
        let mine = s.agent_pid == pid; // a close or a purge zeroed it, and a resume may have put its own process there
        if mine {
            s.agent_pid = 0; // reaped: the number may now belong to another process
        }
        if mine && s.state == State::Running && s.codex.is_some() {
            s.set_state(State::Disconnected);
            s.set_busy(false);
            s.codex = None; // its approvals and unanswered requests are stale now
            s.drop_program_approvals();
            record(&mut s, "[provider disconnected]");
        }
    });
    let deadline = Instant::now() + READY_WAIT;
    while Instant::now() < deadline {
        let (ready, refused) = session.lock().unwrap().codex.as_ref().map_or((false, false), |l| (l.ready, l.refused));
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
    let refused = s.codex.as_ref().is_some_and(|l| l.refused);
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

pub fn start(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
    outside(spawn_provider(shared, session, None))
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
        s.codex_thread.clone()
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
        (None, Some(id)) => response(&mut s, id, message, cwd),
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
                    s.peer_turn.drop_active();
                }
                crate::calls::flush_deferred(&mut s);
                notify_event = Some((false, s.id.clone(), s.settings.name.clone(), s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone())));
            }
        }
        _ => {}
    }
    drop(s);
    crate::calls::deliver_peer_reply(shared, peer_done);
    if let Some((is_approval, id, name, cwd)) = notify_event {
        if is_approval {
            crate::notify::on_approval_needed(shared, &id, name.as_deref(), cwd.as_deref());
        } else {
            crate::notify::on_turn_finished(shared, &id, name.as_deref(), cwd.as_deref());
        }
    }
}

fn response(s: &mut Session, id: &Value, message: &Value, cwd: &str) {
    let Some(rpc_id) = id.as_i64() else { return };
    let Some(link) = s.codex.as_mut() else { return };
    let Some(pending) = link.pending.remove(&rpc_id) else { return };
    let failed = message.get("error").map(|e| e.get("message").and_then(Value::as_str).unwrap_or("error").to_string());
    match pending {
        Pending::Init => {
            let _ = send(link, json!({"method": "initialized"}), None);
            let (mode, resumed) = (s.mode, s.codex_thread.clone());
            let link = s.codex.as_mut().unwrap();
            let _ = match resumed {
                Some(thread) => rpc(link, "thread/resume", thread_params(mode, cwd, Some(&thread)), Pending::ThreadResume, None),
                None => rpc(link, "thread/start", thread_params(mode, cwd, None), Pending::ThreadStart, None),
            };
        }
        Pending::ThreadStart | Pending::ThreadResume => {
            if let Some(thread) = message.pointer("/result/thread/id").and_then(Value::as_str) {
                s.codex_thread = Some(thread.to_string());
                crate::registry::mark_dirty();
                if let Some(model) = message.pointer("/result/model").and_then(Value::as_str).filter(|m| !m.is_empty() && m.len() <= 60) {
                    s.model = Some(sanitize(model)); // only when the provider says so
                }
                if let Some(link) = s.codex.as_mut() {
                    link.ready = true;
                    let _ = rpc(link, "account/rateLimits/read", json!({"excludeResetCreditDetails": true}), Pending::RateLimits, None);
                    let _ = rpc(link, "model/list", json!({"limit": crate::offered::MAX_MODELS}), Pending::Models, None);
                }
            } else if let Some(reason) = failed {
                // its own words (a provider that is no longer configured, a thread it cannot find) are said in the record, and the wait of the start ends here (`M25-P35`)
                record(s, &format!("[Codex would not {}: {reason}]", if s.codex_thread.is_some() { "continue this conversation" } else { "start" }));
                if let Some(link) = s.codex.as_mut() { link.refused = true; }
            }
        }
        Pending::Models => {
            if failed.is_none() {
                s.offered.models = crate::offered::from_codex(message.get("result").unwrap_or(&Value::Null));
                s.offered.ready = true;
                crate::offered_probe::CACHE.remember("codex", &s.offered.models); // for the sessions that are not connected
            }
        }
        Pending::RateLimits => {
            if failed.is_none() {
                if let Some(res) = message.get("result") {
                    let key = crate::quota::session_key(s.provider, s.account.as_deref());
                    crate::quota::observe_codex(&key, res);
                }
            }
        }
        Pending::Steer(rid, text) if failed.is_some() => {
            // the turn ended before the steer arrived and the provider refused it, so nothing was
            // applied: the input starts a turn of its own (and is still never sent twice)
            let (thread, mode, choice) = (s.codex_thread.clone().unwrap_or_default(), s.mode, chosen(s));
            if let Some(link) = s.codex.as_mut() {
                link.active_turn = None;
                let input = json!([{"type": "text", "text": text, "text_elements": []}]);
                if start_turn(link, mode, choice, &thread, input, Pending::Turn(rid.clone()), None).is_err() {
                    s.advance_input(&rid, InputState::Failed);
                }
            }
        }
        Pending::Turn(rid) => match failed {
            None => {
                if let Some((turn, link)) = message.pointer("/result/turn/id").and_then(Value::as_str).zip(s.codex.as_mut()) { link.active_turn = Some(turn.to_string()); }
                s.advance_input(&rid, InputState::Observed);
            }
            Some(reason) => {
                s.set_busy(false);
                s.advance_input(&rid, InputState::Failed);
                record(s, &format!("[input refused] {reason}"));
                crate::calls::flush_deferred(s);
            }
        },
        Pending::Steer(rid, _) => match failed {
            None => {
                s.peer_turn.merge_steered_turn();
                if let Some((turn, link)) = message.pointer("/result/turn/id").and_then(Value::as_str).zip(s.codex.as_mut()) { link.active_turn = Some(turn.to_string()); }
                s.advance_input(&rid, InputState::Observed);
            }
            Some(reason) => { s.advance_input(&rid, InputState::Failed); record(s, &format!("[input refused] {reason}")); }
        },
    }
}

fn server_request(s: &mut Session, id: Value, method: &str, params: &Value) -> bool {
    let Some(link) = s.codex.as_mut() else { return false };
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
        s.approval_counter += 1;
        let number = s.approval_counter;
        link.approval_map.insert(number, id);
        let shown = sanitize(&prompt);
        let shown = if shown.chars().count() > MAX_PROMPT { format!("{}…", shown.chars().take(MAX_PROMPT - 1).collect::<String>()) } else { shown };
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
    let rest = s.codex.as_mut().and_then(|l| l.buffers.remove(item)).unwrap_or_default();
    if !rest.is_empty() {
        record_agent(s, rest.trim_end_matches('\r'), is_agent_msg);
    }
}

fn delta(s: &mut Session, item: &str, text: &str, is_agent_msg: bool) {
    let item = clip(item, 128);
    let item = item.as_str();
    let Some(link) = s.codex.as_mut() else { return };
    let whole = format!("{}{}", link.buffers.get(item).map(String::as_str).unwrap_or(""), text);
    let mut parts: Vec<&str> = whole.split('\n').collect();
    let mut rest = parts.pop().unwrap_or("").to_string();
    // a partial line is kept only up to one record; a longer one is written out now
    let mut lines: Vec<String> = parts.into_iter().map(|p| p.trim_end_matches('\r').to_string()).collect();
    if rest.len() >= MAX_RECORD {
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
            "commandExecution" => record_text(s, "$ ", &text("/item/command")),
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
                "commandExecution" => match params.pointer("/item/exitCode").and_then(Value::as_i64) {
                    Some(code) => record(s, &format!("[exit {code}]")),
                    None => record(s, "[exit unknown]"),
                },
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
            if let Some(link) = s.codex.as_mut() {
                link.active_turn = params.pointer("/turn/id").and_then(Value::as_str).map(str::to_string);
            }
            s.set_busy(true);
            record(s, "[turn started]");
        }
        "turn/completed" => {
            crate::tokens::observe_codex(&s.id, method, params);
            if let Some(link) = s.codex.as_mut() {
                link.active_turn = None;
                let _ = rpc(link, "account/rateLimits/read", json!({"excludeResetCreditDetails": true}), Pending::RateLimits, None);
            }
            s.set_busy(false);
            record(s, &format!("[turn {}]", text("/turn/status")));
            s.mark_finished();
            return true;
        }
        "thread/tokenUsage/updated" => crate::tokens::observe_codex(&s.id, method, params),
        "account/rateLimits/updated" => {
            let key = crate::quota::session_key(s.provider, s.account.as_deref());
            crate::quota::observe_codex(&key, params);
        }
        "error" => record_text(s, "[error] ", &text("/error/message")),
        "serverRequest/resolved" => {
            if let (Some(link), Some(resolved)) = (s.codex.as_mut(), params.get("requestId")) {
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

#[cfg(test)]
mod tests {
    use super::sanitize;

    #[test]
    fn invisible_and_reordering_characters_are_removed_but_the_joiners_stay() {
        // zero-width space, word joiner and the invisible operators, the byte order mark, tag characters, and the bidi controls
        let hidden = "\u{200b}\u{2060}\u{2061}\u{2062}\u{2063}\u{2064}\u{feff}\u{e0000}\u{e0041}\u{e007f}\u{061c}\u{200e}\u{200f}\u{202a}\u{202e}\u{2066}\u{2069}\u{2028}\u{2029}";
        assert_eq!(sanitize(&format!("a{hidden}b")), "ab");
        // a lead made visible only by what was removed from before it is a lead once cleaned
        assert_eq!(sanitize("\u{200b}\u{e0041}>> x"), ">> x");
        // U+200C and U+200D are kept: Persian and Indic scripts need the non-joiner and the joiner, and an emoji sequence (family, flag, skin tone) is joined by U+200D
        assert_eq!(sanitize("می\u{200c}خواهم 👨\u{200d}👩\u{200d}👧"), "می\u{200c}خواهم 👨\u{200d}👩\u{200d}👧");
    }
}

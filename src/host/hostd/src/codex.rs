//! The Codex app-server adapter: one provider process per session, JSON lines on its
//! standard input and output. Provider messages become one-line host records and
//! approvals (the rules of `tests/stage/src/reference/codex.rs`, which this must match);
//! host inputs become exactly one `turn/start` or `turn/steer` per request id; a provider
//! that goes away is reported as disconnected, never as idle.

use serde_json::{json, Value};
use lico_os::Bare as _;
use std::any::Any;
use std::collections::{HashMap, HashSet};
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
mod messages;
mod offers;
mod port;
mod served;
mod threads;
use after_turn::go_on;
pub use port::register;
#[cfg(test)]
pub use port::Codex;

use crate::core::{self, Shared};
use crate::session::{Session, State};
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
    steered: Vec<(String, String)>, // the inputs that the program put into the turn that runs and that are not heard in the conversation yet (M36-P05)
    next_rpc: i64,
    pending: HashMap<i64, Pending>,
    pub approval_map: HashMap<i64, Value>,
    buffers: HashMap<String, String>,
    streamed: HashSet<String>, // clipped itemIds that already emitted non-empty commandExecution outputDelta
    commands: left_running::Commands,
    threads: threads::Threads,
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
        link.threads = threads::Threads::after(&crate::agent_answers::kept(shared, &session_id), s.going_on, |request| s.waiting.iter().any(|(waits, _)| waits == request));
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
        let mut s = session.lock().unwrap();
        if s.state != State::Disconnected {
            return Err("busy");
        }
        crate::hooks::to_open(shared, &mut s)
    };
    outside(spawn_provider(shared, session, thread))?;
    let mut s = session.lock().unwrap();
    record(&mut s, "[provider reconnected]");
    Ok(())
}

/// Sends `account/rateLimits/read` over an already-running local Codex session's link (`0` subprocesses).
/// Returns `true` when dispatched to a live ready session for `account`, `false` when no such session exists.
pub fn ping_rate_limits(shared: &Shared, account: Option<&str>) -> bool {
    if let Some(id) = account {
        if crate::accounts::of(shared).lock().unwrap().ssh_host(id).is_some() {
            return false;
        }
    }
    let sessions = shared.sessions.read().unwrap().clone();
    for session in sessions {
        let mut s = session.lock().unwrap();
        if s.state == State::Running && s.provider == "codex" && s.account.as_deref() == account {
            if let Some(link) = codex_mut(&mut s.codex) {
                if link.ready && rpc(link, "account/rateLimits/read", json!({"excludeResetCreditDetails": false}), Pending::RateLimits, None).is_ok() {
                    return true;
                }
            }
        }
    }
    false
}

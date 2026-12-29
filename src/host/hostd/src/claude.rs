//! The Claude Code adapter: one `claude -p` process per session speaking newline-delimited JSON
//! (stream-json) on standard input and output. It maps the provider's messages onto host records,
//! input states and approvals (the rules of `tests/stage/src/reference/claude.rs`, which this must
//! match). The message shapes come from the provider's documentation, not from a recording; what
//! the documentation does not say is listed as unverified in the capability record.
//!
//! Differences from the Codex adapter: there is no handshake before an input (a user message can be
//! written at once), no steer (further user messages are queued by the provider), and an input is
//! acknowledged when the provider replays the user message with the uuid the host gave it.

use serde_json::{json, Value};
use lico_os::Bare as _;
use std::any::Any;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};

use lico_text::{clip, lines, sanitize};
use crate::core::{self, Shared};
use crate::session::{Session, State, MAX_APPROVALS};

mod anew;
mod between;
mod context;
mod held;
mod port;
mod served;
mod unasked;

pub use port::register;
#[cfg(test)]
pub use port::Claude;

const MAX_LINE: usize = 256 * 1024;
const MAX_RECORD: usize = 4096;
/// The longest line of what the agent says: a paragraph is one line, and what is over the bound is nowhere to be seen (`M31-P07q`; it was `MAX_RECORD`).
const MAX_SAID: usize = lico_core::wire::MAX_INPUT_TEXT;
const MAX_PROMPT: usize = 200;
const MAX_RESULT_LINES: usize = 20;
const MAX_TRACKED_INPUTS: usize = 1024; // user messages written and not yet acknowledged
const MAX_REQUEST_INPUT: usize = 16 * 1024; // a permission request whose input is larger is refused, not held
const LOOPBACK: &str = "127.0.0.1,localhost"; // the value of NO_PROXY for the program: the tool connection is on the loopback
const PERMISSION_SUBTYPE: &str = "can_use_tool"; // assumed: the documentation does not state it (unverified)

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

pub struct Link {
    tx: SyncSender<crate::program::Out>,
    pipes: lico_procs::Pipes,
    key: Option<String>, // of the tool connection of this process
    broker: Option<(String, String)>, // the name of its key broker and the reference of the key: the next build of the host serves it under the same name (M31-P12)
    pending_inputs: HashMap<String, String>, // uuid given to the provider -> host request id, until replayed
    approvals: HashMap<i64, (String, Value)>, // approval number -> (provider request id, the tool input to hand back)
    usage_seq: u64,
    context: context::Context, // when to ask where the program makes the conversation shorter by itself
    words_wait: bool, // the person wrote while a turn runs, and the program has not taken it yet (`make_way`)
    step: between::Step, // whether the turn is to end between two of its steps, because the conversation is near its limit
    anew: Option<anew::Anew>, // the conversation is being emptied while its background work goes on
    held: held::Held, // what this process may hold unseen, and what the turn that runs was given (M36-P02)
    turn_issue: Option<&'static str>, // what the assistant message of the turn in progress named as an issue of the account (`account_issue`), until the result of the turn
}

/// The link of the session, kept in the session as an `Any` so that the session names no adapter (`program`).
fn claude_ref(slot: &Option<Box<dyn Any + Send>>) -> Option<&Link> {
    slot.as_deref().and_then(|l| l.downcast_ref())
}

fn claude_mut(slot: &mut Option<Box<dyn Any + Send>>) -> Option<&mut Link> {
    slot.as_deref_mut().and_then(|l| l.downcast_mut())
}

/// The id of the request for the program's own list of models (`initialize`): the answer says what it offers (`offered::from_claude_init`).
const MODELS_ID: &str = "lico-models";

fn request_models(link: &mut Link) {
    let _ = send(link, json!({"type": "control_request", "request_id": MODELS_ID, "request": {"subtype": "initialize", "hooks": between::hooks()}}), None);
}

/// The settings given at the start, with the switch of the orchestration when the person turned it on: the program keeps it for one start only (M31-P07y).
fn with_ultracode(mut settings: serde_json::Map<String, Value>, on: bool) -> serde_json::Map<String, Value> {
    if on {
        settings.insert("ultracode".into(), json!(true));
    }
    settings
}

/// What keeps the skills and connectors of the claude.ai account out of a session whose program lives in `home` (M33-P58); nothing when the person wants them.
fn quiet(shared: &Shared, home: Option<&std::path::Path>) -> serde_json::Map<String, Value> {
    let wanted = crate::host_settings::claude_given(&crate::host_settings::settings_path(&shared.cfg.handoff_dir), "claude_ai");
    if wanted { serde_json::Map::new() } else { crate::claude_home::without_claude_ai(home) }
}

fn request_usage(link: &mut Link) {
    link.usage_seq = link.usage_seq.wrapping_add(1);
    let req_id = format!("lico-usage-{}", link.usage_seq);
    let _ = send(
        link,
        json!({
            "type": "control_request",
            "request_id": req_id,
            "request": {"subtype": "get_usage", "skip_behaviors": true},
        }),
        None,
    );
}

/// A switch of the model or of the effort of a running session (`ipc/choices.rs`): the control request that does it, sent with `token` as its id (`offered`), the answer comes back to
/// `handle`. The model is `set_model` (the program's own choice when `value` is `default`); the effort is `apply_flag_settings`, which drops a word it does not know without a word, so the
/// host has checked the level before this (`offered::check`).
pub fn control(s: &mut Session, token: &str, what: &str, value: &str) -> Result<(), &'static str> {
    let request = match what {
        "model" if value == lico_offered::DEFAULT => json!({"subtype": "set_model"}),
        "model" => json!({"subtype": "set_model", "model": value}),
        "effort" => json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": value}}),
        "ultracode" => json!({"subtype": "apply_flag_settings", "settings": {"ultracode": value == "on"}}),
        _ => return Err("bad_request"),
    };
    let link = claude_mut(&mut s.claude).ok_or("session_disconnected")?;
    link.context.again();
    send(link, json!({"type": "control_request", "request_id": token, "request": request}), None)?;
    context::ask_settings(link); // answered after the switch: another model may take another effort
    Ok(())
}

/// Ends the turn that runs. Measured with 2.1.358: the program answers at once, takes back a permission it waits for (`control_cancel_request`), ends the turn with a result whose
/// `terminal_reason` begins with `aborted`, keeps its background tasks, and goes on with the messages that wait.
fn interrupt(s: &mut Session) -> Result<(), &'static str> {
    let link = claude_mut(&mut s.claude).ok_or("session_disconnected")?;
    send(link, json!({"type": "control_request", "request_id": format!("lico-stop-{}", lico_util::random::random_hex(4)), "request": {"subtype": "interrupt"}}), None)?;
    link.held.stops = true;
    Ok(())
}

/// The commands of the turn that runs go on in the background (what `Ctrl+B` does in the program's own window), so that the turn goes on and the program reads what the person wrote. Measured with
/// 2.1.358 (M31-P07u): the words reached the model 0.1 s later and not at the end of the command, the command went on, and its end was told to the agent; with no command it changes nothing.
fn make_way(link: &mut Link) {
    let _ = send(link, json!({"type": "control_request", "request_id": format!("lico-way-{}", lico_util::random::random_hex(4)), "request": {"subtype": "background_tasks"}}), None);
}

fn record(s: &mut Session, line: &str) {
    s.append(clip(&sanitize(line), MAX_RECORD).into_bytes());
}

/// A record line of `prefix` and `text`; the note of a text the reader cut is a line of its own (`lines::with_note`).
fn record_text(s: &mut Session, prefix: &str, text: &str) {
    for line in lines::with_note(prefix, text) {
        record(s, &line);
    }
}

/// A line of what the agent said: tagged when it begins like a record of the host (see `leads`).
fn record_agent(s: &mut Session, line: &str) {
    s.peer_turn.push_line(line);
    s.append(lico_text::leads::agent_record(line, MAX_SAID).into_bytes());
}

pub fn note(s: &mut Session, line: &str) {
    record(s, line);
}

fn send(link: &Link, line: Value, request_id: Option<String>) -> Result<(), &'static str> {
    match link.tx.try_send((line.to_string(), request_id)) {
        Ok(()) => Ok(()),
        Err(mpsc::TrySendError::Full(_)) => Err("busy"),
        Err(mpsc::TrySendError::Disconnected(_)) => Err("session_disconnected"),
    }
}

fn new_uuid() -> String {
    let h = lico_util::random::random_hex(16);
    // version 4 and the variant bits, so the provider sees an ordinary uuid
    format!("{}-{}-4{}-a{}-{}", &h[0..8], &h[8..12], &h[13..16], &h[17..20], &h[20..32])
}

/// One host input is one user message; the provider queues it behind a turn that is running.
/// `pictures`: the pasted pictures; the message then holds an image block for each, in their order, FIRST and the text after them.
pub fn send_input(s: &mut Session, request_id: &str, text: &str, pictures: Vec<crate::program::Picture>) -> Result<(), &'static str> {
    let session_id = s.codex_thread.clone();
    let link = claude_mut(&mut s.claude).ok_or("session_disconnected")?;
    if link.pending_inputs.len() >= MAX_TRACKED_INPUTS {
        return Err("busy");
    }
    let uuid = new_uuid();
    // the picture's text is MOVED into the message by assignment: `json!` would copy a 4 MiB string (and a content vector) at each nesting
    let mut content = Vec::with_capacity(pictures.len() + 1);
    for p in pictures {
        let mut image = json!({"type": "image", "source": {"type": "base64", "media_type": p.mime}});
        image["source"]["data"] = Value::String(p.base64);
        content.push(image);
    }
    content.push(json!({"type": "text", "text": text}));
    let mut message = json!({
        "type": "user", "uuid": uuid, "parent_tool_use_id": null,
        "message": {"role": "user"},
    });
    message["message"]["content"] = Value::Array(content);
    if let Some(id) = session_id {
        message["session_id"] = json!(id);
    }
    link.pending_inputs.insert(uuid.clone(), request_id.to_string());
    if let Err(code) = send(link, message, Some(request_id.to_string())) {
        link.pending_inputs.remove(&uuid);
        return Err(code);
    }
    s.set_busy(true); // a user message is in flight: the turn it starts is over when the provider's result says so
    if text.trim_start().starts_with("/goal") { held::may(s); } // (it is of the conversation)
    Ok(())
}

/// A host approval answer becomes the provider's decision for exactly that request.
pub fn answer(s: &mut Session, number: i64, allow: bool) -> Result<(), &'static str> {
    let link = claude_mut(&mut s.claude).ok_or("session_disconnected")?;
    let (request_id, input) = link.approvals.get(&number).cloned().ok_or("unknown_approval")?;
    let decision = if allow {
        json!({"behavior": "allow", "updatedInput": input})
    } else {
        json!({"behavior": "deny", "message": "denied by the owner"})
    };
    send(link, decided(&request_id, decision), None)?;
    link.approvals.remove(&number);
    Ok(())
}

/// The answer to one permission request.
fn decided(request_id: &str, decision: Value) -> Value {
    json!({"type": "control_response", "response": {"subtype": "success", "request_id": request_id, "response": decision}})
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

pub fn start_with_resume(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Result<(), &'static str> {
    spawn(shared, session, resume)
}

/// Bring a disconnected session back: a new provider process resumes the same provider session, and
/// the execution generation moves on so every older target is stale.
pub fn resume(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
    let provider_session = {
        let mut s = session.lock().unwrap();
        if s.state != State::Disconnected {
            return Err("busy");
        }
        crate::hooks::to_open(shared, &mut s)
    };
    spawn(shared, session, provider_session)?;
    let mut s = session.lock().unwrap();
    record(&mut s, "[provider reconnected]");
    Ok(())
}

/// Respawn a disconnected Claude session after an explicit host-side setting change (such as `session.mode`),
/// passing `--resume` when `s.codex_thread` is already known, without adding `[provider reconnected]`.
pub fn restart_after_change(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
    let provider_session = {
        let mut s = session.lock().unwrap();
        if s.state != State::Disconnected {
            return Err("busy");
        }
        crate::hooks::to_open(shared, &mut s)
    };
    spawn(shared, session, provider_session)
}

fn spawn(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Result<(), &'static str> {
    if session.lock().unwrap().purged {
        return Err("busy"); // a deleted session gets no workspace and no process
    }
    let (id, generation, mode, bound, model_opt, effort_opt, ultracode) = {
        let s = session.lock().unwrap();
        (s.id.clone(), s.generation, s.mode, s.account.clone(), s.settings.model.clone(), s.settings.effort.clone(), s.settings.ultracode)
    };
    let remote_acct = bound
        .as_deref()
        .and_then(|acc| crate::accounts::of(shared).lock().unwrap().ssh_host(acc).map(|h| (acc.to_string(), h)));
    // a conversation that is taken up again goes on with the model it last ran on, unless one was chosen (`M31-P03`): its record on this machine says which.
    // The choice of the session stays none, so the new-session screen offers no model the person did not choose.
    let last = (model_opt.is_none() || crate::tokens::fill(&id).is_none()).then(|| {
        let (conversation, folder) = (resume.as_deref().filter(|_| remote_acct.is_none())?, session.lock().unwrap().settings.cwd.clone()?);
        let home = bound.as_deref().or_else(|| crate::native::id_of("claude"));
        crate::chats::last_of(shared, "claude", home, &folder, conversation, &crate::chats_port::HostAccountsPort)
    });
    let last = last.flatten().unwrap_or_default();
    if crate::tokens::fill(&id).is_none() {
        crate::tokens::observe_fill(&id, last.used, 0); // how full the conversation was when it was last answered (M31-P07f); the size of the window comes with the first result
    }
    let model_opt = model_opt.or(last.model);
    let settings_file = remote_acct.is_none().then(|| served::settings_file(shared, bound.as_deref())).flatten();
    let mut broker_of = None;
    let mut broker: Option<std::sync::Arc<std::sync::atomic::AtomicBool>> = None;
    let stop_broker = |broker: &Option<std::sync::Arc<std::sync::atomic::AtomicBool>>| {
        if let Some(stop) = broker {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    };
    let (command, grant_key): (Command, Option<String>) = if let Some((account, host)) = remote_acct {
        let remote_cwd = crate::ssh_remote::ensure_remote_workspace(shared, &host, session)?;
        let mut cmd = crate::ssh_remote::remote_claude_command(
            shared,
            &host,
            &account,
            &remote_cwd,
            mode,
            resume.as_deref(),
            model_opt.as_deref(),
            effort_opt.as_deref(),
            &with_ultracode(crate::claude_home::own_compaction().into_iter().chain(crate::claude_home::own_retention()).chain(quiet(shared, crate::claude_home::default_home().as_deref())).collect(), ultracode), // the person's settings file is not on that computer
        )?;
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        (cmd, None)
    } else {
        let workspace = crate::folders::working_dir(shared, session)?;
        let mut command = Command::new(lico_os::resolve_program(&shared.cfg.claude));
        command.args(&shared.cfg.claude_args).args([
            "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--replay-user-messages",
        ]);
        // A new session skips permission checks (the owner's rule of 2026-10-25) and the prompt tool is ALWAYS on: what the program still asks about
        // (a question to the person, a plan, an explicit ask rule) reaches the window instead of failing with "requires approval". `default` asks for everything.
        // `-p` skips the program's "do you trust this folder?" question, so a chosen folder's own settings (hooks, `env`, `apiKeyHelper`, its `.mcp.json`) would run
        // without the person's decision; only the user's settings are read (the folder's CLAUDE.md still is) and `--settings` below still applies.
        command.args(["--setting-sources", "user"]);
        command.args(["--permission-mode", if mode == "default" { "default" } else { "bypassPermissions" }, "--permission-prompt-tool", "stdio"]);
        if let Some(provider_session) = &resume {
            command.args(["--resume", provider_session]);
        }
        let in_folder = session.lock().unwrap().settings.cwd.is_some();
        let place = shared.cfg.registry_dir.parent().and_then(|state| lico_bots::bots::note_for(state, &id, in_folder)); // where the program is: the Bots place or a pinned Bot (M25-P37)
        let dashboard = in_folder.then(|| lico_board::asked_in_text::start_words("mcp__lico__decision")); // where the person decides (M31-P15; the tool is offered in a folder, and a session that begins is not in the list yet)
        let notes: Vec<String> = place.into_iter().chain(dashboard).collect();
        if !notes.is_empty() {
            command.args(["--append-system-prompt", &notes.join("\n")]);
        }
        if crate::mcp::claude_in_chrome(&shared.cfg.handoff_dir) { command.arg("--chrome"); }
        for (flag, chosen) in [("--model", &model_opt), ("--effort", &effort_opt)] {
            if let Some(value) = chosen {
                command.args([flag, value]);
            }
        }
        command.current_dir(&workspace).env_bare();
        for key in ["PATH", "LANG"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        // The tool connection is on the loopback. A proxy that the person's own Claude settings give the program (the `env` block of the user settings, which
        // `--setting-sources user` still reads) would catch that connection and the tool would fail without a word, so the loopback is exempt at every start and
        // every resume. A `NO_PROXY` the person's settings set themselves replaces this one: the host does not read that.
        command.env("NO_PROXY", LOOPBACK).env("no_proxy", LOOPBACK).env("LICO_SESSION", &id); // loopback exempt from user proxy; LICO_SESSION names this session (`M31-P04`)
        match bound {
            // a session bound to an account sees only that account's private home
            Some(account) => {
                let (homes, credential) = {
                    let accounts = crate::accounts::of(shared).lock().unwrap();
                    (accounts.homes(&account).ok_or("busy")?, accounts.credential_ref(&account))
                };
                let mut given = with_ultracode(crate::claude_home::compaction_for(&homes.provider_home), ultracode); // measured with 2.1.358: `--settings` counts as a setting of the person (`autocompactSource`)
                given.extend(crate::claude_home::retention_for(&homes.provider_home)); // or the program deletes what was said there after 30 days (M33-P56)
                given.extend(quiet(shared, Some(&homes.provider_home)));
                command.env_home(&homes.home).env(homes.variable, homes.provider_home).envs(crate::account_keys::given(shared, &account));
                if let Some(reference) = credential {
                    // the key reaches the provider only through a helper that asks this session's broker: the command names a
                    // private socket, never the key, and the provider gets no part of the keyring's bus
                    let name = format!("lico-broker-{}", lico_util::random::random_hex(12));
                    let stop = crate::broker::serve(shared.cfg.cred_bin.clone(), shared.cfg.cred_args.clone(), shared.cfg.cred_dir.clone(), name.clone(), reference.clone()).map_err(|_| "busy")?;
                    broker_of = Some((name.clone(), reference));
                    broker = Some(stop);
                    let helper = format!("{} {} --data-dir {} broker --name {}", shell_quote(&shared.cfg.cred_bin.to_string_lossy()), shared.cfg.cred_args.join(" "), shell_quote(&shared.cfg.cred_dir.to_string_lossy()), name);
                    given.insert("apiKeyHelper".into(), json!(helper));
                }
                if !given.is_empty() {
                    command.arg("--settings").arg(Value::Object(given).to_string());
                }
            }
            // A session with no account runs in the person's own home, with the person's own sign-in, hooks and skills, and is given three names of the desktop session
            // with it, when the host has them (`M31-P01`): the runtime folder of the login, the session bus (the keyring and the user services are behind it) and the
            // socket of the ssh agent, as a Terminal tab has them. A session bound to an account (above) gets none of them, and nothing else of the host is passed.
            None => {
                let given = with_ultracode(quiet(shared, crate::claude_home::default_home().as_deref()), ultracode);
                if !given.is_empty() {
                    command.arg("--settings").arg(Value::Object(given).to_string());
                }
                for key in ["HOME", "CLAUDE_CONFIG_DIR", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "SSH_AUTH_SOCK"] {
                    if let Some(value) = std::env::var_os(key) {
                        command.env(key, value);
                    }
                }
            }
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // The tool connection: a key of its own for this process, in a config file that only the program reads (the key is in no argument, environment or log).
        // Every tool of it is allowed without a question: the connection is the host's own, and only this session's key opens it.
        let grant = match crate::tools::issue(shared, &id, generation) {
            Ok(grant) => grant,
            Err(code) => {
                stop_broker(&broker);
                return Err(code);
            }
        };
        // the program may read files other sessions send it, in its own inbox and nowhere else of the host's
        match crate::handoff::inbox(&shared.cfg.handoff_dir, &id) {
            Ok(inbox) => {
                command.arg("--add-dir").arg(inbox);
            }
            Err(_) => {
                stop_broker(&broker);
                crate::tools::release(&grant.key);
                return Err("busy");
            }
        }
        command.arg("--mcp-config").arg(&grant.path).args(["--allowedTools", "mcp__lico__*"]);
        crate::session_tmp::apply(shared, "claude", &id, &mut command);
        (command, Some(grant.key))
    };
    let release_grant = |gk: &Option<String>| {
        if let Some(k) = gk {
            crate::tools::release(k);
        }
    };
    let mut child = match core::spawn_provider_process(command) {
        Ok(child) => child,
        Err(_) => {
            stop_broker(&broker);
            release_grant(&grant_key);
            return Err("busy");
        }
    };
    let pid = child.id();
    let (Some(stdout), Some(stdin)) = (child.stdout.take(), child.stdin.take()) else {
        stop_broker(&broker);
        release_grant(&grant_key);
        unsafe { kill(-(pid as i32), 9) };
        let _ = child.wait();
        return Err("busy");
    };
    let (pipes, input, output) = lico_procs::pipes(stdin, stdout);
    let (tx, rx) = mpsc::sync_channel(served::QUEUE);
    {
        let mut s = session.lock().unwrap();
        if s.purged {
            // the session was purged while this process started: it is stopped, never attached
            drop(s);
            stop_broker(&broker);
            release_grant(&grant_key);
            unsafe { kill(-(pid as i32), 9) };
            let _ = child.wait();
            return Err("busy");
        }
        s.agent_pid = pid;
        s.process_group = true;
        s.broker_stop = broker;
        s.provider = "claude";
        let mut link = Link { tx, pending_inputs: HashMap::new(), approvals: HashMap::new(), usage_seq: 0, context: context::Context::new(settings_file), words_wait: false, step: Default::default(), anew: None, held: held::Held { may: resume.is_some(), ..Default::default() }, turn_issue: None, pipes, key: grant_key.clone(), broker: broker_of };
        request_models(&mut link);
        request_usage(&mut link);
        context::started(&s.id, &mut link);
        s.claude = Some(Box::new(link));
        s.set_state(State::Running);
        if let Some(provider_session) = &resume {
            s.codex_thread = Some(provider_session.clone());
        }
    }
    served::serve(shared, session, pid, grant_key, rx, input, output);
    Ok(())
}

/// A line the reader could not hold, said in the record with its size, so that a person sees that the program said something there.
fn omitted(session: &Arc<Mutex<Session>>, pid: u32, bytes: usize) {
    let mut s = session.lock().unwrap();
    if s.agent_pid == pid {
        record(&mut s, &lines::omitted_line(bytes));
    }
}

/// What a tool result shows: its text (a long one cut by the reader says how much was left out), a picture as one line with its size.
fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => lines::shown(text).into_owned(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|b| match b["type"].as_str() {
                Some("text") => b["text"].as_str().map(|text| lines::shown(text).into_owned()),
                Some("image") => Some(lines::image_line(b)),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn approval_prompt(tool: &str, input: &Value) -> String {
    let text = match (tool, input["command"].as_str()) {
        ("Bash", Some(command)) => format!("run: {command}"),
        _ => format!("{tool}: {}", serde_json::to_string(input).unwrap_or_default()),
    };
    let shown = sanitize(&text);
    if shown.chars().count() > MAX_PROMPT {
        format!("{}…", shown.chars().take(MAX_PROMPT - 1).collect::<String>())
    } else {
        shown
    }
}

fn handle(shared: &Shared, session: &Arc<Mutex<Session>>, pid: u32, message: &Value) {
    let mut s = session.lock().unwrap();
    if s.agent_pid != pid {
        return; // a close or a purge zeroed it and a resume may have put another process there: what a helper of the old one prints is read and ignored
    }
    if message["type"] == "control_response" {
        let resp = &message["response"];
        s.opened |= resp["request_id"] == MODELS_ID; // the answer to our first words, whatever it says: the program is there and reads (M36-P01)
        if let Some(token) = resp["request_id"].as_str().filter(|id| id.starts_with(lico_offered::TOKEN)) {
            let result = if resp["subtype"] == "success" { Ok(resp["response"].clone()) } else { Err(resp["error"].as_str().unwrap_or("refused").to_string()) };
            lico_offered::answer(token, result); // the host call that asked waits on another thread, and holds no lock while it does
        }
        let models = lico_offered::from_claude_reply(resp, MODELS_ID);
        if !models.is_empty() {
            crate::offered_probe::CACHE.remember("claude", &models); // the sessions that are not connected show what a live one said
            s.offered.models = models;
            s.offered.ready = true;
            s.offered.said.commands = lico_offered::commands_of_claude(&resp["response"]);
        }
        if resp["subtype"] == "success"
            && resp["request_id"].as_str().is_some_and(|id| id.starts_with("lico-usage-"))
        {
            let key = crate::quota::session_key(s.provider, s.account.as_deref());
            crate::quota::observe_claude_usage(&key, &resp["response"]);
        }
        context::answered(&mut s, resp);
        anew::taken_back(&mut s, resp);
        return;
    }
    s.heard();
    if anew::heard(shared, &mut s, message) {
        return;
    }
    let mut notify_event: Option<(bool, String, Option<String>, Option<String>)> = None; // (is_approval, id, name, cwd)
    let (mut peer_done, mut cut, mut began) = (None, false, false);
    match message["type"].as_str() {
        Some("system") if message["subtype"] == "init" => {
            (s.opened, began) = (true, true);
            conversation_named(&mut s, message);
            let model = clip(message["model"].as_str().unwrap_or(""), 60);
            if !model.is_empty() {
                s.model = Some(sanitize(&model));
            }
            s.set_busy(true); // the program says this at the beginning of every turn, also of one that a finished background task or a waiting message began (measured with 2.1.358)
            record(&mut s, &format!("[session started] model={model}"));
        }
        Some("assistant") => {
            crate::tokens::observe_claude_assistant(&s.id, message);
            if message["parent_tool_use_id"].is_null() { s.answered_by(message["message"]["model"].as_str().filter(|model| *model != "<synthetic>").unwrap_or("")); } // (a sub-agent has a context of its own, and a line the program made up is of no model)
            for block in message["message"]["content"].as_array().into_iter().flatten() {
                let update = lico_sayings::claude_update(message, block); // what it says before its tools comes as `thinking`: dropped, an answer in the middle of the work was never seen (`M31-P07w`)
                match block["type"].as_str() {
                    kind if kind == Some("text") || update.is_some() => {
                        let (text, note) = lines::split_cut(update.or(block["text"].as_str()).unwrap_or(""));
                        for line in text.split('\n') {
                            record_agent(&mut s, line.trim_end_matches('\r'));
                        }
                        if let Some(note) = note {
                            record(&mut s, &note);
                        }
                    }
                    Some("tool_use") => match (block["name"].as_str(), block["input"]["command"].as_str()) {
                        (Some("Bash"), Some(command)) => {
                            if let Some(call) = block["id"].as_str() { s.tasks.command_called(call, command); }
                            record_text(&mut s, "$ ", command)
                        }
                        (name, _) => {
                            held::called(&mut s, name.unwrap_or(""));
                            record(&mut s, &format!("[tool] {}", clip(name.unwrap_or(""), 60)));
                            if name == Some("mcp__lico__send") {
                                if let (Some(to), Some(txt)) = (block["input"]["to"].as_str(), block["input"]["text"].as_str()) {
                                    let first = sanitize(txt.lines().find(|l| !l.trim().is_empty()).unwrap_or(""));
                                    if !to.is_empty() && !first.is_empty() {
                                        record(&mut s, &format!("> [to {}] {}", crate::transfer::id7(&sanitize(to)), clip(&first, 240)));
                                    }
                                }
                            }
                        }
                    },
                    _ => {}
                }
            }
            // a program whose login is gone says so in the message itself (measured), and the result that follows has no status: the issue is kept until that result
            if let Some(issue) = crate::account_issue::named(message) {
                s.account_issue = Some(issue.to_string());
                crate::signin::issue_seen(s.account.as_deref(), issue);
                if let Some(link) = claude_mut(&mut s.claude) {
                    link.turn_issue = Some(issue);
                }
                record(&mut s, &format!("[account issue] {issue}"));
            }
        }
        Some("user") => {
            // our own message, replayed by the provider, acknowledges that input
            if let Some(uuid) = message["uuid"].as_str() {
                let acknowledged = claude_mut(&mut s.claude).and_then(|link| link.pending_inputs.remove(uuid));
                if let Some(request_id) = acknowledged {
                    if let Some(link) = claude_mut(&mut s.claude).filter(|link| link.pending_inputs.is_empty()) { link.words_wait = false; }
                    context::taken(&mut s, &request_id);
                    return;
                }
            }
            for block in message["message"]["content"].as_array().into_iter().flatten() {
                if block["type"] == "tool_result" {
                    if block["is_error"] == true {
                        record(&mut s, "[tool error]");
                    }
                    for line in text_of(&block["content"]).split('\n').take(MAX_RESULT_LINES) {
                        record(&mut s, &format!("> {}", line.trim_end_matches('\r')));
                    }
                }
            }
        }
        Some("system") if message["subtype"] == "api_retry" => {
            if let Some(issue) = crate::account_issue::named(message) {
                s.account_issue = Some(issue.to_string());
                crate::signin::issue_seen(s.account.as_deref(), issue);
                record(&mut s, &format!("[account issue] {issue}"));
            }
        }
        // what became of a message we sent (its `uuid` is ours): the program began on it. A command (`/compact`) is not replayed under our number, so this is all that is said of it
        // (measured with 2.1.358, M31-P07x)
        Some("command_lifecycle") if message["state"] != "queued" && message["state"] != "cancelled" => { // (one that we took back is not taken up, M36-P02)
            let taken = message["command_uuid"].as_str().and_then(|uuid| claude_mut(&mut s.claude)?.pending_inputs.remove(uuid));
            if let Some(request_id) = taken {
                if let Some(link) = claude_mut(&mut s.claude).filter(|link| link.pending_inputs.is_empty()) { link.words_wait = false; }
                if message["state"] == "started" { s.set_busy(true); } // it waited for the turn before it, whose result said idle
                context::taken(&mut s, &request_id);
            }
        }
        // `/clear` of the person, or a plan that is carried out in an empty conversation (`trigger`, 2.1.358: every one of them is a new conversation, whatever it says); ours was heard above. The `init` that follows names it (M33-P59)
        Some("conversation_reset") => s.begins_context(crate::contexts::Begins::Emptied),
        Some("system") if message["subtype"] == "compact_boundary" => {
            crate::tokens::observe_claude_compacted(&s.id, message);
            s.compacting = false;
            record(&mut s, crate::tokens::COMPACTED);
        }
        Some("system") if message["subtype"] == "background_tasks_changed" => {
            let tasks = anew::background_of(message);
            s.background = tasks.len() as u32;
            s.tasks.run_now(tasks, crate::session::now_secs());
        }
        Some("system") if message["subtype"] == "task_started" => held::began(&mut s, message),
        Some("system") if message["subtype"] == "task_notification" => held::ended(&mut s, message),
        // ended for the emptying we asked for (M36-P02): no answer is over, and the person stopped nothing
        Some("result") if anew::ended_for_it(&mut s, message) => crate::tokens::observe_claude_result(&s.id, message),
        // the host ended it between two steps: no answer is over, so nobody is told that one is, and the work goes on in an empty context
        Some("result") if between::cut(&mut s, message) => {
            crate::tokens::observe_claude_result(&s.id, message);
            s.set_busy(false);
            if let Some(link) = claude_mut(&mut s.claude) { link.held.cut(); link.held.given.unknown = false; } // (the words know the turn)
            (s.going_on, s.cut) = (true, true); // (what is written from now on waits for the new conversation, and the work is not done)
            cut = true;
        }
        Some("result") => {
            crate::tokens::observe_claude_result(&s.id, message);
            s.set_busy(false);
            // an authentication or limit failure is shown against the account; nothing is retried under another one
            let named = claude_mut(&mut s.claude).and_then(|link| link.turn_issue.take());
            let stopped = message["terminal_reason"].as_str().is_some_and(|why| why.starts_with("aborted")); // the person ended it: neither a failure nor the account's
            let issue = if stopped { None } else { crate::account_issue::of_result(message, named) };
            if let Some(issue) = issue {
                s.account_issue = Some(issue.to_string());
                crate::signin::issue_seen(s.account.as_deref(), issue);
                if named != Some(issue) {
                    record(&mut s, &format!("[account issue] {issue}")); // (the assistant message of the turn already said it when it named it)
                }
            }
            if message["is_error"] != true && message["subtype"] == "success" {
                s.account_issue = None;
                crate::signin::turn_worked(s.account.as_deref()); // a turn that went through is an account that is signed in
            }
            if stopped {
                record(&mut s, "[turn stopped]");
                peer_done = { let sid = s.id.clone(); s.peer_turn.drop_active(&sid) };
            } else if message["is_error"] == true || message["subtype"] != "success" {
                record(&mut s, &format!("[turn failed] {}", clip(&crate::account_issue::failed_word(message, issue), 60)));
                for error in message["errors"].as_array().into_iter().flatten().take(MAX_RESULT_LINES) {
                    record_text(&mut s, "[error] ", error.as_str().unwrap_or(""));
                }
                peer_done = { let sid = s.id.clone(); s.peer_turn.drop_active(&sid) };
            } else {
                record(&mut s, "[turn completed]");
                let label = crate::transfer::session_label(&s);
                let sid = s.id.clone();
                peer_done = s.peer_turn.finish(&sid, label);
            }
            s.mark_finished();
            anew::ended_before_it(&mut s);
            if let Some(link) = claude_mut(&mut s.claude) { link.held.answered(); request_usage(link); }
            context::turn_ended(&mut s);
            if !s.going_on { crate::input::turn_ended(&mut s); } // (or the new conversation is given them)
            notify_event = Some((false, s.id.clone(), s.settings.name.clone(), s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone())));
        }
        Some("control_request") if between::asked(shared, &mut s, message) => {}
        Some("control_request") => {
            if control_request(&mut s, message) {
                notify_event = Some((true, s.id.clone(), s.settings.name.clone(), s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone())));
            }
        }
        Some("control_cancel_request") => {
            // the program does not wait for this permission any more: its card goes, and nothing is answered
            let gone = message["request_id"].as_str().and_then(|id| claude_ref(&s.claude)?.approvals.iter().find(|(_, (known, _))| known == id).map(|(n, _)| *n));
            if let Some(number) = gone {
                if let Some(link) = claude_mut(&mut s.claude) {
                    link.approvals.remove(&number);
                }
                s.approvals.retain(|(n, _)| *n != number);
            }
        }
        Some("rate_limit_event") => {
            let key = crate::quota::session_key(s.provider, s.account.as_deref());
            crate::quota::observe_claude(&key, message);
        }
        _ => {}
    }
    let id = s.id.clone();
    drop(s);
    if began { crate::hooks::turn_began(shared, &id); }
    if cut { crate::hooks::turn_cut(shared, &id); }
    crate::calls::deliver_peer_reply(shared, peer_done);
    if let Some((is_approval, id, name, cwd)) = notify_event {
        if is_approval {
            crate::notify::on_approval_needed(shared, &id, name.as_deref(), cwd.as_deref());
        } else {
            crate::notify::on_turn_finished(shared, &id, name.as_deref(), cwd.as_deref());
        }
    }
}

/// The number of the conversation is handed back as an argument on resume: letters, digits, dash and underscore only, never a leading dash.
fn conversation_named(s: &mut Session, message: &Value) {
    if let Some(id) = message["session_id"].as_str().filter(|id| !id.is_empty() && id.len() <= 64 && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')) {
        s.holds(id);
    }
}

fn control_request(s: &mut Session, message: &Value) -> bool {
    // the request id is echoed back to the provider, so it must stay small
    let Some(request_id) = message["request_id"].as_str().filter(|id| !id.is_empty() && id.len() <= 64).map(str::to_string) else { return false };
    let request = &message["request"];
    let refuse = |link: &Link, why: &str| {
        let _ = send(link, json!({"type": "control_response", "response": {"subtype": "error", "request_id": request_id, "error": why}}), None);
    };
    let approvals_pending = s.approvals.len();
    let Some(link) = claude_mut(&mut s.claude) else { return false };
    if request["subtype"] != PERMISSION_SUBTYPE {
        refuse(link, "unsupported by this client");
        return false;
    }
    let input = request["input"].clone();
    if link.approvals.values().any(|(known, _)| *known == request_id) {
        return false; // the provider repeated a request id: one approval, never two
    }
    if approvals_pending >= MAX_APPROVALS || input.to_string().len() > MAX_REQUEST_INPUT || lines::has_cut(request) {
        refuse(link, "too many pending approvals or an input too large"); // a person is never asked to approve what the reader had to cut
        return false;
    }
    let tool = request["tool_name"].as_str().unwrap_or("");
    let prompt = approval_prompt(tool, &input);
    if s.mode == "auto" {
        let (said, decision) = unasked::decide(tool, input, request["decision_reason"].as_str().unwrap_or("")); // no window comes up: the host answers, and the conversation says what it answered
        if send(link, decided(&request_id, decision), None).is_ok() {
            record(s, &format!("{said} {prompt}"));
        }
        return false;
    }
    s.approval_counter += 1;
    let number = s.approval_counter;
    if let Some(link) = claude_mut(&mut s.claude) {
        link.approvals.insert(number, (request_id, input));
    }
    s.add_approval(number, prompt);
    true
}

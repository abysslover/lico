//! `session.create`: a new session of a provider (or the synthetic one) for a person or an agent, on an account, in a folder; with `resume_latest`
//! it continues the latest chat of the folder and account instead (reusing the tab that holds it) and the answer says which it did.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::core::{find, session_resume, start_session, Reply, Shared};
use crate::kept::Settings;
use crate::session::{obj, Session, State};

pub fn session_create(shared: &Arc<Shared>, kind: &str, rate: u64, history: u64, size: usize, account: Option<&str>, mode: &str, chosen: crate::kept::Settings) -> Reply {
    let mode: &'static str = if mode == "default" { "default" } else { "auto" };
    let asked_latest = chosen.resume_latest;
    if asked_latest && (!matches!(kind, "claude" | "codex") || chosen.worktree_branch.is_some()) {
        return Err("option_unavailable");
    }
    if asked_latest && (chosen.resume_id.is_some() || chosen.cwd.is_none()) {
        return Err("bad_request"); // a chat id and "the latest" exclude each other, and the latest is of a folder
    }
    let archived = chosen.resume_id.as_deref().is_some_and(|conversation| crate::chats::archived::is(kind, conversation));
    if archived && !chosen.without_program {
        return Err("archived"); // read, not gone on with (`M31-P07o`)
    }
    if chosen.without_program && ((kind != "agy" && !archived) || chosen.resume_id.is_none() || asked_latest) {
        return Err("option_unavailable"); // `start: false` is for a conversation of agy that is opened from its card (`M25-P32`)
    }
    // a conversation that a session went on from is that session (M33-P34): it is shown again, or resumed in place, on the conversation it holds now, and no second program begins on the earlier one
    if let Some((open, state)) = chosen.resume_id.as_deref().filter(|_| !archived).and_then(|conversation| crate::chats::went_on_in(shared, kind, conversation)) {
        if let Some(mut reply) = reopen(shared, &open, state, !chosen.without_program)? {
            reply.extend([("resumed".to_string(), json!(true)), ("already_open".to_string(), json!(true))]);
            return Ok(reply);
        }
    }
    // a conversation named with no account is continued in the home that keeps it (`M31-P02`): the one home of this machine that has it, else the rule of a new session
    let kept_in = match (kind, account, chosen.resume_id.as_deref(), chosen.cwd.as_deref()) {
        ("claude" | "codex", None, Some(conversation), Some(folder)) => Some(crate::chats::homes_of(shared, kind, folder, conversation, &crate::chats_port::HostAccountsPort)).filter(|homes| homes.len() == 1).and_then(|mut homes| homes.pop()),
        _ => None,
    };
    let account = account.or(kept_in.as_deref());
    let mut chosen = chosen;
    let gone = gone_folder(shared, kind, account, &mut chosen);
    // the folder, the model and the effort are checked before anything starts: a driver kind by its own rules, a provider by `folders::prepare` locally or `prepare_remote` on ssh
    let mut chosen = match lico_driver::get(kind) {
        Some(driver) => prepare_driver_kind(shared, driver.as_ref(), chosen).map(|c| named(shared, kind, c))?,
        None => {
            let ssh_host = crate::accounts::of(shared).lock().unwrap().target_ssh_host(kind, account);
            match ssh_host {
                Some(host) => crate::ssh_remote::prepare_remote(shared, &host, kind, chosen, &crate::ssh_port::RemoteHostPort)?,
                None => crate::folders::prepare(shared, kind, chosen).map(|c| named(shared, kind, c))?,
            }
        }
    };
    chosen.resume_latest = false;
    let folder_gone = gone.is_some();
    chosen.cwd = chosen.cwd.or(gone);
    // a bounded number of sessions, and so of agent processes; concurrent creators reserve a slot first
    let bound = resolve_account(shared, kind, account, chosen.resume_id.is_some())?; // refused before anything starts
    let mut resumed: Option<Value> = None;
    let mut note: Option<String> = None;
    let mut others: Option<Value> = None;
    // an explicit chat id is checked the same way: a chat that another program is writing is not resumed from here (SES-07)
    let driver_kind = lico_driver::get(kind).is_some();
    if let (Some(sid), Some(folder), false, false) = (chosen.resume_id.as_deref(), chosen.cwd.as_deref(), asked_latest, driver_kind) {
        let chat_account = bound.as_ref().map(|(id, _)| id.clone()).or_else(|| crate::native::id_of(kind).map(str::to_string));
        let ssh_host = chat_account.as_deref().and_then(|id| crate::accounts::of(shared).lock().unwrap().ssh_host(id));
        if crate::chats::live_reason_of(shared, chat_account.as_deref(), folder, ssh_host.as_deref(), sid, &crate::chats_port::HostAccountsPort).ok().flatten().is_some() {
            return Err("chat_running_elsewhere");
        }
    }
    // the same for a conversation of agy that no session of this host holds (M31-P02f): until then only the window refused it, from the mark on its card
    if let (Some(sid), "agy", false) = (chosen.resume_id.as_deref(), kind, asked_latest) {
        if holder_of(shared, kind, sid).is_none() && crate::chats::agy_live_reason_of(chosen.cwd.as_deref(), sid).is_some() {
            return Err("chat_running_elsewhere");
        }
    }
    if let (Some(conversation), true) = (chosen.resume_id.as_deref(), driver_kind || archived) {
        // a conversation of a program in a folder is held by one session at a time: a running one is shown again, a disconnected one is resumed in place
        if let Some((open, state)) = holder_of(shared, kind, conversation) {
            if let Some(mut reply) = reopen(shared, &open, state, !chosen.without_program)? {
                reply.extend([("resumed".to_string(), json!(true)), ("already_open".to_string(), json!(true))]);
                return Ok(reply);
            }
        }
    }
    if asked_latest {
        // a session without an account runs in the provider's own default home: its chats are those of the Native entry
        let chat_account = bound.as_ref().map(|(id, _)| id.clone()).or_else(|| crate::native::id_of(kind).map(str::to_string));
        let account_id = chat_account.as_deref();
        let ssh_host = account_id.and_then(|id| crate::accounts::of(shared).lock().unwrap().ssh_host(id));
        let folder = chosen.cwd.clone().unwrap_or_default();
        match crate::chats::latest_chat(shared, kind, account_id, &folder, ssh_host.as_deref(), &crate::chats_port::HostAccountsPort)? {
            None => {
                // nothing to continue: a new session, and where the other chats of the folder are
                let found = crate::chats::others(shared, &folder, ssh_host.as_deref(), account_id, &crate::chats_port::HostAccountsPort).ok();
                note = Some(match found.as_ref().and_then(crate::chats::sentence) {
                    Some(hint) => format!("no earlier chat for this directory and account; created a new one. {hint}"),
                    None => "no earlier chat for this directory and account; created a new one".to_string(),
                });
                others = found.filter(|o| o["total"].as_u64().unwrap_or(0) > 0);
            }
            Some(latest) => {
                if latest.live.is_some() {
                    return Err("chat_running_elsewhere"); // a running external process is never adopted: no silent pick of an older chat either
                }
                resumed = Some(latest.json());
                if let (Some(open), Some(state)) = (latest.open_session.as_deref(), latest.open_state) {
                    if let Some(reply) = reopen(shared, open, state, true)? {
                        return Ok(with_resumed(reply, Some(&latest.json()), true, None, None));
                    }
                }
                chosen.resume_id = Some(latest.provider_session);
            }
        }
    }
    let reserved = shared.pending_creates.fetch_add(1, Ordering::SeqCst);
    let total = shared.sessions.read().unwrap().len() + reserved;
    let created = if total >= shared.cfg.max_sessions {
        Err("busy")
    } else if kind == "codex" || kind == "claude" {
        start_provider_session(shared, kind, bound, mode, chosen)
    } else if lico_driver::get(kind).is_some() {
        start_driver_session(shared, kind, mode, chosen, bound)
    } else {
        start_session(shared, rate > 0, rate, history, size, false)
    };
    shared.pending_creates.fetch_sub(1, Ordering::SeqCst);
    let created = created?;
    let (id, generation) = {
        let s = created.lock().unwrap();
        (s.id.clone(), s.generation)
    };
    let mut reply = obj(json!({"session": id, "generation": generation}));
    if folder_gone {
        reply.insert("folder_gone".into(), json!(true));
    }
    Ok(if asked_latest { with_resumed(reply, resumed.as_ref(), false, note.as_deref(), others) } else { reply })
}

/// The folder of a conversation of this computer that is brought back, when it is not there any more (M33-P41): the conversation is opened to be read, and no program is started, which would have nowhere
/// to run. The first words to it say so.
fn gone_folder(shared: &Shared, kind: &str, account: Option<&str>, chosen: &mut Settings) -> Option<String> {
    let elsewhere = chosen.target.is_some() || crate::accounts::of(shared).lock().unwrap().target_ssh_host(kind, account).is_some();
    if chosen.resume_id.is_none() || elsewhere || crate::folder_check::check_folder(shared, chosen.cwd.as_deref()?) != Err("folder_missing") {
        return None;
    }
    chosen.without_program = true;
    chosen.cwd.take()
}

/// A new session of a program in a project folder of this computer that was given no name has the project's (`seat.rs`).
fn named(shared: &Shared, kind: &str, mut chosen: Settings) -> Settings {
    if matches!(kind, "claude" | "codex" | "agy") {
        crate::seat::name_it(shared, &mut chosen);
    }
    chosen
}

/// The session of `kind` that holds `conversation` and is still there (running, or disconnected and to be resumed in place), with its state as `reopen` names it.
fn holder_of(shared: &Shared, kind: &str, conversation: &str) -> Option<(String, &'static str)> {
    let sessions = shared.sessions.read().unwrap();
    sessions.iter().find_map(|found| {
        let s = found.lock().unwrap();
        // the conversation it was given or told, or (a session that works on another computer and was not started since M30-P02) the record under its own number
        let own = s.codex_thread.is_none() && s.id == conversation && s.settings.target.as_ref().is_some_and(|t| t.ssh_host.is_some());
        let held = s.provider == kind && !s.purged && (s.codex_thread.as_deref() == Some(conversation) || own);
        match s.state {
            State::Running if held => Some((s.id.clone(), "running")),
            State::Disconnected if held => Some((s.id.clone(), "disconnected")),
            _ => None,
        }
    })
}

/// The tab that already holds the latest chat: a running one is shown again (a closed tab is reopened), a disconnected one is resumed in place (`start`) or only shown again (a conversation
/// that was opened from its card starts its program at the first input, `M25-P32`); any other state means the chat is to be continued by a new session (`None`).
fn reopen(shared: &Arc<Shared>, session: &str, state: &str, start: bool) -> Result<Option<serde_json::Map<String, Value>>, &'static str> {
    let found = find(shared, session).ok_or("unknown_session")?;
    if state == "running" || (state == "disconnected" && !start) {
        crate::core::open_tab(shared, &found);
        let s = found.lock().unwrap();
        return Ok(Some(obj(json!({"session": s.id, "generation": s.generation}))));
    }
    if state == "disconnected" {
        let generation = found.lock().unwrap().generation;
        return session_resume(shared, session, generation as i64).inspect(|_| crate::input::started(shared, session)).map(Some);
    }
    Ok(None)
}

/// The answer to a creation that asked for the latest chat: whether one was continued, which, whether its tab was already open, or why not.
fn with_resumed(mut reply: serde_json::Map<String, Value>, chat: Option<&Value>, already_open: bool, note: Option<&str>, others: Option<Value>) -> serde_json::Map<String, Value> {
    reply.insert("resumed".into(), json!(chat.is_some()));
    if let Some(chat) = chat {
        reply.insert("resumed_chat".into(), chat.clone());
    }
    if already_open {
        reply.insert("already_open".into(), json!(true));
    }
    if let Some(note) = note {
        reply.insert("note".into(), json!(note));
    }
    if let Some(others) = others {
        reply.insert("others".into(), others);
    }
    reply
}

/// The account a new session is bound to: the one asked for, else the provider's default, else none
/// (a session without an account runs with the host's own provider home, as before accounts existed). `own_conversation`: the session brings back a conversation by its number; of `agy` that is
/// a conversation of the person's own home, the one the Chats list reads, so with no account named it is brought back there and not into the default account's home (`M25-P11`).
fn resolve_account(shared: &Shared, kind: &str, requested: Option<&str>, own_conversation: bool) -> Result<Option<(String, u64)>, &'static str> {
    // the provider's own default home (`Native`) is asked for by its reserved id, and only of its own provider and only once it is open
    if let Some(id) = requested.filter(|id| crate::native::provider_of(id).is_some()) {
        return if crate::native::provider_of(id) != Some(kind) {
            Err("bad_request")
        } else if crate::native::enabled(shared, kind) {
            Ok(None)
        } else {
            Err("native_off")
        };
    }
    let native_off = matches!(kind, "claude" | "codex") && crate::native::state(shared, kind) == crate::native::State::Off;
    let accounts = crate::accounts::of(shared).lock().unwrap();
    match (kind, requested) {
        ("codex" | "claude", Some(id)) => match accounts.get(id) {
            Some(a) if a.provider == kind => Ok(Some((a.id.clone(), a.credential_generation))),
            _ => Err("unknown_account"),
        },
        ("codex" | "claude", None) => match accounts.default_for(kind) {
            Some(a) => Ok(Some((a.id.clone(), a.credential_generation))),
            // accounts exist but none is the default: never fall back to an unbound session (the host's own provider home)
            None if accounts.any_for(kind) => Err("unknown_account"),
            None if native_off => Err("native_off"), // the person turned the default home off and there is no other account
            None => Ok(None),
        },
        ("agy", Some(id)) => match accounts.get(id) {
            Some(a) if a.provider == "agy" => Ok(Some((a.id.clone(), a.credential_generation))),
            _ => Err("unknown_account"),
        },
        ("agy", None) if own_conversation => Ok(None),
        ("agy", None) => match accounts.default_for("agy") {
            Some(a) => Ok(Some((a.id.clone(), a.credential_generation))),
            None if accounts.any_for("agy") => Err("unknown_account"), // accounts of agy exist and none is the default: never the person's own home by accident
            None => Ok(None),
        },
        (_, Some(_)) => Err("bad_request"),
        (_, None) => Ok(None),
    }
}

/// What `session.create` may ask for of a driver kind, checked before anything starts. None takes a worktree or an effort.
/// A program in a folder (`agy`) takes the folder, checked as for a provider, the id of a conversation of its own to bring back (as one of a provider is) and has its own model;
/// `local` takes a model and target and optionally grounds a context `cwd` (local or on `target.ssh_host`).
fn prepare_driver_kind(shared: &Shared, driver: &dyn lico_driver::Driver, mut chosen: Settings) -> Result<Settings, &'static str> {
    let in_folder = driver.takes_folder();
    let allows_cwd = in_folder || driver.accepts_cwd();
    // a conversation brought back by its name: one of a program in a folder, or one that is kept on another computer, where its work was done (M30-P02)
    let kept_elsewhere = chosen.target.as_ref().is_some_and(|t| t.ssh_host.is_some());
    if chosen.worktree_branch.is_some()
        || (chosen.effort.is_some() && !lico_driver::local_kind(driver.kind()))
        || if in_folder { chosen.model.is_some() || chosen.target.is_some() } else { chosen.resume_id.is_some() && !kept_elsewhere }
        || (!allows_cwd && chosen.cwd.is_some())
    {
        return Err("option_unavailable");
    }
    if chosen.resume_id.as_deref().is_some_and(|id| !lico_util::shape::valid_provider_session(id)) {
        return Err("bad_request");
    }
    driver.accepts(chosen.target.as_ref())?;
    if !in_folder && chosen.target.as_ref().map(|t| Some(&t.model)) != Some(chosen.model.as_ref()) {
        return Err("bad_request");
    }
    if let Some(folder) = &chosen.cwd {
        let pane_local = chosen.target.as_ref().is_some_and(|t| t.pane_host == lico_driver::PaneHost::Local);
        let remote = if pane_local { None } else { chosen.target.as_ref().and_then(|t| t.ssh_host.as_deref()) };
        chosen.cwd = Some(match remote {
            Some(host) => crate::ssh_remote::check_remote_folder(shared, host, folder)?,
            None => crate::folder_check::check_folder(shared, folder)?,
        });
    }
    chosen.name = chosen.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    Ok(chosen)
}

/// The new session is in the list from now on. One that is made for another that goes on in it is not: it takes the place of that one when it is told its words (`ipc::renewed::elsewhere`).
fn is_there(shared: &Shared, session: &Arc<Mutex<Session>>) {
    if session.lock().unwrap().made_for_it {
        return crate::core::keep_aside(session.clone());
    }
    shared.sessions.write().unwrap().push(session.clone());
    crate::registry::save(shared);
}

/// A session backed by a provider program (or its simulator): one process, one provider session, running in the chosen
/// folder or in a scratch workspace of its own. Nothing of one that never became ready remains: no process, no log, and
/// no workspace the host made.
pub(crate) fn start_provider_session(shared: &Arc<Shared>, kind: &str, bound: Option<(String, u64)>, mode: &'static str, mut chosen: Settings) -> Result<Arc<Mutex<Session>>, &'static str> {
    let id = format!("s{}", lico_util::random::random_hex(8));
    if let (Some(repo), Some(branch)) = (chosen.worktree_repo.clone(), chosen.worktree_branch.clone()) {
        let wt = crate::worktree::create(shared, &repo, &id, &branch)?;
        chosen.cwd = Some(wt.to_string_lossy().into_owned());
    }
    let resume_id = chosen.resume_id.take();
    // an archived conversation is only shown (`M31-P07o`), and so is one that another program has open, a terminal for example: its program starts with the first words after that one has let it go (M31-P13)
    let without_program = std::mem::take(&mut chosen.without_program) || crate::held::refuse_if_held(kind, resume_id.as_deref()).is_err();
    let for_another = std::mem::take(&mut chosen.for_another);
    let session = Arc::new(Mutex::new(Session::new(id, false, &shared.cfg.log_dir, shared.cfg.retain, shared.cfg.window)));
    {
        let mut s = session.lock().unwrap();
        s.text_mode = true;
        (s.going_on, s.made_for_it) = (for_another, for_another); // (its first input is the hand-over)
        s.mode = mode;
        s.provider = if kind == "claude" { "claude" } else { "codex" };
        s.settings = chosen;
        if let Some((account, credential_generation)) = bound {
            s.account = Some(account);
            s.credential_generation = credential_generation;
        }
        if let Some(ref rid) = resume_id {
            s.codex_thread = Some(rid.clone());
            crate::chats::seed_resumed_transcript(shared, &mut s, rid, &crate::chats_port::HostAccountsPort);
        }
    }
    let started = if without_program {
        let mut s = session.lock().unwrap();
        s.set_state(State::Disconnected);
        s.set_busy(false);
        Ok(())
    } else {
        crate::program::of_kind(kind).start(&crate::program::handle(shared), &session, resume_id)
    };
    if let Err(code) = started {
        let mut s = session.lock().unwrap();
        s.purged = true;
        s.stop_process();
        s.purge_log();
        crate::folders::remove_own(shared, &s.id, s.settings.cwd.is_none());
        crate::worktree::remove_checked(shared, s.settings.worktree_repo.as_deref(), &s.id);
        return Err(code);
    }
    is_there(shared, &session);
    let last = {
        let s = session.lock().unwrap();
        let is_ssh = s.account.as_deref().is_some_and(|id| crate::accounts::of(shared).lock().unwrap().ssh_host(id).is_some());
        let local_settings = if is_ssh { Settings { cwd: None, worktree_repo: None, ..s.settings.clone() } } else { s.settings.clone() };
        crate::folders::last_of(s.provider, s.account.as_deref(), s.mode, &local_settings)
    };
    crate::folders::remember(shared, last);
    Ok(session)
}

/// A session of a driver kind (`local`, `agy`): the driver does the work, in a folder when it takes one (`agy`); `bound` is the account of `agy` (`M25-P11`), never one of `local`.
/// Nothing of one that never became ready remains: no process, no log and no scratch workspace.
fn start_driver_session(shared: &Arc<Shared>, kind: &str, mode: &'static str, mut chosen: Settings, bound: Option<(String, u64)>) -> Result<Arc<Mutex<Session>>, &'static str> {
    let driver = lico_driver::get(kind).ok_or("bad_request")?;
    let without_program = std::mem::take(&mut chosen.without_program); // a request, not a choice that is kept
    let for_another = std::mem::take(&mut chosen.for_another);
    let id = format!("s{}", lico_util::random::random_hex(8));
    let session = Arc::new(Mutex::new(Session::new(id, false, &shared.cfg.log_dir, shared.cfg.retain, shared.cfg.window)));
    {
        let mut s = session.lock().unwrap();
        s.text_mode = true;
        (s.going_on, s.made_for_it) = (for_another, for_another); // (its first input is the hand-over)
        s.mode = mode; // a program that asks (`agy`) is answered by the host in `auto` (the default since `M25-P09`) and asks the person in `default`; one that asks nothing (`local`) ignores it
        s.provider = driver.kind();
        s.codex_thread = chosen.resume_id.clone(); // the conversation the driver brings back (`agy`), else none
        if let Some((account, generation)) = bound {
            (s.account, s.credential_generation) = (Some(account), generation); // the account's home is the program's home, for its whole life (the driver reads it at each start)
        }
        if let (true, Some(id)) = (kind == "agy", s.codex_thread.clone()) {
            crate::chats::seed_resumed_transcript(shared, &mut s, &id, &crate::chats_port::HostAccountsPort); // what was said, from the program's own store: the program's replay of it is dropped (`M25-P26`)
        }
        s.settings = chosen;
    }
    if without_program {
        // opened from its card: the record is shown and the program is not started; it starts at the first input, as a closed tab does (`session.resume`, which the window asks for when the person sends)
        let mut s = session.lock().unwrap();
        s.set_state(State::Disconnected);
        s.set_busy(false);
    } else if let Err(code) = crate::core::start_driver(&driver, shared, &session) {
        let mut s = session.lock().unwrap();
        s.purged = true;
        s.stop_process();
        s.purge_log();
        crate::folders::remove_own(shared, &s.id, s.settings.cwd.is_none()); // the scratch workspace a program in a folder was given
        return Err(code);
    }
    is_there(shared, &session);
    let last = {
        let s = session.lock().unwrap();
        let is_ssh = s.settings.target.as_ref().is_some_and(|t| t.ssh_host.is_some());
        let remembered = if is_ssh { Settings { cwd: None, ..s.settings.clone() } } else { s.settings.clone() };
        crate::folders::last_of(kind, None, mode, &remembered)
    };
    crate::folders::remember(shared, last); // what the new-session form offers again
    Ok(session)
}

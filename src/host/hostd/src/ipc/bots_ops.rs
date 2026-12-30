//! `bot.pin`, `bot.unpin` and `bot.list` (M25-P28a), and the keep-alive of the pinned Bots: the parts of the pinned Bot that make, look at or resume sessions. The record and the rules that need
//! no other module are in `bots.rs` (a leaf); this file is a part of the `ipc` module so that the cycle of the hubs does not grow.
//!
//! A Bot is an ordinary session started in its work directory, in the mode that asks before it writes (the owner's answer to OD-174: it only reads), with the name `Bot` (the person renames it).
//! It always lives: the memory guard does not see it (`bots::unpinned`), and `keep_alive` resumes it when it is found not running, unless the person closed it, its folder is gone, or its
//! conversation is held by another process. A resume that does not hold is tried again after longer and longer waits (`bots::wait_ms`), never in a loop.
//!
//! A session that is there already can be pinned (M25-P37, `pin_session`): it is moved into the folder the person is in (a session of Claude, which the host has measured to resume from another folder with
//! the same conversation) and its old place is kept in the record (`origin`), so that `unpin` puts it back there. A session is moved only while it is idle (`move_to`).

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lico_bots::bot_memory;
use lico_bots::bots::{self, Bot};
use crate::core::{self, Reply, Shared};
use crate::session::{now_secs, obj, State};

pub(super) fn state_dir(shared: &Shared) -> Result<&Path, &'static str> {
    shared.cfg.registry_dir.parent().ok_or("settings_failed")
}

/// The name of a new Bot (M27-P04): `Bot`, whatever the folder is called. The person renames it; a rename is kept.
const NAME: &str = "Bot";

/// `bot.pin`: a Bot for the work directory `dir`, run by the program `kind` (the person's choice, kept with the Bot). One for each directory: `bot_exists` when there is one.
pub(super) fn pin(shared: &Arc<Shared>, dir: &str, kind: &str, account: Option<&str>) -> Reply {
    let state = state_dir(shared)?;
    if !matches!(kind, "claude" | "codex" | "agy") {
        return Err("bad_request");
    }
    let canonical = crate::folder_check::check_folder(shared, dir)?;
    bots::load(state).map_err(|_| "settings_failed")?; // a record that cannot be read is not written over, and no session is made for it
    if bots::of_dir(state, &canonical).is_some() {
        return Err("bot_exists");
    }
    let _pinning = bots::Pinning::begin(&canonical); // until the Bot is written below: a program that is given its tool at its start (agy) starts with it
    let settings = crate::kept::Settings { cwd: Some(canonical.clone()), name: Some(NAME.to_string()), ..crate::kept::Settings::default() };
    let created = crate::new_session::session_create(shared, kind, 0, 0, shared.cfg.payload, account, "default", settings)?;
    let session = created.get("session").and_then(Value::as_str).ok_or("busy")?.to_string();
    let generation = created.get("generation").and_then(Value::as_i64).unwrap_or(1);
    let bot = Bot { id: lico_util::random::random_hex(bots::ID_LEN / 2), dir: canonical.clone(), session: session.clone(), program: kind.to_string(), created_at: now_secs() * 1000, paused: false, origin: None, pinned_at: now_secs() * 1000, former: Vec::new() };
    if let Err(code) = bots::add(state, bot.clone()) {
        let _ = core::session_purge(shared, &session, generation); // the Bot was not recorded: no session is left behind for it
        return Err(code);
    }
    Ok(obj(json!({"bot": bot.id, "address": bot.address(), "dir": canonical, "session": session, "generation": generation})))
}

/// A move of a session is made while the keep-alive waits: a session that is stopped for a move is not a Bot that was lost.
pub(super) static MOVING: Mutex<()> = Mutex::new(());

/// Whether the session runs on another machine (an account of `ssh`): its folder is not one of this machine's.
pub(super) fn remote(shared: &Shared, s: &crate::session::Session) -> bool {
    s.account.as_deref().is_some_and(|id| crate::accounts::of(shared).lock().unwrap().ssh_host(id).is_some())
}

/// The programs the host moves into another folder: those that were measured to take their conversation with them. Measured with the real programs on 2026-12-01 (the report of
/// M25-P37): Claude Code 2.1.333 by hand, Codex and agy by two real turns each (the second answered from the first, the id of the conversation the same all through). A program that is not measured is not moved.
fn movable(provider: &str) -> bool {
    matches!(provider, "claude" | "codex" | "agy")
}

/// The program of a session that has been ended comes back in the folder the session has now, with the same conversation, and says nothing of it (the move says it). Claude and Codex resume their
/// thread, agy loads its conversation; a program that did not come back running is an error, so that the move is undone.
pub(super) fn bring_back(shared: &Arc<Shared>, found: &Arc<Mutex<crate::session::Session>>) -> Result<(), &'static str> {
    let provider = {
        let s = found.lock().unwrap();
        if s.state != State::Disconnected {
            return Err("busy");
        }
        s.provider
    };
    match lico_driver::get(provider) {
        Some(driver) => crate::core::start_driver(&driver, shared, found)?,
        None => crate::program::of_kind(provider).restart_after_change(&crate::program::handle(shared), found)?,
    }
    if found.lock().unwrap().state != State::Running {
        return Err("busy");
    }
    Ok(())
}

/// Whether a session would move to `to` (none: the Bots place), and why not if it cannot: `Ok(false)` it is there already, `Err` a code of the protocol.
fn check_move(shared: &Shared, s: &crate::session::Session, to: Option<&str>) -> Result<bool, &'static str> {
    if s.settings.cwd.as_deref() == to {
        return Ok(false);
    }
    if s.state == State::Exited {
        return Err("session_exited");
    }
    if !movable(s.provider) || s.settings.worktree_repo.is_some() || remote(shared, s) {
        return Err("option_unavailable");
    }
    crate::held::refuse_if_held(s.provider, s.codex_thread.as_deref())?; // another process drives this conversation
    if s.state == State::Running && (s.busy || !s.approvals.is_empty()) {
        return Err("busy");
    }
    Ok(true)
}

/// Put an idle session into the folder `to` (none: the Bots place, a scratch workspace of its own) and bring its program back there with the same conversation. `Ok(false)`: it was there already.
/// Only a session of Claude moves (the host has measured it: `--resume` from another folder keeps the conversation); of the others `option_unavailable`. A turn that runs, or a question
/// that waits for the person, is `busy`: nothing is stopped for a move. A program that does not come back in the new folder is started again in the old one.
fn move_to(shared: &Arc<Shared>, found: &Arc<Mutex<crate::session::Session>>, to: Option<String>) -> Result<bool, &'static str> {
    let _one = MOVING.lock().unwrap_or_else(|e| e.into_inner());
    let (was_running, from) = {
        let mut s = found.lock().unwrap();
        if !check_move(shared, &s, to.as_deref())? {
            return Ok(false);
        }
        let was_running = s.state == State::Running;
        let from = s.settings.cwd.clone();
        if was_running {
            crate::lifecycle::end_program(&mut s);
            s.generation += 1; // every older target is stale: the program is a new one
        }
        s.settings.cwd = to.clone();
        (was_running, from)
    };
    if was_running {
        if let Err(code) = bring_back(shared, found) {
            found.lock().unwrap().settings.cwd = from; // the old place, and the program is tried there once
            let _ = bring_back(shared, found);
            return Err(code);
        }
    }
    let mut s = found.lock().unwrap();
    let place = to.as_deref().map_or("the Bots place".to_string(), |d| d.to_string());
    let line = format!("[moved to {place}]");
    crate::program::of_kind(s.provider).note(&mut s, &line);
    drop(s);
    crate::registry::save(shared);
    Ok(true)
}

/// The folder the person used last that is still there (the first of the list `folders` keeps in `recent_folders.json`): where a pin with no folder named puts a session that is in no folder.
fn newest_recent_folder(shared: &Shared) -> Option<String> {
    crate::folders::stored(shared).0.into_iter().find(|f| lico_reach::is_dir(Path::new(f), lico_reach::PATIENCE) == Some(true))
}

/// `bot.pin` of a session that is there already (M25-P37): it becomes the Bot of the folder `dir` (none named: the folder it is in, else the folder the person used last), moving there if it is
/// not there. `bot_exists` when the folder has a Bot; a session that is a Bot's already is answered with its Bot. The place it left is kept (`origin`) for `unpin`.
pub(super) fn pin_session(shared: &Arc<Shared>, session: &str, generation: Option<i64>, dir: Option<&str>) -> Reply {
    let state = state_dir(shared)?;
    let found = core::find(shared, session).ok_or("unknown_session")?;
    bots::load(state).map_err(|_| "settings_failed")?; // a record that cannot be read is not written over
    let (program, here) = {
        let s = found.lock().unwrap();
        core::check_generation(&s, generation)?;
        if s.state == State::Exited {
            return Err("session_exited");
        }
        (s.provider, s.settings.cwd.clone())
    };
    if let Some(bot) = bots::of_session(state, session) {
        return Ok(obj(json!({"bot": bot.id, "address": bot.address(), "dir": bot.dir, "session": session, "generation": found.lock().unwrap().generation, "moved": false, "origin": bot.origin, "already": true})));
    }
    if !matches!(program, "claude" | "codex" | "agy") {
        return Err("option_unavailable");
    }
    let wanted = match dir {
        Some(d) => d.to_string(),
        None => here.clone().or_else(|| newest_recent_folder(shared)).ok_or("folder_missing")?,
    };
    let canonical = crate::folder_check::check_folder(shared, &wanted)?;
    if bots::of_dir(state, &canonical).is_some() {
        return Err("bot_exists");
    }
    let moved = check_move(shared, &found.lock().unwrap(), Some(&canonical))?; // refused before anything is written
    let origin = moved.then(|| here.clone().unwrap_or_default());
    let now = now_secs() * 1000;
    let bot = Bot { id: lico_util::random::random_hex(bots::ID_LEN / 2), dir: canonical.clone(), session: session.to_string(), program: program.to_string(), created_at: now, paused: false, origin: origin.clone(), pinned_at: now, former: Vec::new() };
    bots::add(state, bot.clone())?; // the Bot is recorded before the program comes back in the folder: the program is told it is a Bot at its start
    if let Err(code) = move_to(shared, &found, Some(canonical.clone())) {
        let _ = bots::remove(state, &bot.id); // it did not move: it is not a Bot
        return Err(code);
    }
    let generation = found.lock().unwrap().generation;
    Ok(obj(json!({"bot": bot.id, "address": bot.address(), "dir": canonical, "session": session, "generation": generation, "moved": moved, "origin": origin})))
}

/// `bot.unpin`: the Bot is no more; its session stays, an ordinary one that the guard may close again, and one that the pin moved goes back to the place it left (a folder that is gone is
/// the Bots place). A session that cannot be moved now (`busy`, a turn is running) leaves the Bot as it is. `unknown_bot` for an address that names none.
pub(super) fn unpin(shared: &Arc<Shared>, address: &str) -> Reply {
    if !bots::valid_text(address) {
        return Err("bad_request");
    }
    let state = state_dir(shared)?;
    let all = bots::load(state).map_err(|_| "settings_failed")?;
    let bot = bots::find(&all, address).cloned().ok_or("unknown_bot")?;
    let mut back = None;
    let moving = match (bot.origin.as_deref(), core::find(shared, &bot.session)) {
        (Some(origin), Some(found)) => {
            let to = (!origin.is_empty()).then(|| crate::folder_check::check_folder(shared, origin).ok()).flatten();
            let checked = check_move(shared, &found.lock().unwrap(), to.as_deref());
            match checked {
                Ok(true) => Some((found, to)),
                Ok(false) | Err("session_exited") => None,
                Err(code) => return Err(code), // the Bot stays as it is
            }
        }
        _ => None,
    };
    let removed = bots::remove(state, &bot.id)?; // it is no Bot when its program comes back where it was
    if let Some((found, to)) = moving {
        match move_to(shared, &found, to.clone()) {
            Ok(true) => back = Some(to.unwrap_or_default()),
            Ok(false) | Err("session_exited") => {}
            Err(code) => {
                let _ = bots::add(state, removed.clone());
                return Err(code);
            }
        }
    }
    lico_search::bot_index::forget(state, &removed.id); // what was made to speed up its search goes with it (a build that runs stops)
    Ok(obj(json!({"bot": removed.id, "session": removed.session, "moved": back.is_some(), "dir": back})))
}

/// `bot.move` (M25-P28d): the Bot `address` works for the folder `dir` from now on, and keeps its address, its note, its session and its program. The person moved the directory and says where it is now; nothing is
/// written in any folder. `dir` is checked as a pin checks it and no other Bot may hold it (`bot_exists`); the Bot's own folder named again is no move. The session is moved as a pin moves one (`check_move`, `move_to`):
/// an idle program comes back in the new folder with the same conversation, a running turn is `busy` and nothing is changed, a session that is not running (its folder is gone, or the person closed it) only gets its new folder.
/// The record is written before the program comes back (its start note names the folder) and is put back as it was when the move does not hold. The folder it leaves is kept as a former folder of the Bot, and the
/// index of its files, made for the old paths, is forgotten.
pub(super) fn move_bot(shared: &Arc<Shared>, address: &str, dir: &str) -> Reply {
    if !bots::valid_text(address) {
        return Err("bad_request");
    }
    let state = state_dir(shared)?;
    let all = bots::load(state).map_err(|_| "settings_failed")?;
    let bot = bots::find(&all, address).ok_or("unknown_bot")?;
    let found = core::find(shared, &bot.session).ok_or("unknown_session")?;
    let canonical = crate::folder_check::check_folder(shared, dir)?;
    if canonical == bot.dir {
        let generation = found.lock().unwrap().generation;
        return Ok(obj(json!({"bot": bot.id, "address": bot.address(), "dir": canonical, "from": canonical, "session": bot.session, "generation": generation, "moved": false, "already": true})));
    }
    if all.iter().any(|b| b.dir == canonical) {
        return Err("bot_exists");
    }
    check_move(shared, &found.lock().unwrap(), Some(&canonical))?; // refused before anything is written
    let (was, moved) = bots::move_record(state, &bot.id.clone(), &canonical, || move_to(shared, &found, Some(canonical.clone())))?;
    lico_search::bot_index::forget(state, &bot.id); // made for the paths of the old folder: made again at the next search
    let generation = found.lock().unwrap().generation;
    Ok(obj(json!({"bot": was.id, "address": was.address(), "dir": canonical, "from": was.dir, "session": was.session, "generation": generation, "moved": moved})))
}

// ---- the tool of the program itself (M25-P37) ----------------------------------------------------------------------------------------------------------------

/// What a program asked for with the tool while its own turn ran: a session is moved only while it is idle, and the program that asks is in a turn, so it is done when the turn is over.
#[derive(Clone, Debug, PartialEq)]
enum Later {
    Pin(Option<String>),
    Unpin(String),
}

static LATER: Mutex<BTreeMap<String, Later>> = Mutex::new(BTreeMap::new());

/// What the host says to the program of a code that refused it (the program tells the person).
fn why(code: &str) -> String {
    let what = match code {
        "busy" => "the session cannot be moved just now",
        "bot_exists" => "this folder has a pinned Bot already",
        "option_unavailable" => "this session cannot be moved into another folder (it is in a git worktree or on another machine); the person can pin it from the folder it is in",
        "read_only" => "another program holds this conversation",
        "session_exited" => "the program of this session has ended",
        "folder_missing" | "folder_not_absolute" | "folder_not_directory" | "folder_unreadable" | "folder_not_answering" | "folder_protected" => "that is not a folder the host can use; ask the person which folder (`dir`)",
        "unknown_bot" => "this session is not a pinned Bot",
        "not_in_folder" => "that conversation was not held in this Bot's folder or below it",
        "record_not_found" => "no conversation has that name here; use a name that `find` gave (provider:id)",
        "no_conversation_yet" => "nothing was said in that conversation",
        "bad_request" => "an argument is missing or wrong (find needs `query`, chat needs `chat`, remember needs `text`)",
        "empty" => "the note has nothing but blanks; write the whole note as text",
        "too_long" => "the note is over 64 KiB; write a shorter whole note and keep what is still needed",
        "bad_text" => "the note may hold text, newlines and tabs only, no other control character",
        "settings_failed" => "the host could not read or write the note in its state folder; a note that was there is as it was",
        _ => "the host refused it",
    };
    format!("{code}: {what}")
}

/// The tool `bot` of a program in the Bots place or a pinned Bot: `status` says where it is, `pin` puts it into a folder (`dir`, else the folder the person used last) and keeps it alive, `unpin` lets it go
/// and puts it back where it was. Only for the session that asks. A move needs the session idle and the program that asks is in its turn, so it is made when the turn is over (`settle_later`).
/// A pinned Bot also reads its folder (M25-P28c): `find` (`query`, perhaps `kind` and `limit`) names the files, commits and conversations that hold every word, `chat` (`chat`, perhaps `before`) reads one conversation that `find` named.
/// Both read and neither writes; a session that is no pinned Bot is refused (`unknown_bot`).
/// A pinned Bot keeps one note of its own (M25-P28c-2), the one thing it writes: `memory` gives it back as it is, `remember` (`text`) replaces it whole (the version before is kept once). The note a call
/// reads or writes is always the one of the session that calls: there is no address to name, so a Bot cannot touch another Bot's note.
pub(crate) fn tool(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<String, String> {
    let state = state_dir(shared).map_err(why)?;
    let found = core::find(shared, caller).ok_or_else(|| why("unknown_session"))?;
    let here = found.lock().unwrap().settings.cwd.clone();
    let bot = bots::of_session(state, caller);
    match arguments.get("action").and_then(Value::as_str) {
        Some("status") => {
            let place = if bot.is_some() { "bot" } else if here.is_none() { "bots" } else { "folder" };
            let waiting = LATER.lock().unwrap().contains_key(caller);
            Ok(json!({"place": place, "address": bot.as_ref().map(Bot::address), "dir": bot.as_ref().map(|b| b.dir.clone()).or(here), "pinned": bot.is_some(), "after_this_turn": waiting.then_some(true),
                      "pin_into": newest_recent_folder(shared)})
            .to_string())
        }
        Some("pin") => {
            let dir = arguments.get("dir").and_then(Value::as_str);
            match pin_session(shared, caller, None, dir) {
                Ok(done) => Ok(json!({"pinned": true, "address": done["address"], "dir": done["dir"], "moved": done["moved"], "already": done.get("already")}).to_string()),
                Err("busy") => {
                    LATER.lock().unwrap().insert(caller.to_string(), Later::Pin(dir.map(str::to_string)));
                    Ok(json!({"pinned": false, "after_this_turn": true, "note": "this session moves into the folder when this turn is over"}).to_string())
                }
                Err(code) => Err(why(code)),
            }
        }
        Some("unpin") => {
            let address = bot.ok_or_else(|| why("unknown_bot"))?.address();
            match unpin(shared, &address) {
                Ok(done) => Ok(json!({"unpinned": true, "moved": done["moved"], "dir": done["dir"]}).to_string()),
                Err("busy") => {
                    LATER.lock().unwrap().insert(caller.to_string(), Later::Unpin(address));
                    Ok(json!({"unpinned": false, "after_this_turn": true, "note": "this session goes back when this turn is over"}).to_string())
                }
                Err(code) => Err(why(code)),
            }
        }
        Some(read @ ("find" | "chat")) => {
            let bot = bot.ok_or_else(|| why("unknown_bot"))?;
            let said = |key: &str| arguments.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
            let whole = |key: &str| match arguments.get(key) {
                Some(Value::Number(n)) => n.as_i64(),
                Some(Value::String(text)) => text.trim().parse().ok(),
                _ => None,
            };
            let answer = if read == "find" {
                let query = said("query").ok_or_else(|| why("bad_request"))?;
                super::bots_read::find(shared, &bot, query, said("kind"), whole("limit").and_then(|n| usize::try_from(n).ok()))
            } else {
                let chat = said("chat").ok_or_else(|| why("bad_request"))?;
                super::bots_read::session(shared, &bot, chat, whole("before"), None)
            };
            let reply = answer.map_err(|code| match code {
                "folder_missing" => "folder_missing: the folder of this Bot is not there any more".to_string(),
                "busy" => "busy: other searches or reads are running; try again in a moment".to_string(),
                _ => why(code),
            })?;
            Ok(reply.get("text").and_then(Value::as_str).map_or_else(|| Value::Object(reply.clone()).to_string(), str::to_string))
        }
        Some("memory") => {
            let bot = bot.ok_or_else(|| why("unknown_bot"))?;
            Ok(match bot_memory::read(state, &bot.id, false).map_err(why)? {
                Some(note) => note.text,
                None => "There is no note yet. Write one with action=remember.".to_string(),
            })
        }
        Some("remember") => {
            let bot = bot.ok_or_else(|| why("unknown_bot"))?;
            let text = arguments.get("text").and_then(Value::as_str).ok_or_else(|| why("bad_request"))?;
            let saved = bot_memory::write(state, &bot.id, text).map_err(why)?;
            let mut answer = json!({"saved": true, "changed": saved.changed, "bytes": saved.meta.bytes, "address": bots::memory_address(&bot.id)});
            if saved.meta.bytes > bot_memory::CONDENSE_BYTES {
                answer["advice"] = json!("the note is over 48 KiB: write a shorter one soon and keep what is still needed (64 KiB is the most)");
            }
            Ok(answer.to_string())
        }
        _ => Err("bad_request: action is status, pin, unpin, find (with `query`), chat (with `chat`), memory or remember (with `text`); pin may name a folder in `dir`".to_string()),
    }
}

/// Called about once a second by the host: what a program asked for in its turn is done now that the session is idle. It is tried once: a refusal is a line in the session's own record.
fn settle_later(shared: &Arc<Shared>) {
    let waiting: Vec<(String, Later)> = LATER.lock().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    for (session, what) in waiting {
        let Some(found) = core::find(shared, &session) else {
            LATER.lock().unwrap().remove(&session);
            continue;
        };
        let idle = {
            let s = found.lock().unwrap();
            s.state != State::Running || (!s.busy && s.approvals.is_empty())
        };
        if !idle || LATER.lock().unwrap().remove(&session).is_none() {
            continue;
        }
        let done = match &what {
            Later::Pin(dir) => pin_session(shared, &session, None, dir.as_deref()).map(|_| ()),
            Later::Unpin(address) => unpin(shared, address).map(|_| ()),
        };
        if let Err(code) = done {
            let mut s = found.lock().unwrap();
            crate::program::of_kind("claude").note(&mut s, &format!("[{}: {code}]", if matches!(what, Later::Pin(_)) { "pin failed" } else { "unpin failed" }));
        }
    }
}

/// `bot.list`: every Bot with its folder, its session and the state of the session.
pub(super) fn list(shared: &Arc<Shared>) -> Reply {
    let state = state_dir(shared)?;
    let found = bots::load(state).map_err(|_| "settings_failed")?;
    let items: Vec<Value> = found
        .iter()
        .map(|b| {
            let mut item = b.json(lico_reach::is_dir(Path::new(&b.dir), lico_reach::PATIENCE) == Some(false));
            if let Some(note) = bot_memory::meta(state, &b.id) {
                item["memory_bytes"] = json!(note.bytes);
                item["memory_at"] = json!(note.at);
            }
            if let Some(s) = core::find(shared, &b.session) {
                item["state"] = json!(core::state_name(&s.lock().unwrap()));
            }
            item
        })
        .collect();
    Ok(obj(json!({"bots": items})))
}

/// `bot.memory`: the memory note of a Bot (M25-P28c-2) for the person's own programs (`lico bot memory`); `previous` asks for the version before it. A note stays in the state folder when its Bot is let go, so the
/// note of a Bot that is not pinned any more is read by its address for as long as the file is there; an address that names neither a pinned Bot nor a note is `unknown_bot`. A Bot that has no note yet answers
/// with no text (`bytes` 0, `at` null). Nothing is written here: the note is written only by the Bot itself, through the tool.
pub(super) fn memory(shared: &Arc<Shared>, address: &str, previous: bool) -> Reply {
    let state = state_dir(shared)?;
    let id = bots::parse_memory_address(address).ok_or("bad_request")?;
    let pinned = bots::load(state).map_err(|_| "settings_failed")?.iter().any(|b| b.id == id);
    if !pinned && bot_memory::meta(state, id).is_none() {
        return Err("unknown_bot");
    }
    let note = bot_memory::read(state, id, previous)?;
    let (text, bytes, at) = note.map_or((String::new(), 0, None), |n| (n.text, n.meta.bytes, Some(n.meta.at)));
    Ok(obj(json!({"bot": id, "address": bots::memory_address(id), "pinned": pinned, "previous": previous, "text": text, "bytes": bytes, "at": at})))
}

/// The person closed a session (`by` is the guard's word only when the guard did): a Bot closed by the person is not brought back by the host.
pub(super) fn closed(shared: &Shared, session: &str, by: Option<&str>) {
    if by != Some("guard") {
        if let Ok(state) = state_dir(shared) {
            bots::set_paused(state, session, true);
        }
    }
}

/// The person brought a session back: a Bot is kept alive again.
pub(super) fn resumed(shared: &Shared, session: &str) {
    if let Ok(state) = state_dir(shared) {
        bots::set_paused(state, session, false);
    }
}

/// A session was deleted: if it was a Bot's, the address names nothing any more.
pub(super) fn purged(shared: &Shared, session: &str) {
    if let Ok(state) = state_dir(shared) {
        let bot = bots::of_session(state, session);
        if bot.as_ref().is_some_and(|b| b.origin.as_deref() == Some("")) {
            crate::folders::remove_scratch(shared, session, true); // the session came from the Bots place: its scratch workspace is still there, and the delete of a session in a folder does not look for it
        }
        bots::forget_session(state, session);
        if let Some(bot) = bot {
            lico_search::bot_index::forget(state, &bot.id); // its index goes with it
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// What the host remembers of its tries to bring a Bot back: how many in a row, and when the last was (milliseconds).
static TRIES: Mutex<BTreeMap<String, (u32, Option<u64>)>> = Mutex::new(BTreeMap::new());
static LAST_SCAN: AtomicU64 = AtomicU64::new(0);

/// Called about once a second by the host: brings back the first pinned Bot that is not running (one at a time), if its turn has come.
pub(super) fn keep_alive(shared: &Arc<Shared>) {
    settle_later(shared);
    let pace = bots::pace(); // 5 s and 30 s as the host runs; the tests shorten both
    let now = now_ms();
    if shared.started.elapsed() < Duration::from_millis(pace.scan_ms) || now.saturating_sub(LAST_SCAN.load(Ordering::Relaxed)) < pace.scan_ms {
        return;
    }
    LAST_SCAN.store(now, Ordering::Relaxed);
    let Ok(state) = state_dir(shared) else { return };
    let Ok(found) = bots::load(state) else { return };
    for bot in found.iter().filter(|b| !b.paused && lico_reach::is_dir(Path::new(&b.dir), lico_reach::PATIENCE) == Some(true)) {
        let Some(session) = core::find(shared, &bot.session) else { continue };
        let Ok(_not_moving) = MOVING.try_lock() else { return }; // a session is being moved (M25-P37): not lost, and looked at again at the next scan
        let (running, resumable, generation) = {
            let s = session.lock().unwrap();
            (s.state == State::Running, s.state == State::Disconnected, s.generation as i64)
        };
        let mut tries = TRIES.lock().unwrap();
        let (count, last) = tries.entry(bot.session.clone()).or_insert((0, None));
        if running {
            if bots::stayed_up(*last, now) {
                (*count, *last) = (0, None); // it has stayed up: the next loss starts the waits again
            }
            continue;
        }
        if !resumable || !bots::due(*count, *last, now, pace.retry_ms) {
            continue;
        }
        (*count, *last) = (*count + 1, Some(now));
        drop(tries);
        let prov_sid = session.lock().unwrap().codex_thread.clone();
        let resumed = crate::held::refuse_resume(shared, &bot.session).and_then(|()| core::session_resume_keeping(shared, &bot.session, generation));
        crate::lifecycle::log_resume("session.resume", &bot.session, prov_sid.as_deref(), false, false, Some("host:bot_keepalive"), &resumed);
        if resumed.is_ok() {
            crate::input::again(shared, &bot.session); // the program ended by itself: what it had not taken up is not lost with it
            crate::guard::clear(&bot.session);
        }
        return; // one at a time
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    fn valid(request: Value) -> bool {
        super::super::valid_request("bot.pin", request.as_object().unwrap())
    }

    #[test]
    fn a_bot_brought_back_after_a_move_is_started_again_by_the_program_of_its_provider_with_no_note_of_a_reconnection() {
        use crate::session::{Session, State};
        use std::sync::{Arc, Mutex};
        for provider in ["claude", "codex"] {
            let dir = std::env::temp_dir().join(format!("lico_bring_{provider}_{}", lico_util::random::random_hex(6)));
            let shared = crate::test_shared::shared(&dir);
            let mut s = Session::new("s5a5a5a5a".into(), false, &shared.cfg.log_dir, 500, 20);
            s.provider = provider;
            s.state = State::Disconnected;
            let found = Arc::new(Mutex::new(s));
            shared.sessions.write().unwrap().push(found.clone());
            let (result, said) = crate::program_calls_tests::asked(|_| super::bring_back(&shared, &found));
            assert_eq!(result, Ok(()), "{provider}");
            assert_eq!(said, [format!("{provider} restart")]);
        }
    }

    #[test]
    fn only_the_programs_that_were_measured_to_take_their_conversation_along_are_moved() {
        for measured in ["claude", "codex", "agy"] {
            assert!(super::movable(measured), "{measured}: measured 2026-12-01");
        }
        for not_measured in ["local", "llm", "", "Claude"] {
            assert!(!super::movable(not_measured), "{not_measured:?} is not moved");
        }
    }

    #[test]
    fn a_pin_is_of_a_new_session_or_of_one_that_is_there_and_never_a_mix() {
        assert!(valid(json!({"op": "bot.pin", "dir": "/work/a", "kind": "claude"})));
        assert!(valid(json!({"op": "bot.pin", "dir": "/work/a", "kind": "codex", "account": "a1"})));
        assert!(valid(json!({"op": "bot.pin", "session": "s0000000000000001"})), "a session, in the folder it is in");
        assert!(valid(json!({"op": "bot.pin", "session": "s0000000000000001", "generation": 3, "dir": "/work/a"})));
        for bad in [
            json!({"op": "bot.pin"}),
            json!({"op": "bot.pin", "dir": "/work/a"}),
            json!({"op": "bot.pin", "kind": "claude"}),
            json!({"op": "bot.pin", "dir": "/work/a", "kind": "claude", "generation": 1}),
            json!({"op": "bot.pin", "session": "s0000000000000001", "kind": "claude"}),
            json!({"op": "bot.pin", "session": "s0000000000000001", "account": "a1"}),
            json!({"op": "bot.pin", "session": "s0000000000000001", "generation": 0}),
            json!({"op": "bot.pin", "session": "s0000000000000001", "dir": "a\u{0}b"}),
            json!({"op": "bot.pin", "session": "s0000000000000001", "extra": true}),
        ] {
            assert!(!valid(bad.clone()), "{bad}");
        }
    }
}

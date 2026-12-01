//! `bot.pin`, `bot.unpin` and `bot.list` (M25-P28a), and the keep-alive of the pinned Bots: the parts of the pinned Bot that make, look at or resume sessions. The record and the rules that need
//! no other module are in `bots.rs` (a leaf); this file is a part of the `ipc` module so that the cycle of the hubs does not grow.
//!
//! A Bot is an ordinary session started in its work directory, in the mode that asks before it writes (the owner's answer to OD-174: it only reads), with a name made from the folder's own.
//! It always lives: the memory guard does not see it (`bots::unpinned`), and `keep_alive` resumes it when it is found not running, unless the person closed it, its folder is gone, or its
//! conversation is held by another process. A resume that does not hold is tried again after longer and longer waits (`bots::wait_ms`), never in a loop.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::bots::{self, Bot};
use crate::core::{self, Reply, Shared};
use crate::session::{now_secs, obj, State};

fn state_dir(shared: &Shared) -> Result<&Path, &'static str> {
    shared.cfg.registry_dir.parent().ok_or("settings_failed")
}

/// `Bot <the folder's own name>`, within the bound of a name and without the characters a name may not hold.
fn name_of(dir: &str) -> String {
    let base: String = Path::new(dir).file_name().map(|n| n.to_string_lossy().chars().filter(|c| !crate::folders::refused_char(*c)).collect()).unwrap_or_default();
    format!("Bot {base}").trim().chars().take(crate::folders::MAX_NAME).collect()
}

/// `bot.pin`: a Bot for the work directory `dir`, run by the program `kind` (the person's choice, kept with the Bot). One for each directory: `bot_exists` when there is one.
pub(super) fn pin(shared: &Arc<Shared>, dir: &str, kind: &str, account: Option<&str>) -> Reply {
    let state = state_dir(shared)?;
    if !matches!(kind, "claude" | "codex" | "agy") {
        return Err("bad_request");
    }
    let canonical = crate::folders::check_folder(shared, dir)?;
    bots::load(state).map_err(|_| "settings_failed")?; // a record that cannot be read is not written over, and no session is made for it
    if bots::of_dir(state, &canonical).is_some() {
        return Err("bot_exists");
    }
    let settings = crate::folders::Settings { cwd: Some(canonical.clone()), name: Some(name_of(&canonical)), ..crate::folders::Settings::default() };
    let created = crate::new_session::session_create(shared, kind, 0, 0, shared.cfg.payload, account, "default", settings)?;
    let session = created.get("session").and_then(Value::as_str).ok_or("busy")?.to_string();
    let generation = created.get("generation").and_then(Value::as_i64).unwrap_or(1);
    let bot = Bot { id: core::random_hex(bots::ID_LEN / 2), dir: canonical.clone(), session: session.clone(), program: kind.to_string(), created_at: now_secs() * 1000, paused: false };
    if let Err(code) = bots::add(state, bot.clone()) {
        let _ = core::session_purge(shared, &session, generation); // the Bot was not recorded: no session is left behind for it
        return Err(code);
    }
    Ok(obj(json!({"bot": bot.id, "address": bot.address(), "dir": canonical, "session": session, "generation": generation})))
}

/// `bot.unpin`: the Bot is no more; its session stays, an ordinary one that the guard may close again. `unknown_bot` for an address that names none.
pub(super) fn unpin(shared: &Arc<Shared>, address: &str) -> Reply {
    let id = bots::parse_address(address).ok_or("bad_request")?;
    let removed = bots::remove(state_dir(shared)?, id)?;
    Ok(obj(json!({"bot": removed.id, "session": removed.session})))
}

/// `bot.list`: every Bot with its folder, its session and the state of the session.
pub(super) fn list(shared: &Arc<Shared>) -> Reply {
    let found = bots::load(state_dir(shared)?).map_err(|_| "settings_failed")?;
    let items: Vec<Value> = found
        .iter()
        .map(|b| {
            let mut item = b.json(!Path::new(&b.dir).is_dir());
            if let Some(s) = core::find(shared, &b.session) {
                item["state"] = json!(core::state_name(&s.lock().unwrap()));
            }
            item
        })
        .collect();
    Ok(obj(json!({"bots": items})))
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
        bots::forget_session(state, session);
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
    let pace = bots::pace(); // 5 s and 30 s as the host runs; the tests shorten both
    let now = now_ms();
    if shared.started.elapsed() < Duration::from_millis(pace.scan_ms) || now.saturating_sub(LAST_SCAN.load(Ordering::Relaxed)) < pace.scan_ms {
        return;
    }
    LAST_SCAN.store(now, Ordering::Relaxed);
    let Ok(state) = state_dir(shared) else { return };
    let Ok(found) = bots::load(state) else { return };
    for bot in found.iter().filter(|b| !b.paused && Path::new(&b.dir).is_dir()) {
        let Some(session) = core::find(shared, &bot.session) else { continue };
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
        let resumed = crate::held::refuse_resume(shared, &bot.session).and_then(|()| core::session_resume(shared, &bot.session, generation));
        if resumed.is_ok() {
            crate::guard::clear(&bot.session);
        }
        return; // one at a time
    }
}

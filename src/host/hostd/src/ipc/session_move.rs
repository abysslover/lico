//! `session.move`: move a single session's working directory (`cwd`) to another local folder.
//!
//! Supported providers: `claude`, `codex`, `agy`, and local-dir `local`.
//! - `mode: "in_place"`: stop the idle provider, update `s.settings.cwd`, restart with the same conversation ID.
//!   On restart failure, restore the old `cwd` and attempt to bring the program back in the old folder.
//! - `mode: "renew"`: cross-folder `session.renew` writing the handoff record into `<NEW>/.lico/doc/handoffs/`
//!   and starting a fresh conversation in `<NEW>` (keeping the earlier conversation in `Session::earlier`).
//! - `mode: "auto"` (default): try `in_place` first; if an active provider refuses in-place resume in `<NEW>`
//!   and the session has a conversation, seamlessly fall back to cross-folder `renew`.
//! - Disconnected (non-archived) sessions under `auto` or `in_place` simply retarget `cwd` without spawning
//!   a process (`how: "retargeted"`).
//! - Pinned Bots are refused via direct `session.move` (`bot_pinned`) so Bot dir metadata stays in sync;
//!   `bot.move` and `project.migrate` call `move_session_inner` with `allow_bot: true` inside `bots::move_record`.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{json, Map, Value};

use crate::core::{self, Reply, Shared};
use crate::session::{obj, Session, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MoveMode {
    Auto,
    InPlace,
    Renew,
}

impl MoveMode {
    pub(super) fn parse(raw: Option<&str>) -> Result<Self, &'static str> {
        match raw {
            None | Some("auto") => Ok(Self::Auto),
            Some("in_place") => Ok(Self::InPlace),
            Some("renew") => Ok(Self::Renew),
            Some(_) => Err("bad_request"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MoveOutcome {
    pub session: String,
    pub provider: &'static str,
    pub generation: u64,
    pub from: Option<String>,
    pub dir: String,
    pub how: &'static str,
    pub path: Option<String>,
}

/// Strict request shape validation for `session.move` (mirroring `spec/protocol/requests.json`).
pub(super) fn valid(request: &Map<String, Value>) -> bool {
    let ok = request.iter().all(|(k, v)| match k.as_str() {
        "op" => true,
        "v" => v.as_i64() == Some(1),
        "id" | "session" => matches!(v, Value::String(s) if s.chars().count() <= 64),
        "generation" => v.as_i64().is_some_and(|i| i >= 1),
        "dir" => matches!(v, Value::String(s) if lico_util::shape::valid_path_shape(s)),
        "mode" => matches!(v.as_str(), Some("auto" | "in_place" | "renew")),
        _ => false,
    });
    ok && ["session", "generation", "dir"].iter().all(|k| request.contains_key(*k))
}

pub(super) fn movable_provider(provider: &str) -> bool {
    matches!(provider, "claude" | "codex" | "agy" | "local")
}

/// Whether `s` works on a remote machine's filesystem (SSH account or SSH-hosted local pane).
pub(super) fn is_remote(shared: &Shared, s: &Session) -> bool {
    super::bots_ops::remote(shared, s)
        || (s.provider == "local"
            && s.settings.target.as_ref().is_some_and(|t| t.ssh_host.is_some() && t.pane_host != lico_driver::PaneHost::Local))
}

/// Pre-flight check whether `s` can move to canonical `target`.
/// Returns `Ok(false)` if already at `target`, `Ok(true)` if movable, or a protocol error code.
pub(super) fn check_movable(shared: &Shared, s: &Session, target: &str, allow_bot: bool) -> Result<bool, &'static str> {
    if s.purged {
        return Err("unknown_session");
    }
    if s.state == State::Exited {
        return Err("session_exited");
    }
    if !allow_bot
        && shared
            .cfg
            .registry_dir
            .parent()
            .is_some_and(|state| lico_bots::bots::of_session(state, &s.id).is_some())
    {
        return Err("bot_pinned");
    }
    if crate::chats::archived::shown(s) {
        return Err("archived");
    }
    if !movable_provider(s.provider) || s.settings.worktree_repo.is_some() || is_remote(shared, s) {
        return Err("option_unavailable");
    }
    if s.going_on || s.renewing {
        return Err("busy");
    }
    crate::held::refuse_if_held(s.provider, s.codex_thread.as_deref())?;
    if s.state == State::Running && (s.busy || !s.approvals.is_empty()) {
        return Err("busy");
    }
    Ok(s.settings.cwd.as_deref() != Some(target))
}

/// Bring back a moved session and confirm live `agy`/`claude` processes actually opened up before committing the move.
fn bring_back_checked(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>) -> Result<(), &'static str> {
    found.lock().unwrap().opened = false;
    super::bots_ops::bring_back(shared, found)?;
    let needs_open = {
        let s = found.lock().unwrap();
        s.provider == "agy" || (s.provider == "claude" && s.claude.is_some())
    };
    if needs_open {
        super::renewed::opens_up(found, super::renewed::OPEN_WAIT, &|| Ok(()))?;
    }
    Ok(())
}

/// Internal session move shared by `session.move` and `project.migrate`.
/// `target` must already be canonicalized via `folder_check::check_folder`.
pub(super) fn move_session_inner(
    shared: &Arc<Shared>,
    found: &Arc<Mutex<Session>>,
    target: String,
    mode: MoveMode,
    allow_bot: bool,
    start_disconnected_on_renew: bool,
) -> Result<MoveOutcome, &'static str> {
    let _one = super::bots_ops::MOVING.lock().unwrap_or_else(|e| e.into_inner());
    let (sid, provider, was_running, from, cur_gen, has_conv) = {
        let s = found.lock().unwrap();
        if !check_movable(shared, &s, &target, allow_bot)? {
            return Ok(MoveOutcome {
                session: s.id.clone(),
                provider: s.provider,
                generation: s.generation,
                from: s.settings.cwd.clone(),
                dir: target,
                how: "already",
                path: None,
            });
        }
        (
            s.id.clone(),
            s.provider,
            s.state == State::Running,
            s.settings.cwd.clone(),
            s.generation,
            s.codex_thread.is_some() || s.provider == "local",
        )
    };

    if mode == MoveMode::Renew && (was_running || start_disconnected_on_renew) {
        let rep = super::renewed::move_renew(shared, &sid, cur_gen as i64, target.clone())?;
        return Ok(MoveOutcome {
            session: rep.get("session").and_then(Value::as_str).unwrap_or(&sid).to_string(),
            provider,
            generation: rep.get("generation").and_then(Value::as_u64).unwrap_or(cur_gen),
            from,
            dir: target,
            how: "renewed",
            path: rep.get("path").and_then(Value::as_str).map(str::to_string),
        });
    }

    if !was_running {
        {
            let mut s = found.lock().unwrap();
            s.settings.cwd = Some(target.clone());
            crate::program::of_kind(s.provider).note(&mut s, &format!("[moved to {target}]"));
        }
        crate::registry::save(shared);
        let out_gen = found.lock().unwrap().generation;
        return Ok(MoveOutcome { session: sid, provider, generation: out_gen, from, dir: target, how: "retargeted", path: None });
    }

    let new_gen = {
        let mut s = found.lock().unwrap();
        crate::lifecycle::end_program(&mut s);
        s.generation += 1;
        s.settings.cwd = Some(target.clone());
        s.generation
    };

    match bring_back_checked(shared, found) {
        Ok(()) => {
            let out_gen = {
                let mut s = found.lock().unwrap();
                crate::program::of_kind(s.provider).note(&mut s, &format!("[moved to {target}]"));
                s.generation
            };
            crate::registry::save(shared);
            Ok(MoveOutcome { session: sid, provider, generation: out_gen, from, dir: target, how: "in_place", path: None })
        }
        Err(code) => {
            {
                let mut s = found.lock().unwrap();
                if s.state == State::Running {
                    crate::lifecycle::end_program(&mut s);
                }
                s.settings.cwd = from.clone();
            }
            if mode == MoveMode::Auto && has_conv {
                if let Ok(rep) = super::renewed::move_renew(shared, &sid, new_gen as i64, target.clone()) {
                    return Ok(MoveOutcome {
                        session: rep.get("session").and_then(Value::as_str).unwrap_or(&sid).to_string(),
                        provider,
                        generation: rep.get("generation").and_then(Value::as_u64).unwrap_or(new_gen),
                        from,
                        dir: target,
                        how: "renewed",
                        path: rep.get("path").and_then(Value::as_str).map(str::to_string),
                    });
                }
            }
            if from.as_deref().map_or(true, |d| Path::new(d).is_dir()) {
                let _ = super::bots_ops::bring_back(shared, found);
            }
            crate::registry::save(shared);
            Err(code)
        }
    }
}

/// `session.move` IPC handler (socket-only).
pub(super) fn run(shared: &Arc<Shared>, session: &str, generation: i64, dir: &str, mode_raw: Option<&str>) -> Reply {
    let mode = MoveMode::parse(mode_raw)?;
    let found = core::find(shared, session).ok_or("unknown_session")?;
    {
        let s = found.lock().unwrap();
        core::check_generation(&s, Some(generation))?;
    }
    let canonical = crate::folder_check::check_folder(shared, dir)?;
    let out = move_session_inner(shared, &found, canonical, mode, false, true)?;
    let mut reply = obj(json!({
        "session": out.session,
        "generation": out.generation,
        "from": out.from,
        "dir": out.dir,
        "how": out.how,
    }));
    if let Some(path) = out.path {
        reply.insert("path".into(), json!(path));
    }
    Ok(reply)
}

#[cfg(test)]
#[path = "session_move_tests.rs"]
mod tests;

//! `project.migrate`: atomic, non-destructive end-to-end project migration across local directories.
//!
//! Executes the exact 5-step pipeline (with `dry_run` pre-flight):
//! 0. Pre-flight validation (`dir` exists & allowed, `from`/`project` resolution, target board collision check,
//!    busy/held session blocking check — zero writes on any refusal).
//! 1. Optional archive snapshot (`lico_archive::trigger_once_async` or `run_once_sync` when `wait_archive: true`).
//! 2. Copy `<OLD>/.lico/doc/handoffs/` -> `<NEW>/.lico/doc/handoffs/` (preserving `0700`/`0600` + `.gitignore`,
//!    skipping symlinks and identical files) and rewrite `<handoff_dir>/<sid>/given` inbox entries.
//! 3. Rebind Decision Board (`projects.json` -> `root_of(NEW)`, preserving `project_id` and `board.sqlite`)
//!    BEFORE moving any session so no fresh empty board is accidentally created.
//! 4. Move matched sessions (`session_move`).
//! 5. Rewrite `settings.json` (`last_cwd`, `dir_history`, `dir_bookmarks`), `recent_folders.json`, and
//!    `workspace::Tagged` terminal/browser tabs.

use std::path::Path;
use std::sync::{Arc, Mutex};

use lico_board::project;
use lico_host_guard::handoff_migrate;
use serde_json::{json, Map, Value};

use super::session_move::{self, state_dir, MoveMode};
use crate::core::{Reply, Shared};
use crate::session::{obj, Session, State};

static MIGRATING: Mutex<()> = Mutex::new(());

/// Strict request shape validation for `project.migrate` (mirroring `spec/protocol/requests.json`).
pub(super) fn valid(request: &Map<String, Value>) -> bool {
    let ok = request.iter().all(|(k, v)| match k.as_str() {
        "op" => true,
        "v" => v.as_i64() == Some(1),
        "id" => matches!(v, Value::String(s) if s.chars().count() <= 64),
        "from" | "dir" => matches!(v, Value::String(s) if lico_util::shape::valid_path_shape(s)),
        "project" => matches!(v, Value::String(s) if project::valid_id(s)),
        "mode" => matches!(v.as_str(), Some("auto" | "in_place" | "renew")),
        "sessions" => matches!(v.as_str(), Some("all" | "open" | "none")),
        "archive" | "wait_archive" | "dry_run" => v.is_boolean(),
        _ => false,
    });
    ok && request.contains_key("dir") && (request.contains_key("from") || request.contains_key("project"))
}

fn board_err(err: lico_board::Error) -> &'static str {
    match err {
        lico_board::Error::Refused("project_exists") => "project_exists",
        lico_board::Error::Refused("dir_missing") => "folder_missing",
        lico_board::Error::Refused("not_a_dir") => "folder_not_directory",
        lico_board::Error::Refused("folder_not_answering") => "folder_not_answering",
        lico_board::Error::NotFound | lico_board::Error::Refused("bad_project") => "bad_request",
        _ => "settings_failed",
    }
}

fn normalize_source(raw: &str) -> Result<String, &'static str> {
    if !lico_os::rooted(raw) {
        return Err("folder_not_absolute");
    }
    if let Ok(real) = lico_os::real_path(raw) {
        return Ok(real.to_string_lossy().to_string());
    }
    let trimmed = raw.trim_end_matches('/');
    Ok(if trimmed.is_empty() { "/".to_string() } else { trimmed.to_string() })
}

struct PlannedSession {
    found: Arc<Mutex<Session>>,
    id: String,
    provider: &'static str,
    from: String,
    target_dir: String,
    generation: u64,
    planned_how: &'static str,
    disconnected: bool,
}

fn planned_how(running: bool, mode: MoveMode) -> &'static str {
    if !running {
        "retargeted"
    } else if mode == MoveMode::Renew {
        "renewed"
    } else {
        "in_place"
    }
}

/// `project.migrate` IPC handler (socket-only).
pub(super) fn run(shared: &Arc<Shared>, request: &Map<String, Value>) -> Reply {
    let _guard = MIGRATING.lock().unwrap_or_else(|e| e.into_inner());
    let state = state_dir(shared)?;

    let mode = MoveMode::parse(request.get("mode").and_then(Value::as_str))?;
    let sessions_scope = request.get("sessions").and_then(Value::as_str).unwrap_or("all");
    let archive_on = request.get("archive").and_then(Value::as_bool).unwrap_or(true);
    let wait_archive = request.get("wait_archive").and_then(Value::as_bool).unwrap_or(false);
    let dry_run = request.get("dry_run").and_then(Value::as_bool).unwrap_or(false);

    let dir_raw = request.get("dir").and_then(Value::as_str).ok_or("bad_request")?;
    let to = crate::folder_check::check_folder(shared, dir_raw)?;
    let board_root = project::root_of(Path::new(&to)).map_err(board_err)?.to_string_lossy().to_string();

    let proj_arg = request.get("project").and_then(Value::as_str);
    let from_arg = request.get("from").and_then(Value::as_str);

    let (proj, from_str) = match (proj_arg, from_arg) {
        (Some(pid), Some(raw_from)) => {
            let p = project::get(state, pid).map_err(board_err)?;
            let f = normalize_source(raw_from)?;
            (Some(p), f)
        }
        (Some(pid), None) => {
            let p = project::get(state, pid).map_err(board_err)?;
            let f = p.dir.clone();
            (Some(p), f)
        }
        (None, Some(raw_from)) => {
            let f = normalize_source(raw_from)?;
            let p = project::find_for_dir(state, &f).map_err(board_err)?;
            (p, f)
        }
        (None, None) => return Err("bad_request"),
    };

    let would_move_board = project::check_move_target(state, proj.as_ref().map(|p| p.id.as_str()), &board_root).map_err(board_err)?;

    if from_str == to {
        return Ok(obj(json!({
            "dry_run": dry_run,
            "ready": true,
            "already": true,
            "from": from_str,
            "dir": to,
            "project": proj.as_ref().map(|p| p.id.clone()),
            "project_dir": proj.as_ref().map(|p| p.dir.clone()),
            "board_moved": false,
            "handoffs": {"copied": 0, "skipped": 0, "renamed": 0, "inboxes_updated": 0, "entries_rewritten": 0},
            "sessions": [],
            "skipped": [],
            "blocking": [],
            "settings_updated": false,
            "workspace_tabs_updated": 0,
            "archive": "skipped",
        })));
    }

    let mut blocking: Vec<Value> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    let mut planned_sessions: Vec<PlannedSession> = Vec::new();
    if sessions_scope != "none" {
        let all_sessions = shared.sessions.read().unwrap().clone();
        for found in all_sessions {
            let (sid, provider, running, generation, tab_closed, cwd, wt_repo, purged, exited, archived, remote) = {
                let s = found.lock().unwrap();
                (
                    s.id.clone(),
                    s.provider,
                    s.state == State::Running,
                    s.generation,
                    s.tab_closed,
                    s.settings.cwd.clone(),
                    s.settings.worktree_repo.clone(),
                    s.purged,
                    s.state == State::Exited,
                    crate::chats::archived::shown(&s),
                    session_move::is_remote(shared, &s),
                )
            };
            if purged || exited || archived || remote {
                continue;
            }
            if wt_repo.as_deref().and_then(|r| crate::host_settings::remap_path(r, &from_str, &to)).is_some() {
                skipped.push(json!({"session": sid, "reason": "worktree_unsupported"}));
                continue;
            }
            let Some(old_cwd) = cwd else { continue };
            let Some(remapped) = crate::host_settings::remap_path(&old_cwd, &from_str, &to) else { continue };
            if sessions_scope == "open" && tab_closed {
                continue;
            }
            let target_dir = if remapped == to {
                to.clone()
            } else {
                crate::folder_check::check_folder(shared, &remapped).unwrap_or_else(|_| to.clone())
            };
            let check = {
                let s = found.lock().unwrap();
                session_move::check_movable(shared, &s, &target_dir)
            };
            match check {
                Ok(true) => planned_sessions.push(PlannedSession {
                    found,
                    id: sid,
                    provider,
                    from: old_cwd,
                    target_dir,
                    generation,
                    planned_how: planned_how(running, mode),
                    disconnected: !running,
                }),
                Ok(false) => {}
                Err("option_unavailable") => skipped.push(json!({"session": sid, "reason": "option_unavailable"})),
                Err(reason) => blocking.push(json!({"session": sid, "reason": reason})),
            }
        }
    }

    if dry_run {
        let handoff_files = handoff_migrate::count_handoffs(Path::new(&from_str));
        let (inboxes, entries) = handoff_migrate::count_given_entries(&shared.cfg.handoff_dir, Path::new(&from_str));
        let sessions_json: Vec<Value> = planned_sessions
            .iter()
            .map(|s| json!({"session": s.id, "provider": s.provider, "from": s.from, "dir": s.target_dir, "how": s.planned_how, "generation": s.generation}))
            .collect();
        return Ok(obj(json!({
            "dry_run": true,
            "ready": blocking.is_empty(),
            "from": from_str,
            "dir": to,
            "project": proj.as_ref().map(|p| p.id.clone()),
            "project_dir": proj.as_ref().map(|p| if would_move_board { board_root.clone() } else { p.dir.clone() }),
            "board_moved": would_move_board,
            "handoffs": {"copied": handoff_files, "skipped": 0, "renamed": 0, "inboxes_updated": inboxes, "entries_rewritten": entries},
            "sessions": sessions_json,
            "skipped": skipped,
            "blocking": blocking,
            "settings_updated": false,
            "workspace_tabs_updated": 0,
            "archive": "skipped",
        })));
    }

    if let Some(first) = blocking.first() {
        let code = first["reason"].as_str().unwrap_or("busy");
        return Err(match code {
            "busy" => "busy",
            "read_only" => "read_only",
            "folder_missing" => "folder_missing",
            "folder_not_directory" => "folder_not_directory",
            "folder_protected" => "folder_protected",
            "folder_unreadable" => "folder_unreadable",
            "folder_not_answering" => "folder_not_answering",
            "archived" => "archived",
            "session_exited" => "session_exited",
            _ => "busy",
        });
    }

    // Step 1: Optional archive snapshot
    let archive_status = if !archive_on {
        "skipped"
    } else if wait_archive {
        lico_archive::run_once_sync()
    } else {
        lico_archive::trigger_once_async()
    };

    // Step 2: Copy handoffs and `.lico/images/`, and rewrite inbox `given` paths
    let copy = handoff_migrate::copy_handoffs(Path::new(&from_str), Path::new(&to)).map_err(|_| "write_failed")?;
    let _ = handoff_migrate::copy_images(Path::new(&from_str), Path::new(&to)).map_err(|_| "write_failed")?;
    let (inboxes_updated, entries_rewritten) =
        handoff_migrate::rewrite_inboxes(&shared.cfg.handoff_dir, Path::new(&from_str), Path::new(&to), &copy.map).map_err(|_| "write_failed")?;

    // Step 3: Rebind Decision Board BEFORE moving any session
    let mut board_moved = false;
    if let Some(ref p) = proj {
        if would_move_board {
            let moved = project::move_to(state, &p.id, Path::new(&board_root)).map_err(board_err)?;
            board_moved = moved.is_some();
        }
    }
    let project_dir = proj.as_ref().map(|p| if board_moved { board_root.clone() } else { p.dir.clone() });

    // Step 4: Move matched sessions
    let mut sessions_json: Vec<Value> = Vec::new();
    for ps in planned_sessions {
        let effective_mode = if ps.disconnected { MoveMode::InPlace } else { mode };
        match session_move::move_session_inner(shared, &ps.found, ps.target_dir.clone(), effective_mode, false) {
            Ok(out) => sessions_json.push(json!({
                "session": out.session,
                "provider": out.provider,
                "from": ps.from,
                "dir": out.dir,
                "how": out.how,
                "generation": out.generation,
            })),
            Err(reason) => skipped.push(json!({"session": ps.id, "reason": reason})),
        }
    }
    crate::registry::save(shared);

    // Step 5: Host settings, recent folders, and live workspace tags
    let rewrite_history = sessions_scope != "none";
    let settings_updated = crate::host_settings::migrate_paths_opts(&shared.cfg.handoff_dir, &from_str, &to, rewrite_history).unwrap_or(false);
    crate::folders::migrate_recent(shared, &from_str, &to);
    let old_ws = proj.as_ref().map(|p| p.dir.clone()).unwrap_or_else(|| crate::workspace::of(None, &from_str));
    let mut workspace_tabs_updated = crate::workspace::rebind_workspace(&old_ws, &board_root);
    if old_ws != from_str {
        workspace_tabs_updated += crate::workspace::rebind_workspace(&from_str, &to);
    }

    Ok(obj(json!({
        "dry_run": false,
        "ready": true,
        "from": from_str,
        "dir": to,
        "project": proj.as_ref().map(|p| p.id.clone()),
        "project_dir": project_dir,
        "board_moved": board_moved,
        "handoffs": {
            "copied": copy.copied,
            "skipped": copy.skipped,
            "renamed": copy.renamed,
            "inboxes_updated": inboxes_updated,
            "entries_rewritten": entries_rewritten,
        },
        "sessions": sessions_json,
        "skipped": skipped,
        "blocking": [],
        "settings_updated": settings_updated,
        "workspace_tabs_updated": workspace_tabs_updated,
        "archive": archive_status,
    })))
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/project_migrate_tests.rs"]
mod tests;

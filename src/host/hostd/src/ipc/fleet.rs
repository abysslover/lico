//! User-approved Fleet Control (`M33-P75`): `fleet.pause`, resource-throttled batched `fleet.renew`,
//! quota-aware `fleet.continue_stopped`, `fleet.status`, and `fleet.cancel`.
//!
//! - **Agent callers** (MCP `fleet` OR Unix-socket `fleet.{pause,renew,continue_stopped}` where `SO_PEERCRED`
//!   identifies a running agent session) ALWAYS require explicit per-request human approval (`tool: "fleet"`,
//!   `no_keep == true`, ignoring `agent_talk` and `keeps`).
//! - **Human callers** (external terminal or GUI over the Unix socket) execute immediately (`By::Person`).
//! - `fleet.status` and `fleet.cancel` are safe read/stop controls requiring no approval card.

use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::fleet_runner::{self, JobSpec, JobTarget, DEFAULT_BATCH_SIZE, DEFAULT_GAP_MS, DEFAULT_MAX_WAIT_MS, MAX_BATCH_SIZE, MAX_GAP_MS, MAX_WAIT_MS};
use crate::call_limits::{card_line, counted, refusal, takes_part, window, Window};
use crate::core::{Reply, Shared};
use crate::fleet_quota::{self, PROVIDERS};
use crate::pending::{self, Asked, Request};
use crate::session::{obj, Session, State};
use crate::transfer;

const PREVIEW_LIMIT: usize = 6;
const CARD_NAMES_LIMIT: usize = 4;

fn normalize_prefix(raw: Option<&str>) -> Result<Option<String>, &'static str> {
    let Some(raw) = raw else { return Ok(None) };
    let trimmed = raw.trim();
    if trimmed.is_empty() || !lico_util::shape::valid_path_shape(trimmed) {
        return Err("bad_request");
    }
    let normalized = if trimmed.len() > 1 { trimmed.trim_end_matches('/') } else { trimmed };
    Ok(Some(if normalized.is_empty() { "/".to_string() } else { normalized.to_string() }))
}

fn matches_prefix(s: &Session, prefix: &str) -> bool {
    let want = Path::new(prefix);
    let hit = |dir: Option<&str>| dir.is_some_and(|d| Path::new(d).starts_with(want));
    hit(s.settings.cwd.as_deref()) || hit(s.settings.worktree_repo.as_deref())
}

fn select_running_targets(shared: &Shared, caller: Option<&str>, folder_prefix: Option<&str>, include_self_last: bool) -> Vec<JobTarget> {
    let sessions: Vec<Arc<Mutex<Session>>> = shared.sessions.read().unwrap().clone();
    let mut out = Vec::new();
    let mut self_item = None;
    for found in sessions {
        let s = found.lock().unwrap();
        if s.purged || s.made_for_it || !takes_part(s.provider) || s.stands() != State::Running || crate::chats::archived::shown(&s) {
            continue;
        }
        if let Some(prefix) = folder_prefix {
            if !matches_prefix(&s, prefix) {
                continue;
            }
        }
        let item = JobTarget { id: s.id.clone(), name: transfer::session_label(&s), provider: s.provider };
        if caller == Some(s.id.as_str()) {
            if include_self_last {
                self_item = Some(item);
            }
        } else {
            out.push(item);
        }
    }
    if let Some(item) = self_item {
        out.push(item);
    }
    out
}

fn select_stopped_targets(shared: &Shared, caller: Option<&str>, from_filter: Option<&str>, folder_prefix: Option<&str>) -> Vec<(JobTarget, &'static str)> {
    let sessions: Vec<Arc<Mutex<Session>>> = shared.sessions.read().unwrap().clone();
    let mut out = Vec::new();
    for found in sessions {
        let s = found.lock().unwrap();
        if caller == Some(s.id.as_str()) {
            continue;
        }
        if let Some(prefix) = folder_prefix {
            if !matches_prefix(&s, prefix) {
                continue;
            }
        }
        if let Some(why) = fleet_quota::stopped_reason(&s, from_filter) {
            out.push((JobTarget { id: s.id.clone(), name: transfer::session_label(&s), provider: s.provider }, why));
        }
    }
    out
}

/// Immediately interrupts all busy active unarchived provider sessions (never sends text input).
pub(crate) fn execute_pause(shared: &Shared, caller: Option<&str>, folder_prefix: Option<&str>, reason: Option<&str>) -> Map<String, Value> {
    if let Some(why) = reason {
        eprintln!("lico-host: fleet.pause caller={} reason={}", caller.unwrap_or("person"), lico_text::sanitize(why));
    }
    let targets = select_running_targets(shared, caller, folder_prefix, false);
    let (mut interrupted, mut already_idle, mut skipped, mut failed) = (0usize, 0usize, 0usize, 0usize);
    let mut rows = Vec::with_capacity(targets.len());

    for t in &targets {
        let Some(found) = crate::core::find(shared, &t.id) else {
            skipped += 1;
            continue;
        };
        let (gen, state_str) = {
            let s = found.lock().unwrap();
            (s.generation as i64, crate::core::state_name(&s))
        };
        match crate::input::interrupt(shared, &t.id, gen) {
            Ok(rep) => {
                let outcome = rep.get("state").and_then(Value::as_str).unwrap_or("idle");
                if outcome == "stopping" {
                    interrupted += 1;
                } else {
                    already_idle += 1;
                }
                rows.push(json!({"id": t.id, "name": t.name, "provider": t.provider, "state": state_str, "result": outcome}));
            }
            Err(code) if matches!(code, "session_disconnected" | "session_exited" | "archived" | "record_held") => {
                skipped += 1;
                rows.push(json!({"id": t.id, "name": t.name, "provider": t.provider, "state": state_str, "result": "skipped", "reason": code}));
            }
            Err(code) => {
                failed += 1;
                rows.push(json!({"id": t.id, "name": t.name, "provider": t.provider, "state": state_str, "result": "failed", "error": code}));
            }
        }
    }

    let busy_remaining = targets
        .iter()
        .filter(|t| crate::core::find(shared, &t.id).is_some_and(|f| f.lock().unwrap().busy))
        .count();

    obj(json!({
        "status": "paused",
        "total": targets.len(),
        "interrupted": interrupted,
        "already_idle": already_idle,
        "busy_remaining": busy_remaining,
        "skipped": skipped,
        "failed": failed,
        "targets": rows,
    }))
}

fn names_summary(targets: &[JobTarget]) -> String {
    let mut names: Vec<String> = targets.iter().take(CARD_NAMES_LIMIT).map(|t| lico_text::sanitize(&t.name)).collect();
    if targets.len() > CARD_NAMES_LIMIT {
        names.push(format!("+{} more", targets.len() - CARD_NAMES_LIMIT));
    }
    names.join(", ")
}

fn full_target_lines(targets: &[JobTarget]) -> String {
    targets
        .iter()
        .map(|t| format!("- {} ({}) [{}]", t.name, transfer::id7(&t.id), t.provider))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Requests explicit per-request human approval (`tool: "fleet"`, `no_keep`) for an agent fleet action.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ask_from_agent_with(
    shared: &Shared,
    caller: &str,
    action: &'static str,
    folder_prefix: Option<&str>,
    to: Option<&str>,
    from: Option<&str>,
    batch_size: usize,
    gap_ms: u64,
    max_wait_ms: u64,
    reason: Option<&str>,
    limit_window: &Mutex<Window>,
    now: Instant,
    held_bytes: &Arc<AtomicUsize>,
) -> Result<Map<String, Value>, String> {
    counted(limit_window, caller, now)?;
    if action != "pause" && fleet_runner::is_active(shared) {
        return Err(refusal("busy"));
    }

    let (targets, picked_provider, picked_headroom): (Vec<JobTarget>, Option<&'static str>, Option<String>) = match action {
        "pause" | "renew" => (select_running_targets(shared, Some(caller), folder_prefix, false), None, None),
        "continue_stopped" => {
            let found = select_stopped_targets(shared, Some(caller), from, folder_prefix);
            let targets: Vec<JobTarget> = found.into_iter().map(|(t, _)| t).collect();
            if targets.is_empty() {
                return Ok(obj(json!({
                    "status": "no_targets",
                    "action": "continue_stopped",
                    "total": 0,
                    "message": "No stopped unarchived sessions matched; nothing was queued.",
                })));
            }
            let excluded: Vec<&str> = if let Some(f) = from {
                vec![f]
            } else {
                let mut ex: Vec<&str> = targets.iter().map(|t| t.provider).collect();
                ex.sort_unstable();
                ex.dedup();
                ex
            };
            let (prov, headroom) = fleet_quota::pick_target_provider(shared, to, &excluded).map_err(refusal)?;
            (targets, Some(prov), Some(headroom))
        }
        _ => return Err(refusal("bad_request")),
    };

    if targets.is_empty() {
        return Ok(match action {
            "pause" => obj(json!({
                "status": "paused",
                "total": 0,
                "interrupted": 0,
                "already_idle": 0,
                "busy_remaining": 0,
                "skipped": 0,
                "failed": 0,
                "targets": [],
                "message": "No active unarchived sessions matched; nothing was paused.",
            })),
            _ => obj(json!({
                "status": "no_targets",
                "action": action,
                "total": 0,
                "message": "No active unarchived sessions matched; nothing was queued.",
            })),
        });
    }

    let noun = if targets.len() == 1 { "session" } else { "sessions" };
    let (who, prefix, detail) = match action {
        "pause" => {
            let who = format!("pause {} active {noun}", targets.len());
            let prefix = format!("Pause {} active {noun} ({})", targets.len(), names_summary(&targets));
            let body = reason.map(|r| format!("Reason: {}", lico_text::sanitize(r))).unwrap_or_else(|| "Interrupt running turns without closing sessions.".into());
            (who, prefix, body)
        }
        "renew" => {
            let who = format!("throttled renew of {} active {noun}", targets.len());
            let prefix = format!("Renew {} active {noun} (batch={batch_size}, gap={gap_ms}ms: {})", targets.len(), names_summary(&targets));
            let body = format!("Batch size: {batch_size}, gap: {gap_ms} ms, CPU/RAM/iowait throttled.");
            (who, prefix, body)
        }
        _ => {
            let tp = picked_provider.unwrap_or("agy");
            let th = picked_headroom.as_deref().unwrap_or("healthy");
            let who = format!("continue {} stopped {noun} -> {tp} ({th})", targets.len());
            let prefix = format!("Continue {} stopped {noun} -> {tp} ({th}) ({})", targets.len(), names_summary(&targets));
            let body = format!("Target provider: {tp} ({th}), batch size: {batch_size}, gap: {gap_ms} ms.");
            (who, prefix, body)
        }
    };

    let mut record_text = format!("{prefix}\n{detail}\n");
    if let Some(fp) = folder_prefix {
        record_text.push_str(&format!("Filter: folder_prefix={}\n", lico_text::sanitize(fp)));
    }
    record_text.push_str(&format!("Targets:\n{}\n", full_target_lines(&targets)));

    let target_json = json!({
        "action": action,
        "folder_prefix": folder_prefix,
        "to": picked_provider.or(to),
        "from": from,
        "batch_size": batch_size,
        "gap_ms": gap_ms,
        "max_wait_ms": max_wait_ms,
        "reason": reason,
    })
    .to_string();

    let card = card_line(&prefix, &detail, 0);
    let asked = pending::ask(
        shared,
        caller,
        &Request { tool: "fleet", target: &target_json, who: &who, card: &card, text: &record_text },
        pending::now(),
        held_bytes,
    )?;
    let (id, again) = match asked {
        Asked::New(id) => (id, false),
        Asked::Again(id) => (id, true),
    };
    let preview: Vec<String> = targets.iter().take(PREVIEW_LIMIT).map(|t| t.name.clone()).collect();
    let mut reply = obj(json!({
        "status": "pending",
        "approval_id": id,
        "target_count": targets.len(),
        "targets_preview": preview,
        "message": format!("Nothing ran yet. The person has been asked to approve: {who}. Lico will notify you here when they decide; you can end your turn. A restart of Lico drops the request."),
    }));
    if action != "pause" {
        reply.insert("action".into(), json!(action));
    }
    if let Some(tp) = picked_provider {
        reply.insert("target_provider".into(), json!(tp));
    }
    if let Some(th) = picked_headroom {
        reply.insert("target_headroom".into(), json!(th));
    }
    if again {
        reply.insert("already_pending".into(), json!(true));
    }
    Ok(reply)
}

/// Executes an approved `tool == "fleet"` request (`Part::perform`), non-blocking for batch jobs.
pub fn perform(shared: &Arc<Shared>, caller: &str, target_json: &str) -> Result<String, String> {
    let meta: Value = serde_json::from_str(target_json).map_err(|_| refusal("bad_request"))?;
    let action = meta.get("action").and_then(Value::as_str).ok_or_else(|| refusal("bad_request"))?;
    let folder_prefix = normalize_prefix(meta.get("folder_prefix").and_then(Value::as_str)).map_err(refusal)?;
    let batch_size = meta.get("batch_size").and_then(Value::as_u64).unwrap_or(DEFAULT_BATCH_SIZE as u64) as usize;
    let gap_ms = meta.get("gap_ms").and_then(Value::as_u64).unwrap_or(DEFAULT_GAP_MS);
    let max_wait_ms = meta.get("max_wait_ms").and_then(Value::as_u64).unwrap_or(DEFAULT_MAX_WAIT_MS);

    match action {
        "pause" => {
            let reason = meta.get("reason").and_then(Value::as_str);
            let out = execute_pause(shared, Some(caller), folder_prefix.as_deref(), reason);
            Ok(Value::Object(out).to_string())
        }
        "renew" => {
            let targets = select_running_targets(shared, Some(caller), folder_prefix.as_deref(), false);
            if targets.is_empty() {
                return Ok(json!({"status": "no_targets", "action": "renew", "total": 0}).to_string());
            }
            let started = fleet_runner::start_job(
                shared,
                JobSpec {
                    action: "renew",
                    targets,
                    target_provider: None,
                    target_headroom: None,
                    batch_size,
                    gap_ms,
                    max_wait_ms,
                    notify_caller: Some(caller.to_string()),
                },
            )
            .map_err(refusal)?;
            Ok(Value::Object(started).to_string())
        }
        "continue_stopped" => {
            let from = meta.get("from").and_then(Value::as_str);
            let to = meta.get("to").and_then(Value::as_str);
            let found = select_stopped_targets(shared, Some(caller), from, folder_prefix.as_deref());
            let targets: Vec<JobTarget> = found.into_iter().map(|(t, _)| t).collect();
            if targets.is_empty() {
                return Ok(json!({"status": "no_targets", "action": "continue_stopped", "total": 0}).to_string());
            }
            let excluded: Vec<&str> = if let Some(f) = from {
                vec![f]
            } else {
                let mut ex: Vec<&str> = targets.iter().map(|t| t.provider).collect();
                ex.sort_unstable();
                ex.dedup();
                ex
            };
            let (prov, headroom) = fleet_quota::pick_target_provider(shared, to, &excluded).map_err(refusal)?;
            let started = fleet_runner::start_job(
                shared,
                JobSpec {
                    action: "continue_stopped",
                    targets,
                    target_provider: Some(prov),
                    target_headroom: Some(headroom),
                    batch_size,
                    gap_ms,
                    max_wait_ms,
                    notify_caller: Some(caller.to_string()),
                },
            )
            .map_err(refusal)?;
            Ok(Value::Object(started).to_string())
        }
        _ => Err(refusal("bad_request")),
    }
}

fn ipc_error_code(err: &str) -> &'static str {
    match err.split(": ").next().unwrap_or("") {
        "bad_request" => "bad_request",
        "option_unavailable" => "option_unavailable",
        "session_exited" => "session_exited",
        "session_disconnected" => "session_disconnected",
        _ => "busy",
    }
}

/// Validates request fields for all 5 `fleet.*` Unix-socket IPC operations.
pub(super) fn valid(op: &str, request: &Map<String, Value>) -> bool {
    let ok_field = |key: &str, val: &Value| match (op, key) {
        (_, "op") => true,
        (_, "v") => val.as_i64() == Some(1),
        (_, "id") => matches!(val, Value::String(s) if s.chars().count() <= 64),
        ("fleet.pause" | "fleet.renew" | "fleet.continue_stopped", "folder_prefix") => {
            matches!(val, Value::String(s) if !s.is_empty() && lico_util::shape::valid_path_shape(s))
        }
        ("fleet.pause", "reason") => matches!(val, Value::String(s) if !s.is_empty() && s.chars().count() <= 200 && !s.chars().any(char::is_control)),
        ("fleet.renew" | "fleet.continue_stopped", "batch_size") => val.as_i64().is_some_and(|n| (1..=MAX_BATCH_SIZE as i64).contains(&n)),
        ("fleet.renew" | "fleet.continue_stopped", "gap_ms") => val.as_i64().is_some_and(|n| (0..=MAX_GAP_MS as i64).contains(&n)),
        ("fleet.renew" | "fleet.continue_stopped", "max_wait_ms") => val.as_i64().is_some_and(|n| (0..=MAX_WAIT_MS as i64).contains(&n)),
        ("fleet.renew", "include_self_last") => val.is_boolean(),
        ("fleet.continue_stopped", "to") => matches!(val.as_str(), Some("auto" | "agy" | "codex" | "claude")),
        ("fleet.continue_stopped", "from") => matches!(val.as_str(), Some("agy" | "codex" | "claude")),
        _ => false,
    };
    request.iter().all(|(k, v)| ok_field(k, v))
}

/// Dispatches Unix-socket IPC `fleet.*` operations (`SO_PEERCRED` routes agent callers strictly through approval).
pub(super) fn ipc_fleet(shared: &Arc<Shared>, op: &str, request: &Map<String, Value>, agent_caller: Option<&str>) -> Reply {
    match op {
        "fleet.status" => Ok(fleet_runner::status(shared)),
        "fleet.cancel" => Ok(fleet_runner::cancel(shared)),
        "fleet.pause" => {
            let folder_prefix = normalize_prefix(request.get("folder_prefix").and_then(Value::as_str))?;
            let reason = request.get("reason").and_then(Value::as_str);
            if let Some(caller) = agent_caller {
                pending::sweep(shared, caller);
                return ask_from_agent_with(shared, caller, "pause", folder_prefix.as_deref(), None, None, DEFAULT_BATCH_SIZE, DEFAULT_GAP_MS, DEFAULT_MAX_WAIT_MS, reason, window(), Instant::now(), pending::held_text())
                    .map_err(|e| ipc_error_code(&e));
            }
            Ok(execute_pause(shared, None, folder_prefix.as_deref(), reason))
        }
        "fleet.renew" => {
            let folder_prefix = normalize_prefix(request.get("folder_prefix").and_then(Value::as_str))?;
            let batch_size = request.get("batch_size").and_then(Value::as_u64).unwrap_or(DEFAULT_BATCH_SIZE as u64) as usize;
            let gap_ms = request.get("gap_ms").and_then(Value::as_u64).unwrap_or(DEFAULT_GAP_MS);
            let max_wait_ms = request.get("max_wait_ms").and_then(Value::as_u64).unwrap_or(DEFAULT_MAX_WAIT_MS);
            let include_self_last = request.get("include_self_last").and_then(Value::as_bool).unwrap_or(false);
            if let Some(caller) = agent_caller {
                pending::sweep(shared, caller);
                return ask_from_agent_with(shared, caller, "renew", folder_prefix.as_deref(), None, None, batch_size, gap_ms, max_wait_ms, None, window(), Instant::now(), pending::held_text())
                    .map_err(|e| ipc_error_code(&e));
            }
            let targets = select_running_targets(shared, None, folder_prefix.as_deref(), include_self_last);
            if targets.is_empty() {
                return Ok(obj(json!({"status": "no_targets", "action": "renew", "total": 0})));
            }
            fleet_runner::start_job(
                shared,
                JobSpec { action: "renew", targets, target_provider: None, target_headroom: None, batch_size, gap_ms, max_wait_ms, notify_caller: None },
            )
        }
        "fleet.continue_stopped" => {
            let folder_prefix = normalize_prefix(request.get("folder_prefix").and_then(Value::as_str))?;
            let to = request.get("to").and_then(Value::as_str);
            let from = request.get("from").and_then(Value::as_str);
            let batch_size = request.get("batch_size").and_then(Value::as_u64).unwrap_or(DEFAULT_BATCH_SIZE as u64) as usize;
            let gap_ms = request.get("gap_ms").and_then(Value::as_u64).unwrap_or(DEFAULT_GAP_MS);
            let max_wait_ms = request.get("max_wait_ms").and_then(Value::as_u64).unwrap_or(DEFAULT_MAX_WAIT_MS);
            if let Some(caller) = agent_caller {
                pending::sweep(shared, caller);
                return ask_from_agent_with(shared, caller, "continue_stopped", folder_prefix.as_deref(), to, from, batch_size, gap_ms, max_wait_ms, None, window(), Instant::now(), pending::held_text())
                    .map_err(|e| ipc_error_code(&e));
            }
            let found = select_stopped_targets(shared, None, from, folder_prefix.as_deref());
            let targets: Vec<JobTarget> = found.into_iter().map(|(t, _)| t).collect();
            if targets.is_empty() {
                return Ok(obj(json!({"status": "no_targets", "action": "continue_stopped", "total": 0})));
            }
            let excluded: Vec<&str> = if let Some(f) = from {
                vec![f]
            } else {
                let mut ex: Vec<&str> = targets.iter().map(|t| t.provider).collect();
                ex.sort_unstable();
                ex.dedup();
                ex
            };
            let (prov, headroom) = fleet_quota::pick_target_provider(shared, to, &excluded)?;
            fleet_runner::start_job(
                shared,
                JobSpec { action: "continue_stopped", targets, target_provider: Some(prov), target_headroom: Some(headroom), batch_size, gap_ms, max_wait_ms, notify_caller: None },
            )
        }
        _ => Err("unknown_op"),
    }
}

/// MCP tool `fleet`: dispatches `status`/`cancel` immediately and routes mutating actions through approval.
pub fn mcp_fleet(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<String, String> {
    pending::sweep(shared, caller);
    let Some(action) = arguments.get("action").and_then(Value::as_str) else {
        return Err(refusal("bad_request"));
    };
    if action == "status" {
        return Ok(Value::Object(fleet_runner::status(shared)).to_string());
    }
    if action == "cancel" {
        return Ok(Value::Object(fleet_runner::cancel(shared)).to_string());
    }
    let action_static = match action {
        "pause" => "pause",
        "renew" => "renew",
        "continue_stopped" => "continue_stopped",
        _ => return Err(refusal("bad_request")),
    };
    let folder_prefix = match arguments.get("folder_prefix") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) => normalize_prefix(Some(s)).map_err(refusal)?,
        Some(_) => return Err(refusal("bad_request")),
    };
    let to = match arguments.get("to") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) if s == "auto" || PROVIDERS.contains(&s.as_str()) => Some(s.as_str()),
        Some(_) => return Err(refusal("bad_request")),
    };
    let from = match arguments.get("from") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) if PROVIDERS.contains(&s.as_str()) => Some(s.as_str()),
        Some(_) => return Err(refusal("bad_request")),
    };
    let batch_size = match arguments.get("batch_size") {
        None | Some(Value::Null) => DEFAULT_BATCH_SIZE,
        Some(Value::Number(n)) => n.as_u64().filter(|&v| (1..=MAX_BATCH_SIZE as u64).contains(&v)).ok_or_else(|| refusal("bad_request"))? as usize,
        Some(Value::String(s)) if s.trim().is_empty() => DEFAULT_BATCH_SIZE,
        Some(Value::String(s)) => s.trim().parse::<usize>().ok().filter(|&v| (1..=MAX_BATCH_SIZE).contains(&v)).ok_or_else(|| refusal("bad_request"))?,
        Some(_) => return Err(refusal("bad_request")),
    };
    let reason = match arguments.get("reason") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) if s.chars().count() <= 200 && !s.chars().any(char::is_control) => Some(s.as_str()),
        Some(_) => return Err(refusal("bad_request")),
    };
    let reply = ask_from_agent_with(shared, caller, action_static, folder_prefix.as_deref(), to, from, batch_size, DEFAULT_GAP_MS, DEFAULT_MAX_WAIT_MS, reason, window(), Instant::now(), pending::held_text())?;
    Ok(Value::Object(reply).to_string())
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/fleet_tests.rs"]
mod tests;

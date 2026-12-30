//! User-approved broadcast to all active unarchived provider sessions (`M33-P74`).
//!
//! - **Human callers** (external terminal over the owner-only Unix socket, where `SO_PEERCRED` is not an
//!   agent session) execute immediately as `By::Person` and receive the structured delivery summary JSON.
//! - **Agent callers** (MCP `mcp__lico__broadcast` OR Unix-socket `transfer.broadcast` invoked from inside
//!   any running agent session process tree via `SO_PEERCRED`) NEVER auto-allow (ignoring `agent_talk` and
//!   single-pair `keeps`) and NEVER offer "Always allow" (`keep: true` is refused by `pending::answer`).
//!   Every agent broadcast queues an explicit per-request human approval card (`tool: "broadcast"`), re-evaluates
//!   live active unarchived targets at approval time, delivers via `transfer::send(..., "broadcast", ...)`,
//!   and notifies the requesting session with the structured JSON summary.

use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::call_limits::{card_line, counted, refusal, takes_part, window, Window};
use crate::core::{Reply, Shared};
use crate::pending::{self, Asked, Request};
use crate::session::{obj, Session, State};
use crate::transfer::{self, By};

const PREVIEW_LIMIT: usize = 6;
const CARD_NAMES_LIMIT: usize = 4;

/// Target filter options for a broadcast request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub folder_prefix: Option<String>,
    pub include_disconnected: bool,
}

/// One candidate recipient session evaluated at snapshot or delivery time.
#[derive(Clone, Debug)]
struct Target {
    id: String,
    name: String,
    state: &'static str,
    busy: bool,
    running: bool,
}

/// Normalizes an optional `folder_prefix` (trimming trailing `/` except root `"/"`) and validates its shape.
fn normalize_prefix(raw: Option<&str>) -> Result<Option<String>, &'static str> {
    let Some(raw) = raw else { return Ok(None) };
    let trimmed = raw.trim();
    if trimmed.is_empty() || !lico_util::shape::valid_path_shape(trimmed) {
        return Err("bad_request");
    }
    let normalized = if trimmed.len() > 1 {
        trimmed.trim_end_matches('/')
    } else {
        trimmed
    };
    if normalized.is_empty() {
        return Ok(Some("/".to_string()));
    }
    Ok(Some(normalized.to_string()))
}

fn matches_prefix(s: &Session, prefix: &str) -> bool {
    let want = Path::new(prefix);
    let hit = |dir: Option<&str>| dir.is_some_and(|d| Path::new(d).starts_with(want));
    hit(s.settings.cwd.as_deref()) || hit(s.settings.worktree_repo.as_deref())
}

/// Selects all unarchived provider sessions matching `opts`, excluding `caller` and purged/staging sessions.
fn select_targets(shared: &Shared, caller: Option<&str>, opts: &Options) -> Vec<Target> {
    let sessions: Vec<Arc<Mutex<Session>>> = shared.sessions.read().unwrap().clone();
    let mut out = Vec::new();
    for found in sessions {
        let s = found.lock().unwrap();
        if s.purged || s.made_for_it || caller == Some(s.id.as_str()) || !takes_part(s.provider) {
            continue;
        }
        if crate::chats::archived::shown(&s) {
            continue;
        }
        if let Some(prefix) = opts.folder_prefix.as_deref() {
            if !matches_prefix(&s, prefix) {
                continue;
            }
        }
        match s.stands() {
            State::Running => out.push(Target {
                id: s.id.clone(),
                name: transfer::session_label(&s),
                state: "running",
                busy: s.busy,
                running: true,
            }),
            State::Disconnected if opts.include_disconnected => out.push(Target {
                id: s.id.clone(),
                name: transfer::session_label(&s),
                state: "disconnected",
                busy: false,
                running: false,
            }),
            State::Disconnected | State::Exited => {}
        }
    }
    out
}

/// Delivers `text` to every matching active target via `transfer::send(..., "broadcast", ...)` and
/// returns the structured summary map (`status`, `total`, `sent`, `held`, `skipped`, `failed`, `targets`).
fn deliver_all(shared: &Shared, caller: Option<&str>, text: &str, opts: &Options, by: By) -> Map<String, Value> {
    let targets = select_targets(shared, caller, opts);
    let (mut sent, mut held, mut skipped, mut failed) = (0usize, 0usize, 0usize, 0usize);
    let mut rows = Vec::with_capacity(targets.len());

    for target in &targets {
        if !target.running {
            skipped += 1;
            rows.push(json!({
                "id": target.id,
                "name": target.name,
                "state": target.state,
                "busy": target.busy,
                "skipped": true,
                "reason": "session_disconnected",
            }));
            continue;
        }
        match transfer::send(shared, caller, &target.id, "broadcast", text, by) {
            Ok(done) => {
                sent += 1;
                let is_held = done.contains_key("held");
                if is_held {
                    held += 1;
                }
                let mut entry = json!({
                    "id": target.id,
                    "name": target.name,
                    "state": "running",
                    "busy": target.busy,
                    "delivery": done["delivery"],
                });
                if is_held {
                    entry["held"] = json!(true);
                }
                rows.push(entry);
            }
            Err(code) => {
                failed += 1;
                rows.push(json!({
                    "id": target.id,
                    "name": target.name,
                    "state": target.state,
                    "busy": target.busy,
                    "error": code,
                }));
            }
        }
    }

    obj(json!({
        "status": "sent",
        "total": targets.len(),
        "sent": sent,
        "held": held,
        "skipped": skipped,
        "failed": failed,
        "targets": rows,
    }))
}

fn card_prefix(active: &[&Target]) -> String {
    let noun = if active.len() == 1 { "session" } else { "sessions" };
    let mut names: Vec<String> = active
        .iter()
        .take(CARD_NAMES_LIMIT)
        .map(|t| lico_text::sanitize(&t.name))
        .collect();
    if active.len() > CARD_NAMES_LIMIT {
        names.push(format!("+{} more", active.len() - CARD_NAMES_LIMIT));
    }
    format!("Broadcast to {} active {noun} ({})", active.len(), names.join(", "))
}

fn who_label(active_count: usize, opts: &Options) -> String {
    let noun = if active_count == 1 { "session" } else { "sessions" };
    match opts.folder_prefix.as_deref() {
        Some(prefix) => format!("broadcast to {active_count} active {noun} in {}", lico_text::sanitize(prefix)),
        None => format!("broadcast to {active_count} active {noun}"),
    }
}

/// Queues a per-request human approval card for an agent broadcast (never auto-allowed).
pub(crate) fn ask_from_agent_with(
    shared: &Shared,
    caller: &str,
    raw_text: &str,
    opts: &Options,
    limit_window: &Mutex<Window>,
    now: Instant,
    held_bytes: &Arc<AtomicUsize>,
) -> Result<Map<String, Value>, String> {
    counted(limit_window, caller, now)?;
    let cleaned = lico_text::leads::agent_text(raw_text);
    if cleaned.text.is_empty() || crate::wire::shows_nothing(&cleaned.text) {
        return Err(refusal("bad_request"));
    }
    let targets = select_targets(shared, Some(caller), opts);
    let active: Vec<&Target> = targets.iter().filter(|t| t.running).collect();
    if active.is_empty() {
        let mut summary = deliver_all(shared, Some(caller), &cleaned.text, opts, By::Session);
        summary.insert("message".into(), json!("No active unarchived sessions matched; nothing was sent."));
        return Ok(summary);
    }

    let noun = if active.len() == 1 { "session" } else { "sessions" };
    let full_list: Vec<String> = active.iter().map(|t| format!("{} ({})", t.name, transfer::id7(&t.id))).collect();
    let mut header = format!("Broadcast to {} active {noun}: {}\n", active.len(), full_list.join(", "));
    if let Some(prefix) = opts.folder_prefix.as_deref() {
        header.push_str(&format!("Filter: folder_prefix={}\n", lico_text::sanitize(prefix)));
    }
    if opts.include_disconnected {
        header.push_str("Include disconnected (reported as skipped): true\n");
    }
    header.push_str("---\n");
    let body_offset = header.len();
    let record_text = format!("{header}{}", cleaned.text);

    let target_json = json!({
        "body_offset": body_offset,
        "folder_prefix": opts.folder_prefix,
        "include_disconnected": opts.include_disconnected,
    })
    .to_string();
    let who = who_label(active.len(), opts);
    let card = card_line(&card_prefix(&active), &cleaned.text, cleaned.removed);
    let asked = pending::ask(
        shared,
        caller,
        &Request { tool: "broadcast", target: &target_json, who: &who, card: &card, text: &record_text },
        pending::now(),
        held_bytes,
    )?;
    let (id, again) = match asked {
        Asked::New(id) => (id, false),
        Asked::Again(id) => (id, true),
    };
    let preview: Vec<String> = active.iter().take(PREVIEW_LIMIT).map(|t| t.name.clone()).collect();
    let mut reply = obj(json!({
        "status": "pending",
        "approval_id": id,
        "target_count": active.len(),
        "targets_preview": preview,
        "message": format!("Nothing was broadcast yet. The person has been asked to approve this {who}. Lico will deliver the summary here when they decide; you can end your turn. A restart of Lico drops the request."),
    }));
    if again {
        reply.insert("already_pending".into(), json!(true));
    }
    Ok(reply)
}

/// Executes an approved `broadcast` request (`Part::perform`), re-evaluating live active unarchived targets.
pub fn perform(shared: &Shared, caller: &str, target_json: &str, record_text: &str) -> Result<String, String> {
    let meta: Value = serde_json::from_str(target_json).map_err(|_| refusal("bad_request"))?;
    let offset = meta.get("body_offset").and_then(Value::as_u64).ok_or_else(|| refusal("bad_request"))? as usize;
    if offset > record_text.len() || !record_text.is_char_boundary(offset) {
        return Err(refusal("bad_request"));
    }
    let body = &record_text[offset..];
    if body.is_empty() || crate::wire::shows_nothing(body) {
        return Err(refusal("bad_request"));
    }
    let opts = Options {
        folder_prefix: normalize_prefix(meta.get("folder_prefix").and_then(Value::as_str)).map_err(refusal)?,
        include_disconnected: meta.get("include_disconnected").and_then(Value::as_bool).unwrap_or(false),
    };
    let summary = deliver_all(shared, Some(caller), body, &opts, By::Session);
    Ok(Value::Object(summary).to_string())
}

/// MCP tool `broadcast`: always queues per-request human approval on `caller`.
pub fn mcp_broadcast(shared: &Shared, caller: &str, arguments: &Map<String, Value>) -> Result<String, String> {
    pending::sweep(shared, caller);
    let Some(raw_text) = arguments.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()) else {
        return Err(refusal("bad_request"));
    };
    let folder_prefix = match arguments.get("folder_prefix") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) => normalize_prefix(Some(s)).map_err(refusal)?,
        Some(_) => return Err(refusal("bad_request")),
    };
    let include_disconnected = match arguments.get("include_disconnected") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) if s == "true" => true,
        Some(Value::String(s)) if s == "false" || s.is_empty() => false,
        Some(_) => return Err(refusal("bad_request")),
    };
    let opts = Options { folder_prefix, include_disconnected };
    let reply = ask_from_agent_with(shared, caller, raw_text, &opts, window(), Instant::now(), pending::held_text())?;
    Ok(Value::Object(reply).to_string())
}

/// Maps an internal agent-tool refusal string (`"<code>: ..."`) to a valid protocol v1 error word.
fn ipc_error_code(err: &str) -> &'static str {
    match err.split(": ").next().unwrap_or("") {
        "bad_request" => "bad_request",
        "session_exited" => "session_exited",
        "session_disconnected" => "session_disconnected",
        "unknown_session" => "unknown_session",
        "too_large" => "too_large",
        _ => "busy", // `send_limit` and transient limits map to protocol v1 `busy`
    }
}

/// Unix-socket IPC `transfer.broadcast`: routes agent-session callers strictly through human approval
/// (`SO_PEERCRED`), while executing immediately as `By::Person` for external human terminals.
pub fn ipc_broadcast(shared: &Shared, request: &Map<String, Value>, agent_caller: Option<&str>) -> Reply {
    let raw_text = request.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("bad_request")?;
    let folder_prefix = normalize_prefix(request.get("folder_prefix").and_then(Value::as_str))?;
    let include_disconnected = request.get("include_disconnected").and_then(Value::as_bool).unwrap_or(false);
    let opts = Options { folder_prefix, include_disconnected };

    if let Some(caller) = agent_caller {
        pending::sweep(shared, caller);
        return ask_from_agent_with(shared, caller, raw_text, &opts, window(), Instant::now(), pending::held_text())
            .map_err(|err| ipc_error_code(&err));
    }
    Ok(deliver_all(shared, None, raw_text, &opts, By::Person))
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/broadcast_tests.rs"]
mod tests;

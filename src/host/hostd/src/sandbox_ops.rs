//! Socket-only operations for the generic Sandbox Runner (`M29-P03`, `SBX-01..04`).
//! Plugs into `lico_driver::register_ops` like `board_ops`, so nothing in the host hubs
//! names this module and the 15-module cycle stays unchanged.

use lico_driver::{Opaque, Ops};
use lico_sandbox_runner::{build_tui_cmd, clean, find_profile, inspect, list, load_profiles, new_job, parse_inspect, parse_list, pull, push, run_job, stop_all, valid_id, valid_net, valid_rel_path, valid_tui_mode, RunOutput};
use serde_json::{json, Map, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

pub const NAMES: [&str; 9] = [
    "sandbox.profiles",
    "sandbox.list",
    "sandbox.new",
    "sandbox.put",
    "sandbox.run",
    "sandbox.inspect",
    "sandbox.pull",
    "sandbox.clean",
    "sandbox.tui_cmd",
];

type Reply = Result<Map<String, Value>, &'static str>;

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn abs_path_field(v: &Value) -> bool {
    matches!(v, Value::String(s) if lico_os::rooted(s) && s.len() <= 4096 && !s.chars().any(|c| c == '\0' || c.is_control()))
}

fn prompt_field(v: &Value) -> bool {
    matches!(v, Value::String(s) if !s.trim().is_empty() && s.len() <= 32768 && !s.contains('\0'))
}

/// Strict request validator shared by the socket server and `POST /v1`.
pub fn valid(op: &str, request: &Map<String, Value>) -> bool {
    let common: &[&str] = &["op", "v", "id"];
    let (extra, required): (&[&str], &[&str]) = match op {
        "sandbox.profiles" => (&[], &[]),
        "sandbox.list" => (&["profile"], &["profile"]),
        "sandbox.new" => (&["profile", "job", "net", "ssd"], &["profile", "job"]),
        "sandbox.put" => (&["profile", "job", "src"], &["profile", "job", "src"]),
        "sandbox.run" => (&["profile", "job", "net", "timeout_secs", "thinking", "prompt"], &["profile", "job", "prompt"]),
        "sandbox.inspect" => (&["profile", "job"], &["profile", "job"]),
        "sandbox.pull" => (&["profile", "job", "dest", "file", "force"], &["profile", "job", "dest"]),
        "sandbox.clean" => (&["profile", "job", "all"], &["profile", "job"]),
        "sandbox.tui_cmd" => (&["profile", "job", "mode", "net"], &["profile", "job"]),
        _ => return false,
    };
    let all_valid = request.iter().all(|(k, v)| {
        (common.contains(&k.as_str()) || extra.contains(&k.as_str()))
            && match k.as_str() {
                "op" => v.as_str() == Some(op),
                "v" => v.as_u64() == Some(1),
                "id" => v.as_str().is_some_and(|s| s.chars().count() <= 64),
                "profile" | "job" => v.as_str().is_some_and(valid_id),
                "net" => v.as_str().is_some_and(valid_net),
                "ssd" | "thinking" | "force" | "all" => v.is_boolean(),
                "timeout_secs" => v.as_u64().is_some_and(|n| (1..=180).contains(&n)),
                "prompt" => prompt_field(v),
                "src" | "dest" => abs_path_field(v),
                "file" => v.as_str().is_some_and(valid_rel_path),
                "mode" => v.as_str().is_some_and(valid_tui_mode),
                _ => false,
            }
    });
    all_valid && required.iter().all(|k| request.contains_key(*k))
}

fn lex_clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(seg) => out.push(seg),
        }
    }
    out
}

/// Ensures `raw` is strictly outside Lico's canonical `<state_dir>` (`SBX-03`).
pub(crate) fn outside_state_dir(state: &Path, raw: &str, must_exist: bool) -> Result<PathBuf, &'static str> {
    let path = Path::new(raw);
    if !path.is_absolute() || raw.contains('\0') {
        return Err("bad_request");
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("path_forbidden");
    }
    let canon_state = lico_os::real_path(state).unwrap_or_else(|_| lex_clean(state));
    let clean_raw = lex_clean(path);
    if clean_raw == canon_state || clean_raw.starts_with(&canon_state) || clean_raw == state || clean_raw.starts_with(state) {
        return Err("path_forbidden");
    }
    if must_exist {
        if std::fs::symlink_metadata(path).is_err() {
            return Err("file_missing");
        }
        let resolved = lico_os::real_path(path).map_err(|_| "file_missing")?;
        if resolved == canon_state || resolved.starts_with(&canon_state) {
            return Err("path_forbidden");
        }
        return Ok(resolved);
    }
    // For pull destination directories (which may not exist yet), canonicalize the deepest existing ancestor.
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = path.to_path_buf();
    loop {
        if let Ok(resolved) = lico_os::real_path(&cur) {
            let mut full = resolved;
            for seg in tail.into_iter().rev() {
                full.push(seg);
            }
            if full == canon_state || full.starts_with(&canon_state) {
                return Err("path_forbidden");
            }
            return Ok(full);
        }
        let Some(name) = cur.file_name().map(|n| n.to_os_string()) else {
            return Err("path_forbidden");
        };
        tail.push(name);
        if !cur.pop() {
            return Err("path_forbidden");
        }
    }
}

fn with_output(mut base: Map<String, Value>, out: RunOutput) -> Map<String, Value> {
    base.insert("exit_code".into(), json!(out.exit_code));
    base.insert("stdout".into(), json!(out.stdout));
    base.insert("stderr".into(), json!(out.stderr));
    base.insert("truncated".into(), json!(out.truncated));
    base
}

pub(crate) fn run_op(state: &Path, op: &str, request: &Map<String, Value>) -> Reply {
    if op == "sandbox.profiles" {
        let profiles = load_profiles(state).map_err(|e| e.code())?;
        let items: Vec<Value> = profiles
            .into_iter()
            .map(|p| json!({"id": p.id, "label": p.label, "default_net": p.default_net, "default_job": p.default_job}))
            .collect();
        return Ok(obj(json!({"profiles": items})));
    }
    let prof_id = request.get("profile").and_then(Value::as_str).ok_or("bad_request")?;
    let prof = find_profile(state, prof_id).map_err(|e| e.code())?;
    match op {
        "sandbox.list" => {
            let out = list(&prof).map_err(|e| e.code())?;
            let jobs: Vec<Value> = if out.exit_code == 0 {
                parse_list(&out.stdout)
                    .into_iter()
                    .map(|r| json!({"job_id": r.job_id, "tier": r.tier, "net": r.net, "outbox": r.outbox, "path": r.path}))
                    .collect()
            } else {
                Vec::new()
            };
            Ok(with_output(obj(json!({"profile": prof.id, "jobs": jobs})), out))
        }
        "sandbox.new" => {
            let job = request.get("job").and_then(Value::as_str).ok_or("bad_request")?;
            let net = request.get("net").and_then(Value::as_str).unwrap_or(&prof.default_net);
            let ssd = request.get("ssd").and_then(Value::as_bool).unwrap_or(false);
            let out = new_job(&prof, job, net, ssd).map_err(|e| e.code())?;
            Ok(with_output(obj(json!({"profile": prof.id, "job": job, "net": net})), out))
        }
        "sandbox.put" => {
            let job = request.get("job").and_then(Value::as_str).ok_or("bad_request")?;
            let src_raw = request.get("src").and_then(Value::as_str).ok_or("bad_request")?;
            let src = outside_state_dir(state, src_raw, true)?;
            let out = push(&prof, job, &src).map_err(|e| e.code())?;
            Ok(with_output(obj(json!({"profile": prof.id, "job": job, "src": src.to_string_lossy()})), out))
        }
        "sandbox.run" => {
            let job = request.get("job").and_then(Value::as_str).ok_or("bad_request")?;
            let net = request.get("net").and_then(Value::as_str).unwrap_or(&prof.default_net);
            let timeout_secs = request.get("timeout_secs").and_then(Value::as_u64).unwrap_or(60);
            let thinking = request.get("thinking").and_then(Value::as_bool).unwrap_or(false);
            let prompt = request.get("prompt").and_then(Value::as_str).ok_or("bad_request")?;
            let out = run_job(&prof, job, net, timeout_secs, thinking, prompt).map_err(|e| e.code())?;
            Ok(with_output(obj(json!({"profile": prof.id, "job": job, "net": net})), out))
        }
        "sandbox.inspect" => {
            let job = request.get("job").and_then(Value::as_str).ok_or("bad_request")?;
            let out = inspect(&prof, job).map_err(|e| e.code())?;
            let parsed = parse_inspect(&out.stdout);
            let inspect_json = json!({
                "job": parsed.job,
                "inbox": parsed.inbox,
                "work": parsed.work,
                "outbox": parsed.outbox,
                "summary": parsed.summary,
                "egress_lines": parsed.egress_lines,
                "egress": {
                    "total": parsed.egress_total,
                    "allow": parsed.egress_allow,
                    "deny": parsed.egress_deny,
                },
                "verified": parsed.verified,
                "verify_note": parsed.verify_note,
            });
            Ok(with_output(obj(json!({"profile": prof.id, "job": job, "inspect": inspect_json})), out))
        }
        "sandbox.pull" => {
            let job = request.get("job").and_then(Value::as_str).ok_or("bad_request")?;
            let dest_raw = request.get("dest").and_then(Value::as_str).ok_or("bad_request")?;
            let dest = outside_state_dir(state, dest_raw, false)?;
            let file = request.get("file").and_then(Value::as_str);
            let force = request.get("force").and_then(Value::as_bool).unwrap_or(false);
            let out = pull(&prof, job, &dest, file, force).map_err(|e| e.code())?;
            Ok(with_output(obj(json!({"profile": prof.id, "job": job, "dest": dest.to_string_lossy()})), out))
        }
        "sandbox.clean" => {
            let job = request.get("job").and_then(Value::as_str).ok_or("bad_request")?;
            let all = request.get("all").and_then(Value::as_bool).unwrap_or(false);
            let out = clean(&prof, job, all).map_err(|e| e.code())?;
            Ok(with_output(obj(json!({"profile": prof.id, "job": job, "all": all})), out))
        }
        "sandbox.tui_cmd" => {
            let job = request.get("job").and_then(Value::as_str).ok_or("bad_request")?;
            let mode = request.get("mode").and_then(Value::as_str).unwrap_or("tui");
            let net = request.get("net").and_then(Value::as_str);
            let command = build_tui_cmd(&prof.runner, job, mode, net).map_err(|e| e.code())?;
            Ok(obj(json!({"profile": prof.id, "job": job, "mode": mode, "command": command})))
        }
        _ => Err("unknown_op"),
    }
}

pub struct SandboxOps;

impl Ops for SandboxOps {
    fn names(&self) -> &'static [&'static str] {
        &NAMES
    }
    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool {
        valid(op, request)
    }
    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Reply {
        #[cfg(windows)]
        {
            let _ = (shared, op, request);
            return Err("option_unavailable");
        }
        #[cfg(not(windows))]
        {
            let shared = shared.clone().downcast::<crate::core::Shared>().map_err(|_| "settings_failed")?;
            let state = shared.cfg.registry_dir.parent().ok_or("settings_failed")?;
            run_op(state, op, request)
        }
    }
    fn stop(&self) {
        stop_all();
    }
}

/// Registers the generic sandbox operations in the host driver port.
pub fn register() {
    lico_driver::register_ops(Arc::new(SandboxOps));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_ops_names_are_distinct() {
        let unique: std::collections::HashSet<&str> = NAMES.iter().copied().collect();
        assert_eq!(unique.len(), NAMES.len());
    }
}

#[cfg(test)]
#[path = "sandbox_ops_tests.rs"]
mod extra_tests;

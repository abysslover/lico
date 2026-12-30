//! What a person chose for a session as the registry record holds it (`sessions.json`): the fields that are written, the reading back with every shape checked, and the two
//! shape checks of a chosen model and effort. A leaf of the host since M28-P10-S5 (it was in `folders`): the registry reads and writes its records by it and names the folders
//! no more, and the socket and the remote sessions check a model and an effort by it.

use serde_json::{json, Map, Value};
use std::path::Path;

use lico_core::kept::Settings;
use lico_core::session::obj;
use lico_core::wire::name_shape;
use lico_util::shape::{refused_char, valid_path_shape};

pub fn valid_model(text: &str) -> bool {
    // the first character is a letter or digit, so a value can never read as an option of the program (`-x`)
    text.len() <= 60 && text.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

pub fn valid_effort(text: &str) -> bool {
    !text.is_empty() && text.len() <= 16 && text.bytes().all(|b| b.is_ascii_lowercase())
}

/// Validates a concrete SSH host alias (`1..=128` ASCII `[A-Za-z0-9._-]`, never starting with `-`).
pub fn valid_ssh_host(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 128
        && bytes[0].is_ascii_alphanumeric()
        && bytes.iter().all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'.' | b'_' | b'-'))
}

/// The fields of the registry record: `scratch` is always written, the rest only when chosen.
pub fn settings_record_fields(settings: &Settings) -> Map<String, Value> {
    let mut fields = obj(json!({"scratch": settings.cwd.is_none()}));
    for (key, value) in [
        ("cwd", &settings.cwd),
        ("name", &settings.name),
        ("chosen_model", &settings.model),
        ("chosen_effort", &settings.effort),
        ("worktree_repo", &settings.worktree_repo),
        ("worktree_branch", &settings.worktree_branch),
    ] {
        if let Some(value) = value {
            fields.insert(key.to_string(), json!(value));
        }
    }
    if settings.ultracode {
        fields.insert("chosen_ultracode".into(), json!(true));
    }
    if let Some(t) = &settings.target {
        fields.extend([("local_endpoint", json!(t.addr.to_string())), ("local_api", json!(t.api.word())), ("local_context", json!(t.context_tokens))].map(|(k, v)| (k.to_string(), v)));
        if let Some(host) = &t.ssh_host {
            fields.insert("local_ssh_host".to_string(), json!(host));
        }
        if t.pane_host != lico_driver::PaneHost::Auto {
            fields.insert("local_pane_host".to_string(), json!(t.pane_host.word()));
        }
        if let Some(vision) = t.vision {
            fields.insert("local_vision".to_string(), json!(vision));
        }
        if let Some(thinking) = t.enable_thinking {
            fields.insert("local_thinking".to_string(), json!(thinking));
        }
        if let Some(fmt) = &t.response_format {
            fields.insert("local_response_format".to_string(), json!(fmt));
        }
    }
    fields
}

/// Read the fields back. A record without `scratch` is an older one: a scratch workspace. A field that is
/// present with the wrong shape stops the load, like every other field of the registry.
pub fn settings_from_record(value: &Value, session: &str) -> Result<Settings, String> {
    let bad = |what: &str| format!("sessions.json has an invalid {what} for {session}");
    let scratch = match value.get("scratch") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad("scratch flag")),
    };
    let text = |key: &str, ok: fn(&str) -> bool| -> Result<Option<String>, String> {
        match value.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if ok(s) => Ok(Some(s.clone())),
            Some(_) => Err(bad(key)),
        }
    };
    let cwd = text("cwd", |s| valid_path_shape(s) && Path::new(s).is_absolute())?;
    if scratch == cwd.is_some() {
        return Err(bad("folder"));
    }
    let worktree_repo = text("worktree_repo", |s| valid_path_shape(s) && Path::new(s).is_absolute())?;
    let worktree_branch = text("worktree_branch", crate::worktree::valid_branch_shape)?;
    if worktree_repo.is_some() != worktree_branch.is_some() || (worktree_repo.is_some() && cwd.is_none()) {
        return Err(bad("worktree"));
    }
    // A name stored before the hidden characters were refused loads without them; one holding a control character stops the load as before.
    let name = match value.get("name") {
        Some(Value::String(s)) if !s.chars().any(char::is_control) => {
            let kept: String = s.chars().filter(|c| !refused_char(*c)).collect();
            if name_shape(&kept) { Some(kept) } else { return Err(bad("name")) }
        }
        _ => text("name", name_shape)?,
    };
    let model = text("chosen_model", valid_model)?;
    let effort = text("chosen_effort", valid_effort)?;
    let ultracode = match value.get("chosen_ultracode") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(on)) => *on,
        Some(_) => return Err(bad("chosen_ultracode")),
    };
    let target = match value.get("local_endpoint") {
        None | Some(Value::Null) => None,
        Some(Value::String(endpoint)) => {
            let addr = lico_driver::parse_endpoint(endpoint).ok_or_else(|| bad("local endpoint"))?;
            let api = value.get("local_api").and_then(Value::as_str).and_then(lico_driver::parse_api).ok_or_else(|| bad("local api"))?;
            let context_tokens = value.get("local_context").and_then(Value::as_u64).filter(|n| *n <= 1_048_576).ok_or_else(|| bad("local context"))? as u32;
            let ssh_host = match value.get("local_ssh_host") {
                None | Some(Value::Null) => None,
                Some(Value::String(host)) if valid_ssh_host(host) => Some(host.clone()),
                Some(_) => return Err(bad("local ssh host")),
            };
            let pane_host = match value.get("local_pane_host") {
                None | Some(Value::Null) => lico_driver::PaneHost::Auto,
                Some(Value::String(s)) => lico_driver::parse_pane_host(s).ok_or_else(|| bad("local pane host"))?,
                Some(_) => return Err(bad("local pane host")),
            };
            let opt_bool = |key: &str| -> Result<Option<bool>, String> {
                match value.get(key) {
                    None | Some(Value::Null) => Ok(None),
                    Some(Value::Bool(b)) => Ok(Some(*b)),
                    Some(_) => Err(bad(key)),
                }
            };
            let vision = opt_bool("local_vision")?;
            let enable_thinking = opt_bool("local_thinking")?;
            let response_format = match value.get("local_response_format") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(lico_driver::parse_response_format(s).ok_or_else(|| bad("local response format"))?.to_string()),
                Some(_) => return Err(bad("local response format")),
            };
            Some(lico_driver::Target {
                addr,
                api,
                model: model.clone().ok_or_else(|| bad("model"))?,
                context_tokens,
                ssh_host,
                pane_host,
                vision,
                effort: effort.clone(),
                enable_thinking,
                response_format,
            })
        }
        Some(_) => return Err(bad("local endpoint")),
    };
    Ok(Settings { target, cwd, name, model, effort, ultracode, worktree_repo, worktree_branch, resume_id: None, resume_latest: false, without_program: false, for_another: false })
}

#[cfg(test)]
#[path = "../../../tests/components/host-fs/unit/settings_record_tests.rs"]
mod tests;

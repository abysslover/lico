//! Rewriting persisted folder references in `settings.json` (`last_cwd`, `dir_history`, `dir_bookmarks`) when a project
//! migrates from `from` to `to`.

use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;

use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use lico_util::flags::O_NOFOLLOW;

use super::{read_object, settings_path, FILE_NAME, MAX_SETTINGS_BYTES};

fn trim_slash(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() && path.starts_with('/') { "/" } else { trimmed }
}

/// Remaps `raw` from `from` (or a strict subpath under `from`) to `to` (preserving any subpath).
pub fn remap_path(raw: &str, from: &str, to: &str) -> Option<String> {
    let raw = trim_slash(raw);
    let from = trim_slash(from);
    let to = trim_slash(to);
    if raw == from {
        return Some(to.to_string());
    }
    let rest = raw.strip_prefix(from)?.strip_prefix('/')?;
    if to == "/" {
        Some(format!("/{rest}"))
    } else {
        Some(format!("{to}/{rest}"))
    }
}

fn is_local_nav_entry(obj: &serde_json::Map<String, Value>) -> bool {
    let global = obj.get("global").and_then(Value::as_bool).unwrap_or(false);
    let remote = obj.get("ssh_host").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    !global && !remote
}

fn remap_nav_array(arr: &[Value], from: &str, to: &str, dedup_adjacent: bool, tracked_idx: Option<usize>) -> (Vec<Value>, bool, Option<usize>) {
    let mut out = Vec::with_capacity(arr.len());
    let mut changed = false;
    let mut mapped_idx = None;
    for (i, item) in arr.iter().enumerate() {
        let mut next = item.clone();
        if let Some(obj) = next.as_object_mut().filter(|o| is_local_nav_entry(o)) {
            if let Some(new_cwd) = obj.get("cwd").and_then(Value::as_str).and_then(|c| remap_path(c, from, to)) {
                obj.insert("cwd".into(), Value::String(new_cwd));
                changed = true;
            }
        }
        let pos = if dedup_adjacent && out.last() == Some(&next) {
            changed = true;
            out.len() - 1
        } else {
            out.push(next);
            out.len() - 1
        };
        if tracked_idx == Some(i) {
            mapped_idx = Some(pos);
        }
    }
    (out, changed, mapped_idx)
}

/// Rewrites `last_cwd`, `dir_history`, and `dir_bookmarks` in `settings.json` atomically (`0600`) when any entry matches
/// `from` or a subpath under `from`. Returns `Ok(true)` if the file was updated, `Ok(false)` if unchanged or absent.
pub fn migrate_paths(handoff_dir: &Path, from: &str, to: &str) -> Result<bool, &'static str> {
    migrate_paths_opts(handoff_dir, from, to, true)
}

/// Same as `migrate_paths`, allowing callers (e.g. `project.migrate --sessions none`) to leave live `dir_history`
/// untouched while still updating `last_cwd` and `dir_bookmarks`.
pub fn migrate_paths_opts(handoff_dir: &Path, from: &str, to: &str, rewrite_history: bool) -> Result<bool, &'static str> {
    if trim_slash(from) == trim_slash(to) {
        return Ok(false);
    }
    let path = settings_path(handoff_dir);
    let Some(mut map) = read_object(&path) else {
        return Ok(false);
    };
    let mut changed = false;
    if let Some(new_cwd) = map.get("last_cwd").and_then(Value::as_str).and_then(|c| remap_path(c, from, to)) {
        map.insert("last_cwd".into(), Value::String(new_cwd));
        changed = true;
    }
    if rewrite_history {
        if let Some(arr) = map.get("dir_history").and_then(Value::as_array) {
            let raw_idx = map.get("dir_history_idx").and_then(Value::as_i64);
            let tracked = raw_idx.and_then(|i| usize::try_from(i).ok());
            let (next, c, mapped_idx) = remap_nav_array(arr, from, to, true, tracked);
            if c {
                let len = next.len();
                map.insert("dir_history".into(), Value::Array(next));
                if let Some(idx) = raw_idx {
                    let next_idx = if len == 0 {
                        0
                    } else if let Some(m) = mapped_idx {
                        (m as i64).clamp(0, (len - 1) as i64)
                    } else {
                        idx.clamp(0, (len - 1) as i64)
                    };
                    map.insert("dir_history_idx".into(), json!(next_idx));
                }
                changed = true;
            }
        }
    }
    if let Some(arr) = map.get("dir_bookmarks").and_then(Value::as_array) {
        let (next, c, _) = remap_nav_array(arr, from, to, false, None);
        if c {
            map.insert("dir_bookmarks".into(), Value::Array(next));
            changed = true;
        }
    }
    if !changed {
        return Ok(false);
    }
    let parent = path.parent().unwrap_or(Path::new("."));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent).map_err(|_| "settings_failed")?;
    let mut text = Value::Object(map).to_string();
    text.push('\n');
    if text.len() as u64 > MAX_SETTINGS_BYTES {
        return Err("settings_failed");
    }
    let tmp = parent.join(format!(".{FILE_NAME}.{}", lico_util::random::random_hex(8)));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(&tmp)
        .and_then(|mut file| {
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("settings_failed");
    }
    Ok(true)
}

#[cfg(test)]
#[path = "../../../../tests/components/host-fs/unit/host_settings/migrate_tests.rs"]
mod tests;

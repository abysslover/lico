//! Owner-only configuration reader for `<state_dir>/sandboxes.json` (`SBX-01`).

use crate::{valid_id, valid_net, Error};
use lico_util::flags::O_NOFOLLOW;
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "sandboxes.json";
const O_CLOEXEC: i32 = 0o2_000_000;
const MAX_CONFIG_BYTES: usize = 64 * 1024;
const MAX_PROFILES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub label: String,
    pub runner: PathBuf,
    pub default_net: String,
    pub default_job: String,
}

extern "C" {
    fn geteuid() -> u32;
}

fn current_euid() -> u32 {
    unsafe { geteuid() }
}

fn valid_label(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty() && text.len() <= 80 && !text.chars().any(|c| c.is_control())
}

fn validate_runner(raw: &str) -> Result<PathBuf, Error> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(Error::ConfigInvalid);
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err(Error::RunnerInvalid);
    }
    let lmeta = fs::symlink_metadata(&path).map_err(|_| Error::RunnerInvalid)?;
    if lmeta.file_type().is_symlink() {
        return Err(Error::RunnerInvalid);
    }
    let meta = fs::metadata(&path).map_err(|_| Error::RunnerInvalid)?;
    if !meta.is_file() {
        return Err(Error::RunnerInvalid);
    }
    let euid = current_euid();
    if meta.uid() != euid {
        return Err(Error::RunnerInvalid);
    }
    let mode = meta.permissions().mode();
    if mode & 0o022 != 0 || mode & 0o111 == 0 {
        return Err(Error::RunnerInvalid);
    }
    Ok(path)
}

/// Loads and validates profiles from `<state_dir>/sandboxes.json`.
/// Missing config yields an empty list; symlink/perm errors return `Error::ConfigInsecure`.
pub fn load_profiles(state_dir: &Path) -> Result<Vec<Profile>, Error> {
    let path = state_dir.join(CONFIG_FILE);
    let mut file = match OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_CLOEXEC).open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(Error::ConfigInsecure),
    };
    let meta = file.metadata().map_err(|_| Error::ConfigInsecure)?;
    if !meta.is_file() || meta.uid() != current_euid() || (meta.permissions().mode() & 0o077 != 0) {
        return Err(Error::ConfigInsecure);
    }
    if meta.len() > MAX_CONFIG_BYTES as u64 {
        return Err(Error::ConfigInvalid);
    }
    let mut buf = Vec::with_capacity((meta.len() as usize).min(MAX_CONFIG_BYTES) + 1);
    file.by_ref().take((MAX_CONFIG_BYTES + 1) as u64).read_to_end(&mut buf).map_err(|_| Error::ConfigInsecure)?;
    if buf.len() > MAX_CONFIG_BYTES {
        return Err(Error::ConfigInvalid);
    }
    let root: Value = serde_json::from_slice(&buf).map_err(|_| Error::ConfigInvalid)?;
    let obj = root.as_object().ok_or(Error::ConfigInvalid)?;
    if !obj.keys().all(|k| k == "profiles") {
        return Err(Error::ConfigInvalid);
    }
    let arr = obj.get("profiles").and_then(Value::as_array).ok_or(Error::ConfigInvalid)?;
    if arr.len() > MAX_PROFILES {
        return Err(Error::ConfigInvalid);
    }
    let mut seen = HashSet::new();
    let mut profiles = Vec::with_capacity(arr.len());
    for entry in arr {
        let map = entry.as_object().ok_or(Error::ConfigInvalid)?;
        if !map.keys().all(|k| matches!(k.as_str(), "id" | "label" | "runner" | "default_net" | "default_job")) {
            return Err(Error::ConfigInvalid);
        }
        let id = map.get("id").and_then(Value::as_str).filter(|s| valid_id(s)).ok_or(Error::ConfigInvalid)?;
        if !seen.insert(id.to_string()) {
            return Err(Error::ConfigInvalid);
        }
        let label = map.get("label").and_then(Value::as_str).filter(|s| valid_label(s)).ok_or(Error::ConfigInvalid)?;
        let runner_raw = map.get("runner").and_then(Value::as_str).ok_or(Error::ConfigInvalid)?;
        let runner = validate_runner(runner_raw)?;
        let default_net = map.get("default_net").and_then(Value::as_str).unwrap_or("off");
        if !valid_net(default_net) {
            return Err(Error::ConfigInvalid);
        }
        let default_job = map.get("default_job").and_then(Value::as_str).unwrap_or("default");
        if !valid_id(default_job) {
            return Err(Error::ConfigInvalid);
        }
        profiles.push(Profile {
            id: id.to_string(),
            label: label.to_string(),
            runner,
            default_net: default_net.to_string(),
            default_job: default_job.to_string(),
        });
    }
    Ok(profiles)
}

/// Finds a single validated profile by `id`.
pub fn find_profile(state_dir: &Path, id: &str) -> Result<Profile, Error> {
    if !valid_id(id) {
        return Err(Error::BadRequest);
    }
    load_profiles(state_dir)?.into_iter().find(|p| p.id == id).ok_or(Error::UnknownProfile)
}

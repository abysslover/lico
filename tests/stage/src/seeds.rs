//! Conversations the programs left on the disk before Lico came: made here in the form each program writes.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Writes the lines of a record, for the owner alone, last changed at `at` (seconds since 1970).
#[track_caller]
pub fn record(path: &Path, lines: &[Value], at: u64) {
    private_folder(path.parent().unwrap());
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    changed_at(path, at);
}

pub fn changed_at(path: &Path, at: u64) {
    std::fs::File::options().append(true).open(path).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(at)).unwrap();
}

pub fn private_folder(at: &Path) {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(at).unwrap();
}

/// A conversation of Claude in its home: one question and its answer, in the folder `cwd`.
pub fn claude(home: &Path, project: &str, id: &str, cwd: &str, asked: &str, answered: &str, at: u64) -> PathBuf {
    let path = home.join("projects").join(project).join(format!("{id}.jsonl"));
    let lines = [
        json!({"type": "user", "cwd": cwd, "message": {"role": "user", "content": asked}}),
        json!({"type": "assistant", "cwd": cwd, "message": {"role": "assistant", "content": [{"type": "text", "text": answered}]}}),
    ];
    record(&path, &lines, at);
    path
}

/// The same of Codex, which begins with the words it gives the model of itself.
pub fn codex(home: &Path, id: &str, cwd: &str, asked: &str, answered: &str, at: u64) -> PathBuf {
    let path = home.join("sessions/2026/11/12").join(format!("rollout-2026-11-12T10-00-00-{id}.jsonl"));
    let said = |role: &str, kind: &str, text: &str| json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}});
    let lines = [
        json!({"type": "session_meta", "payload": {"id": id, "cwd": cwd}}),
        said("user", "input_text", "<environment_context>\n<cwd>/tmp</cwd>"),
        said("user", "input_text", asked),
        said("assistant", "output_text", answered),
    ];
    record(&path, &lines, at);
    path
}

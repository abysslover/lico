//! Conversations the programs left on the disk before Lico came: made here in the form each program writes.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::agy_store::{Step, Store};

/// Writes the lines of a record, for the owner alone, last changed at `at` (seconds since 1970).
#[track_caller]
pub fn record(path: &Path, lines: &[Value], at: u64) {
    file(path, lines.iter().map(|line| format!("{line}\n")).collect::<String>().as_bytes(), at);
}

/// The same for a file of any content.
#[track_caller]
pub fn file(path: &Path, data: &[u8], at: u64) {
    private_folder(path.parent().unwrap());
    std::fs::write(path, data).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()));
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    changed_at(path, at);
}

pub fn changed_at(path: &Path, at: u64) {
    std::fs::File::options().append(true).open(path).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(at)).unwrap();
}

pub fn private_folder(at: &Path) {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(at).unwrap_or_else(|cause| panic!("{}: {cause}", at.display()));
}

/// What `role` (`user` or `assistant`) said, as a line of Claude's record.
pub fn claude_said(cwd: &str, role: &str, text: &str) -> Value {
    let content = if role == "user" { json!(text) } else { json!([{"type": "text", "text": text}]) };
    json!({"type": role, "cwd": cwd, "message": {"role": role, "content": content}})
}

/// Where Claude keeps the record of a conversation.
pub fn claude_place(home: &Path, project: &str, id: &str) -> PathBuf {
    home.join("projects").join(project).join(format!("{id}.jsonl"))
}

/// A conversation of Claude in its home: one question and its answer, in the folder `cwd`.
pub fn claude(home: &Path, project: &str, id: &str, cwd: &str, asked: &str, answered: &str, at: u64) -> PathBuf {
    let path = claude_place(home, project, id);
    record(&path, &[claude_said(cwd, "user", asked), claude_said(cwd, "assistant", answered)], at);
    path
}

/// What `role` (`user`, `assistant`, `developer`) said, as a line of Codex's record.
pub fn codex_said(role: &str, text: &str) -> Value {
    let kind = if role == "assistant" { "output_text" } else { "input_text" };
    json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": [{"type": kind, "text": text}]}})
}

/// Where Codex keeps the record of a conversation that began on `day` (`2026-11-12`) at ten.
pub fn codex_place(home: &Path, day: &str, id: &str) -> PathBuf {
    home.join("sessions").join(day.replace('-', "/")).join(format!("rollout-{day}T10-00-00-{id}.jsonl"))
}

/// The same of Codex, which begins with the words it gives the model of itself.
pub fn codex(home: &Path, id: &str, cwd: &str, asked: &str, answered: &str, at: u64) -> PathBuf {
    let path = codex_place(home, "2026-11-12", id);
    let lines = [
        json!({"type": "session_meta", "payload": {"id": id, "cwd": cwd}}),
        codex_said("user", "<environment_context>\n<cwd>/tmp</cwd>"),
        codex_said("user", asked),
        codex_said("assistant", answered),
    ];
    record(&path, &lines, at);
    path
}

/// `data` as Codex compresses a record that is a week old: zstd frames of raw blocks (what the format allows, so that no encoder is needed), each of `cut` bytes, with a frame to skip after the first.
pub fn zstd_frames(data: &[u8], cut: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for (at, part) in data.chunks(cut).enumerate() {
        out.extend([0x28, 0xB5, 0x2F, 0xFD, 0xA0]);
        out.extend((part.len() as u32).to_le_bytes());
        out.extend(&((part.len() as u32) << 3 | 1).to_le_bytes()[..3]);
        out.extend(part);
        if at == 0 {
            out.extend([0x50, 0x2A, 0x4D, 0x18, 5, 0, 0, 0]);
            out.extend(b"extra");
        }
    }
    out
}

/// The folder of `agy` in the home of the person.
fn agy_home(home: &Path) -> PathBuf {
    home.join(".gemini/antigravity-cli")
}

/// Where `agy` keeps the store of a conversation.
pub fn agy_place(home: &Path, id: &str) -> PathBuf {
    agy_home(home).join("conversations").join(format!("{id}.db"))
}

/// The time of the first turn of `agy_turns`: a turn is 14 seconds long, the words of the person are said 4 seconds in, the answer after 5 and the one that is shown after 6.
pub const AGY_BASE: u64 = 1_764_000_000;

/// So many questions, each after two steps of a tool, with an answer the program thought about and a second one that it renders.
pub fn agy_turns(count: u64) -> Vec<Step> {
    let of = |n: u64| {
        let (idx, at) = (5 * n as i64, AGY_BASE + 14 * n);
        [
            Step::tool(idx, Some(at), &format!("TOOL-OUTPUT-{idx}")),
            Step::tool(idx + 1, Some(at + 2), &format!("TOOL-OUTPUT-{}", idx + 1)),
            Step::person(idx + 2, Some(at + 4), &format!("question {n}")),
            Step::program(idx + 3, Some(at + 5), Some(&format!("answer {n}")), Some("THINKING-NEVER-SAID"), None),
            Step::program(idx + 4, Some(at + 6), Some(&format!("plain {n}")), None, Some(&format!("shown {n}"))),
        ]
    };
    (0..count).flat_map(of).collect()
}

/// Puts a conversation of `agy` where the program keeps it.
#[track_caller]
pub fn agy(home: &Path, id: &str, steps: &[Step]) -> PathBuf {
    agy_like(home, id, steps, Store::default())
}

/// The same as the program marks its stores (M25-P20): a search reads no other.
#[track_caller]
pub fn agy_marked(home: &Path, id: &str, steps: &[Step]) -> PathBuf {
    agy_like(home, id, steps, Store { user_version: 1, ..Store::default() })
}

#[track_caller]
fn agy_like(home: &Path, id: &str, steps: &[Step], like: Store) -> PathBuf {
    let path = agy_place(home, id);
    like.make(&path, steps);
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    path
}

/// One prompt in the history `agy` keeps of all of them.
pub fn agy_prompt(text: &str, millis: u64, folder: &str, conversation: Option<&str>) -> Value {
    let mut entry = json!({"display": text, "timestamp": millis, "workspace": folder});
    if let Some(conversation) = conversation {
        entry["conversationId"] = conversation.into();
    }
    entry
}

/// Writes that history.
#[track_caller]
pub fn agy_history(home: &Path, entries: &[Value]) -> PathBuf {
    let path = agy_home(home).join("history.jsonl");
    record(&path, entries, AGY_BASE);
    path
}

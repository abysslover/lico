//! Every record a program keeps, by its name (`M33-P52`): the list of the conversations has only those a person can open, and what is searched is also what a sub-agent said and what no list names. `every`
//! opens no record, because it is asked for thousands of them every few seconds; `head` reads the beginning of one for what its name does not say.

use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::after::turns_of;
use super::until::Late;
use super::window::Stream;
use super::{folder_of, open_regular, title_of, MAX_RECORD};
use lico_claude_record::{next_line_at, Line};
use lico_util::shape::valid_provider_session;
use lico_zstd::Frames;

/// How deep a folder of records is looked into (Codex: `sessions/YYYY/MM/DD`; Claude: `subagents/workflows/<run>`).
const MAX_DEPTH: usize = 5;
/// The most names one walk looks at: a machine with more is not one person's.
const MAX_NAMES: usize = 200_000;
/// What is read of a record for its head. (The first question of a Codex record stands behind the instructions and the tools of the program, up to 226 KiB in, measured in M25-P27.)
const HEAD: u64 = 512 << 10;
/// The most that is read of the file beside the record of a sub-agent.
const MAX_BESIDE: u64 = 64 << 10;

/// A record and the conversation it is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The id of the conversation; of a sub-agent of Claude `<id of the conversation it works for>/<name of its file>`, because the name alone is no id of a conversation; of one
    /// that an old version of Claude put beside the conversations the name of its file (`agent-<x>`), for which conversation it works says only what is in it (`head`).
    pub id: String,
    pub path: PathBuf,
    /// The name says that it is the record of a sub-agent. Only that of Claude does: of Codex `head` tells it, of agy the list of the program (`lico_agy_store::summaries`).
    pub sub: bool,
    /// The conversation a sub-agent works for, when the name says it.
    pub parent: Option<String>,
}

/// What the beginning of a record says of its conversation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Head {
    pub sub: bool,
    pub parent: Option<String>,
    /// The first line of the person that can be a title, by the rule of the caller; of a sub-agent of Claude what it was started for. None while nothing of the kind was said.
    pub title: Option<String>,
    pub folder: Option<String>,
}

/// The names in a folder that are still looked at.
struct Walk {
    left: usize,
}

impl Walk {
    /// Gives each regular file (and with `deep` each of the folders below) to `each`, with its name. No link is followed; a folder that cannot be read is passed over.
    fn files(&mut self, dir: &Path, deep: usize, each: &mut dyn FnMut(&str, PathBuf)) {
        self.entries(dir, &mut |walk, name, path, is_dir| match is_dir {
            false => each(name, path),
            true if deep > 0 => walk.files(&path, deep - 1, each),
            true => {}
        });
    }

    fn entries(&mut self, dir: &Path, each: &mut dyn FnMut(&mut Walk, &str, PathBuf, bool)) {
        if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir()) {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            if self.left == 0 {
                return;
            }
            self.left -= 1;
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else { continue };
            if kind.is_dir() || kind.is_file() {
                each(self, &name, entry.path(), kind.is_dir());
            }
        }
    }
}

/// Every record that `program` keeps in `folder`, its own folder (`.claude`, `.codex`, `.gemini/antigravity-cli`) or a copy of the same shape, each id once, in the order of the ids. No record is opened.
pub fn every(program: &str, folder: &Path) -> Vec<Place> {
    let (mut walk, mut found) = (Walk { left: MAX_NAMES }, Vec::new());
    match program {
        "claude" => walk.entries(&folder.join("projects"), &mut |walk, _, project, is_dir| {
            if is_dir {
                walk.entries(&project, &mut |walk, name, path, is_dir| claude(walk, name, path, is_dir, &mut found));
            }
        }),
        "codex" => {
            for part in ["sessions", "archived_sessions"] {
                walk.files(&folder.join(part), MAX_DEPTH, &mut |name, path| found.extend(thread_of(name).map(|id| main(id, path))));
            }
        }
        "agy" => walk.files(&folder.join("conversations"), 0, &mut |name, path| found.extend(name.strip_suffix(".db").filter(|id| valid_provider_session(id)).map(|id| main(id, path)))),
        _ => {}
    }
    let mut newest: HashMap<String, Place> = HashMap::with_capacity(found.len());
    for place in found {
        if newest.get(&place.id).is_none_or(|other| age(&other.path) < age(&place.path)) {
            newest.insert(place.id.clone(), place);
        }
    }
    let mut all: Vec<Place> = newest.into_values().collect();
    all.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    all
}

fn main(id: &str, path: PathBuf) -> Place {
    Place { id: id.to_string(), path, sub: false, parent: None }
}

/// What one name in the folder of a project is: the record of a conversation, or the folder that conversation has beside it.
fn claude(walk: &mut Walk, name: &str, path: PathBuf, is_dir: bool, found: &mut Vec<Place>) {
    if !is_dir {
        // (old versions of the program put the records of the sub-agents here too, and name no conversation with them)
        found.extend(name.strip_suffix(".jsonl").filter(|id| valid_provider_session(id)).map(|id| Place { sub: id.starts_with("agent-"), ..main(id, path) }));
    } else if valid_provider_session(name) {
        walk.files(&path.join("subagents"), MAX_DEPTH, &mut |file, path| {
            if let Some(stem) = file.strip_suffix(".jsonl").filter(|stem| stem.starts_with("agent-")) {
                found.push(Place { id: format!("{name}/{stem}"), path, sub: true, parent: Some(name.to_string()) });
            }
        });
    }
}

/// The thread of a rollout: the uuid at the end of its name (`rollout-<time>-<uuid>.jsonl`, and `.jsonl.zst`).
fn thread_of(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".zst").unwrap_or(name).strip_suffix(".jsonl")?.strip_prefix("rollout-")?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    id.bytes().enumerate().all(|(k, b)| if matches!(k, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() }).then_some(id)
}

/// Which of two records of one conversation is the newer: by the name (that of a rollout begins with its time), then the plain one before the compressed one of the same name, as Codex itself chooses.
fn age(path: &Path) -> (&str, bool, &Path) {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let plain = name.strip_suffix(".zst");
    (plain.unwrap_or(name), plain.is_none(), path)
}

/// Whether the record of Claude at `path` is that of a sub-agent, in the folder of its conversation or, of an old version, beside the conversations.
pub(super) fn is_agent(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("agent-"))
}

/// The conversation that the sub-agent works for whose record of Claude is at `path` (`<id>/subagents/.../agent-*.jsonl`); None for any other record, and where
/// its name does not say it.
pub(super) fn works_for(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()?.strip_prefix("agent-")?;
    path.ancestors().skip(1).take(MAX_DEPTH + 1).find(|dir| dir.file_name().is_some_and(|n| n == "subagents"))?.parent()?.file_name()?.to_str()
}

/// What the beginning of the record at `path` says of its conversation. None for a program whose records do not say it (agy), and for a record that cannot be read or has no line yet.
/// `title_in` makes a title of a text, or says that none is in it: the rule is of the caller, who has it for its other conversations too.
pub fn head(program: &str, path: &Path, title_in: &dyn Fn(&str) -> Option<String>) -> Option<Head> {
    let program = ["claude", "codex"].into_iter().find(|known| *known == program)?;
    let file = open_regular(path).ok()?;
    let len = file.metadata().ok()?.len();
    let stream = if path.extension().is_some_and(|e| e == "zst") { Stream::Frames(Frames::new(file.take(len), MAX_RECORD)) } else { Stream::File(file.take(len)) };
    let mut reader = BufReader::with_capacity(64 << 10, Late(stream).take(HEAD));
    let agent = program == "claude" && is_agent(path);
    let mut head = Head { sub: agent, parent: works_for(path).filter(|_| agent).map(str::to_string), title: if agent { started_for(path) } else { None }, folder: None };
    let (mut line, mut first) = (Vec::new(), true);
    while head.title.is_none() || head.folder.is_none() || first {
        match next_line_at(&mut reader, &mut line, &mut 0) {
            Ok(Line::End) | Err(_) => break,
            Ok(Line::Long) => continue,
            Ok(Line::Whole | Line::Unended) => {} // the last one may be cut by the bound: it does not parse then
        }
        let Ok(mut value) = serde_json::from_slice::<Value>(&line) else { continue };
        // only the first line speaks of this thread: a thread that was forked has that of the other one after it
        if let Some(sub) = value.pointer("/payload/source/subagent").filter(|_| first && program == "codex") {
            head.sub = true;
            head.parent = sub.pointer("/thread_spawn/parent_thread_id").and_then(Value::as_str).filter(|id| valid_provider_session(id)).map(str::to_string);
            // its place among the threads (`/root/count_the_plums`) names its task, which itself is often not to be read; and a forked one has the first words of the other thread
            let place = sub.pointer("/thread_spawn/agent_path").and_then(Value::as_str);
            head.title = place.and_then(|place| title_in(&place.rsplit('/').next()?.replace('_', " ")));
        }
        // each line of a sub-agent has the id of the conversation it works for, which is all that says it where an old version put the record beside that conversation
        if first && agent && head.parent.is_none() {
            head.parent = value.get("sessionId").and_then(Value::as_str).filter(|id| valid_provider_session(id) && !id.starts_with("agent-")).map(str::to_string);
        }
        first = false;
        if head.folder.is_none() {
            head.folder = value.get("cwd").or_else(|| value.pointer("/payload/cwd")).and_then(Value::as_str).and_then(folder_of);
        }
        if head.title.is_none() {
            head.title = turns_of(program, &mut value, head.sub).into_iter().find_map(|(user, text, _)| title_in(&text).filter(|_| user));
        }
    }
    (!first).then_some(head)
}

/// What a sub-agent of Claude was started for: the `description` of the file beside its record.
fn started_for(record: &Path) -> Option<String> {
    let mut beside = Vec::new();
    open_regular(&record.with_extension("meta.json")).ok()?.take(MAX_BESIDE).read_to_end(&mut beside).ok()?;
    title_of(serde_json::from_slice::<Value>(&beside).ok()?.get("description"))
}

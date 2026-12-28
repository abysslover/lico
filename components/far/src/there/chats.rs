//! The conversations Claude Code and Codex wrote there under the accounts of Lico: a list of those held in one folder, and the end of one.

use std::fs::Metadata;
use std::io::{Read, Seek, SeekFrom, Write};
use lico_os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::find::codex_id;
use super::folders::checked;
use super::paths::{clip, named, names, open_regular, plain_folder, state_root, text};

const HEAD_BYTES: u64 = 64 * 1024;
const HEAD_LINES: usize = 50;
/// The most names of one folder that are looked at.
const NAMES: usize = 500;
const DEPTH: usize = 5;
const TITLE_CHARS: usize = 200;
/// The end of a conversation that is read.
const TAIL_BYTES: u64 = 256 * 1024;
const ASK_BYTES: u64 = 256 * 1024;
/// What Codex writes for itself on the side of the person.
const OWN: [&str; 5] = ["<environment_context>", "<permissions instructions>", "<user_instructions>", "<INSTRUCTIONS>", "# AGENTS.md instructions"];

fn some_names(folder: &Path) -> Vec<String> {
    let mut all = names(folder).unwrap_or_default();
    all.truncate(NAMES);
    all
}

/// The lines at the beginning of a record.
fn head(path: &Path) -> Option<(Vec<Value>, Metadata)> {
    let (file, meta) = open_regular(path).ok()??;
    let mut data = Vec::new();
    file.take(HEAD_BYTES).read_to_end(&mut data).ok()?;
    let lines = data.split(|b| *b == b'\n').take(HEAD_LINES).filter_map(|line| serde_json::from_slice(line).ok()).collect();
    Some((lines, meta))
}

fn word<'a>(v: &'a Value, name: &str) -> Option<&'a str> {
    v.get(name)?.as_str()
}

/// What a list tells of a conversation: its folder, the id it gives itself, the first words of the person.
type Told = (Option<String>, Option<String>, String);

fn claude_told(lines: &[Value]) -> Told {
    let folder = lines.iter().find_map(|v| word(v, "cwd")).map(str::to_string);
    let first = lines.iter().filter(|v| word(v, "type") == Some("user") && !set(v, "isSidechain") && !set(v, "isMeta")).find_map(|v| match v.get("message")?.get("content")? {
        Value::String(text) => Some(text.clone()).filter(|t| !t.trim().is_empty()),
        Value::Array(blocks) => {
            let texts: Vec<&str> = blocks.iter().filter(|b| word(b, "type") == Some("text")).filter_map(|b| word(b, "text")).filter(|t| !t.trim().is_empty()).collect();
            (!texts.is_empty()).then(|| texts.join("\n"))
        }
        _ => None,
    });
    (folder, None, first.unwrap_or_default())
}

fn set(v: &Value, name: &str) -> bool {
    v.get(name).and_then(Value::as_bool).unwrap_or(false)
}

/// A record that goes on from another one holds the first line of both: the last one says what it is, and every folder must be one that `fits`.
fn codex_told(lines: &[Value], fits: &dyn Fn(&str) -> bool) -> Told {
    let payloads = |kind: &'static str| lines.iter().filter(move |v| word(v, "type") == Some(kind)).filter_map(|v| v.get("payload"));
    let folders: Vec<&str> = payloads("session_meta").filter_map(|p| word(p, "cwd")).collect();
    let folder = folders.last().filter(|_| folders.iter().all(|f| fits(f))).map(|f| f.to_string());
    let id = payloads("session_meta").filter_map(|p| word(p, "id")).last().map(str::to_string);
    let first = payloads("response_item").filter(|p| word(p, "type") == Some("message") && word(p, "role") == Some("user")).find_map(|p| {
        p.get("content")?.as_array()?.iter().filter_map(|b| word(b, "text")).find(|t| !t.trim().is_empty() && !OWN.iter().any(|o| t.trim_start().starts_with(o)))
    });
    (folder, id, first.unwrap_or_default().to_string())
}

/// The records of Codex under a folder, five folders deep at most.
fn codex_records(sessions: PathBuf) -> impl Iterator<Item = (PathBuf, String)> {
    let mut stack = if plain_folder(&sessions) { vec![(sessions, 0)] } else { Vec::new() };
    std::iter::from_fn(move || {
        let (folder, depth) = stack.pop()?;
        let mut files = Vec::new();
        for name in some_names(&folder) {
            let path = folder.join(&name);
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if meta.is_dir() && depth < DEPTH {
                stack.push((path, depth + 1));
            } else if let Some(stem) = name.strip_suffix(".jsonl").filter(|_| meta.is_file()) {
                files.push((path, stem.to_string()));
            }
        }
        Some(files)
    })
    .flatten()
}

fn claude_folders(account: &Path) -> Vec<PathBuf> {
    let projects = account.join("claude/projects");
    if !plain_folder(&projects) {
        return Vec::new();
    }
    some_names(&projects).into_iter().map(|p| projects.join(p)).filter(|p| plain_folder(p)).collect()
}

/// The conversations of the accounts named on standard input (a JSON list of pairs, an account and its program) that were held in `folder`; without a folder those of the
/// workspaces Lico made there.
pub fn list(folder: &str) -> Result<Value, &'static str> {
    let folder = if folder.is_empty() { None } else { Some(checked(folder)?) };
    let mut asked = Vec::new();
    std::io::stdin().lock().take(ASK_BYTES).read_to_end(&mut asked).map_err(|_| "remote_failed")?;
    let accounts: Vec<(String, String)> = serde_json::from_slice::<Vec<Vec<String>>>(&asked)
        .map_err(|_| "remote_failed")?
        .into_iter()
        .filter_map(|pair| <[String; 2]>::try_from(pair).ok().map(Into::into))
        .filter(|(account, _): &(String, String)| named(account))
        .collect();
    let root = state_root();
    let workspaces = root.join("workspaces");
    let fits = |its: &str| match &folder {
        Some(folder) => its.starts_with('/') && its.trim_end_matches('/') == folder.trim_end_matches('/'),
        None => Path::new(its).starts_with(&workspaces),
    };
    let mut items = Vec::new();
    for (account, program) in &accounts {
        let home = root.join("accounts").join(account);
        let mut one = |id: &str, told: Told, meta: &Metadata| {
            let (its, given, first) = told;
            let Some(its) = its.filter(|its| fits(its)) else { return };
            let id = given.as_deref().filter(|g| !g.is_empty()).unwrap_or(id);
            items.push(json!({"p": program, "s": id, "a": account, "c": its, "t": clip(&first, TITLE_CHARS), "u": meta.mtime()}));
        };
        match program.as_str() {
            "claude" => {
                for project in claude_folders(&home) {
                    for file in some_names(&project) {
                        let Some(id) = file.strip_suffix(".jsonl") else { continue };
                        if let Some((lines, meta)) = head(&project.join(&file)) {
                            one(id, claude_told(&lines), &meta);
                        }
                    }
                }
            }
            "codex" => {
                for (path, stem) in codex_records(home.join("codex/sessions")) {
                    if let Some((lines, meta)) = head(&path) {
                        one(codex_id(&stem), codex_told(&lines, &fits), &meta);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(json!({"cwd": folder.as_deref().and_then(|f| text(Path::new(f))), "items": items}))
}

/// Writes the end of a conversation as it is.
pub fn turns(account: &str, program: &str, session: &str) {
    let home = state_root().join("accounts").join(account);
    let found = if program == "claude" {
        let file = format!("{session}.jsonl");
        claude_folders(&home).into_iter().map(|p| p.join(&file)).find(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
    } else {
        codex_records(home.join("codex/sessions")).find(|(_, stem)| stem == session || stem.ends_with(&format!("-{session}"))).map(|(path, _)| path)
    };
    let Some((mut file, meta)) = found.and_then(|path| open_regular(&path).ok()?) else { return };
    let _ = file.seek(SeekFrom::Start(meta.len().saturating_sub(TAIL_BYTES)));
    let _ = std::io::copy(&mut file.take(TAIL_BYTES), &mut std::io::stdout().lock());
    let _ = std::io::stdout().flush();
}

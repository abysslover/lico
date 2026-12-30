//! Sessions in a folder the person picked: the checks of that folder, what a person chose for a session (folder,
//! name, model, effort), the list of recent folders, what the installed Claude Code program offers as models and
//! efforts, and the removal of a scratch workspace. The core only calls these functions.
//!
//! Nothing in a chosen folder is ever created or removed by the host. A scratch workspace (`workspace_root/<id>`,
//! made by the host for a session that was given no folder) is the only directory the host deletes, and only after
//! its name is checked to be a session id and the path to be a real directory, not a link.

use serde_json::{json, Map, Value};
use lico_os::Bare as _;
use std::io::{Read, Write};
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use crate::core::{Reply, Shared};
use crate::folder_check::check_folder;
use crate::session::{obj, Session};
use crate::kept::Settings;
use crate::settings_record::{valid_effort, valid_model};
use lico_util::shape::valid_path_shape;

const RECENT: usize = 10;
const HELP_LIMIT: Duration = Duration::from_secs(3);
const HELP_GRACE: Duration = Duration::from_secs(1);


/// The choices of a `session.create` request (its shape was checked by `ipc::valid_request`).
pub fn settings_of_request(request: &Map<String, Value>) -> Settings {
    let field = |key: &str| request.get(key).and_then(Value::as_str).filter(|v| !v.is_empty()).map(str::to_string);
    Settings {
        cwd: field("cwd"),
        name: field("name"),
        model: field("model"),
        effort: field("effort"),
        ultracode: false,
        worktree_repo: None,
        worktree_branch: field("worktree_branch"),
        resume_id: field("resume_id"),
        resume_latest: request.get("resume_latest").and_then(Value::as_bool).unwrap_or(false),
        without_program: request.get("start").and_then(Value::as_bool) == Some(false),
        for_another: false,
        target: target_of_request(request),
    }
}

/// What a `session.create` may ask for, checked before anything starts: the folder (and made canonical), and the
/// model and effort, which only a Claude Code session has (the efforts must be the ones the program lists).
pub fn prepare(shared: &Shared, kind: &str, mut chosen: Settings) -> Result<Settings, &'static str> {
    if let Some(folder) = &chosen.cwd {
        if kind == "synthetic" {
            return Err("option_unavailable");
        }
        chosen.cwd = Some(check_folder(shared, folder)?);
    }
    if let Some(branch) = chosen.worktree_branch.take() {
        if !matches!(kind, "claude" | "codex") {
            return Err("option_unavailable");
        }
        let folder = chosen.cwd.as_deref().ok_or("worktree_needs_folder")?;
        let repo = crate::worktree::git_toplevel(folder).ok_or("not_git_repo")?;
        let clean = crate::worktree::check_branch(&branch)?;
        chosen.worktree_repo = Some(repo);
        chosen.worktree_branch = Some(clean);
    }
    if chosen.model.is_some() || chosen.effort.is_some() {
        match kind {
            "claude" if chosen.effort.as_ref().map_or(true, |e| claude_help(shared).efforts.contains(e)) => {}
            "codex" => lico_offered::check_new(&codex_models(shared), chosen.model.as_deref(), chosen.effort.as_deref())?,
            _ => return Err("option_unavailable"),
        }
    }
    if let Some(ref rid) = chosen.resume_id {
        if !matches!(kind, "claude" | "codex") {
            return Err("option_unavailable");
        }
        if !lico_util::shape::valid_provider_session(rid) {
            return Err("bad_request");
        }
    }
    chosen.name = chosen.name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    Ok(chosen)
}

/// The directory a provider process runs in: the chosen folder, checked again now (it may be gone, or may have become
/// a link into the host's state), else the session's scratch workspace, made if it is not there.
pub fn working_dir(shared: &Shared, session: &Arc<Mutex<Session>>) -> Result<PathBuf, &'static str> {
    let (id, cwd, is_worktree) = {
        let s = session.lock().unwrap();
        (s.id.clone(), s.settings.cwd.clone(), s.settings.worktree_repo.is_some())
    };
    if let Some(folder) = cwd {
        return if is_worktree {
            crate::worktree::check_worktree_dir(shared, &id, &folder)
        } else {
            check_folder(shared, &folder).map(PathBuf::from)
        };
    }
    let workspace = shared.cfg.workspace_root.join(id);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&workspace).map_err(|_| "busy")?;
    Ok(workspace)
}

/// Remove the scratch workspace of a session. The path is built from the id alone, never read from a record, and
/// only a session without a chosen folder has one; a link is never followed.
pub fn remove_scratch(shared: &Shared, id: &str, scratch: bool) {
    remove_scratch_in(&shared.cfg.workspace_root, id, scratch);
}

/// Everything the host made for a session that is deleted: its scratch workspace (if it had no chosen folder) and its inbox of received files.
pub fn remove_own(shared: &Shared, id: &str, scratch: bool) {
    crate::vdisplay::stop(id);
    crate::hooks::folder_removed(shared, id);
    crate::tokens::forget(id);
    remove_scratch(shared, id, scratch);
    crate::handoff::remove_inbox(&shared.cfg.handoff_dir, id);
    crate::session_tmp::remove_session(shared, id);
}

fn remove_scratch_in(root: &Path, id: &str, scratch: bool) {
    if !scratch || !crate::wire::valid_session_id(id) {
        return;
    }
    let path = root.join(id);
    if std::fs::symlink_metadata(&path).map_or(false, |m| m.is_dir()) {
        let _ = std::fs::remove_dir_all(&path);
    }
}

/// The `endpoint`, `api` and `context_tokens` of a `session.create` request, with the model and optional vision/pane/inference flags: a target, when the request has all that makes one.
fn target_of_request(request: &Map<String, Value>) -> Option<lico_driver::Target> {
    let addr = lico_driver::parse_endpoint(request.get("endpoint")?.as_str()?)?;
    let api = lico_driver::parse_api(request.get("api")?.as_str()?)?;
    let model = request.get("model")?.as_str().filter(|m| !m.is_empty())?.to_string();
    let context_tokens = request.get("context_tokens").and_then(Value::as_u64).unwrap_or(0) as u32;
    let ssh_host = request.get("ssh_host").and_then(Value::as_str).filter(|s| crate::settings_record::valid_ssh_host(s)).map(str::to_string);
    let pane_host = request.get("pane_host").and_then(Value::as_str).and_then(lico_driver::parse_pane_host).unwrap_or_default();
    let vision = request.get("vision").and_then(Value::as_bool);
    let effort = request.get("effort").and_then(Value::as_str).filter(|e| valid_effort(e)).map(str::to_string);
    let enable_thinking = request.get("enable_thinking").and_then(Value::as_bool);
    let response_format = request.get("response_format").and_then(Value::as_str).and_then(lico_driver::parse_response_format).map(str::to_string);
    Some(lico_driver::Target { addr, api, model, context_tokens, ssh_host, pane_host, vision, effort, enable_thinking, response_format })
}

/// What the status entry of a session says about its choices.
pub fn annotate(entry: &mut Value, s: &Session) {
    entry["scratch"] = json!(s.settings.cwd.is_none());
    entry["last_active_at"] = json!(s.last_active_at);
    let qkey = crate::quota::session_key(s.provider, s.account.as_deref());
    let usage = crate::quota::usage_json(&qkey);
    if !usage.is_null() {
        entry["account_usage"] = usage;
    }
    crate::tokens::annotate(entry, &s.id);
    for (key, value) in [("cwd", &s.settings.cwd), ("name", &s.settings.name), ("auto_title", &s.auto_title), ("chosen_model", &s.settings.model), ("chosen_effort", &s.settings.effort)] {
        if let Some(value) = value {
            entry[key] = json!(value);
        }
    }
    if let (None, Some(effort), true) = (&s.settings.effort, &s.offered.effort, s.provider != "agy") {
        entry["effort"] = json!(effort); // nobody chose one: what the program works with (M31-P07y; the name of a model of agy says its level)
    }
    if let Some(t) = &s.settings.target {
        entry["local_endpoint"] = json!(t.addr.to_string());
        if let Some(ssh_host) = &t.ssh_host {
            entry["ssh_host"] = json!(ssh_host);
        }
        if t.pane_host != lico_driver::PaneHost::Auto {
            entry["pane_host"] = json!(t.pane_host.word());
        }
        if let Some(vision) = t.vision {
            entry["local_vision"] = json!(vision);
        }
        if let Some(thinking) = t.enable_thinking {
            entry["local_thinking"] = json!(thinking);
        }
        if let Some(fmt) = &t.response_format {
            entry["local_response_format"] = json!(fmt);
        }
    }
}

/// Give a session a name, or take it away again (an empty name). Nothing the agent sees changes.
pub fn rename(shared: &Shared, session: &str, name: &str) -> Reply {
    let found = crate::core::find(shared, session).ok_or("unknown_session")?;
    let shown = {
        let mut s = found.lock().unwrap();
        if s.purged {
            return Err("unknown_session");
        }
        s.settings.name = Some(name.trim().to_string()).filter(|n| !n.is_empty());
        s.settings.name.clone()
    };
    crate::registry::save(shared);
    crate::hooks::session_renamed(shared, session);
    Ok(obj(json!({"session": session, "name": shown})))
}

// ----------------------------------------------------------------- recent folders

fn recent_path(shared: &Shared) -> PathBuf {
    shared.cfg.registry_dir.join("recent_folders.json")
}

/// What the last session was started with, for the new-session screen to offer again: only what was chosen.
pub(crate) fn last_of(kind: &str, account: Option<&str>, mode: &str, chosen: &Settings) -> Map<String, Value> {
    let mut last = obj(json!({"kind": kind, "mode": mode}));
    let remembered_cwd = chosen.worktree_repo.as_deref().or(chosen.cwd.as_deref());
    for (key, value) in [("account", account), ("cwd", remembered_cwd), ("model", chosen.model.as_deref()), ("effort", chosen.effort.as_deref())] {
        if let Some(value) = value {
            last.insert(key.to_string(), json!(value));
        }
    }
    if let Some(t) = &chosen.target {
        // a local session: where its model is (an address, a format, the window, and optional ssh host), never a key or anything a server said
        last.extend([("endpoint", json!(t.addr.to_string())), ("api", json!(t.api.word()))].map(|(k, v)| (k.to_string(), v)));
        if t.context_tokens > 0 { last.insert("context_tokens".into(), json!(t.context_tokens)); }
        if let Some(host) = &t.ssh_host { last.insert("ssh_host".into(), json!(host)); }
    }
    last
}

/// The record as stored: the folders, newest first, and what the last session was started with. A file that cannot be read
/// or is not valid is an empty record, and a field of the wrong shape is dropped: it is a convenience, not a record of sessions.
pub(crate) fn stored(shared: &Shared) -> (Vec<String>, Map<String, Value>) {
    parse_record(&std::fs::read_to_string(recent_path(shared)).unwrap_or_default())
}

fn parse_record(text: &str) -> (Vec<String>, Map<String, Value>) {
    let parsed: Value = serde_json::from_str(text).unwrap_or_default();
    let list = parsed["folders"].as_array().cloned().unwrap_or_default();
    let folders = list.iter().filter_map(Value::as_str).filter(|f| valid_path_shape(f) && Path::new(f).is_absolute()).take(RECENT).map(str::to_string).collect();
    let checks: [(&str, fn(&str) -> bool); 9] = [
        ("kind", |s| matches!(s, "claude" | "codex" | "local" | "agy")),
        ("endpoint", |s| lico_driver::parse_endpoint(s).is_some()),
        ("api", |s| lico_driver::parse_api(s).is_some()),
        ("ssh_host", crate::settings_record::valid_ssh_host),
        ("account", |s| !s.is_empty() && s.chars().count() <= 64 && !s.chars().any(char::is_control)),
        ("mode", |s| matches!(s, "auto" | "default")),
        ("cwd", |s| valid_path_shape(s) && Path::new(s).is_absolute()),
        ("model", valid_model),
        ("effort", valid_effort),
    ];
    let mut last: Map<String, Value> = checks.iter().filter_map(|(key, ok)| parsed["last"][key].as_str().filter(|s| ok(s)).map(|s| (key.to_string(), json!(s)))).collect();
    if let Some(n) = parsed["last"]["context_tokens"].as_u64().filter(|n| (512..=1_048_576).contains(n)) {
        last.insert("context_tokens".into(), json!(n));
    }
    (folders, last)
}

static RECENT_LOCK: Mutex<()> = Mutex::new(());

fn write_recent(shared: &Shared, list: &[String], last: &Map<String, Value>) {
    let dir = &shared.cfg.registry_dir;
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
    let temporary = dir.join(format!(".recent.{}.tmp", lico_util::random::random_hex(8)));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(lico_util::flags::O_NOFOLLOW)
        .open(&temporary)
        .and_then(|mut out| {
            out.write_all(json!({"folders": list, "last": last}).to_string().as_bytes())?;
            out.sync_all()
        })
        .and_then(|_| std::fs::rename(&temporary, recent_path(shared)));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
}

/// Keep what a session was started with, and its folder first in the list (the list holds ten, each once). The record is
/// replaced atomically with mode 0600.
pub fn remember(shared: &Shared, last: Map<String, Value>) {
    if last.get("cwd").and_then(Value::as_str).is_some_and(|folder| !std::path::Path::new(folder).is_dir()) {
        return; // a conversation that was opened to be read, its folder gone: nothing to offer for a new session
    }
    let _one = RECENT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = stored(shared).0;
    if let Some(folder) = last.get("cwd").and_then(Value::as_str) {
        list.retain(|f| f != folder);
        list.insert(0, folder.to_string());
        list.truncate(RECENT);
    }
    write_recent(shared, &list, &last);
}

/// Record a validated working directory (`check_folder`) at the front of `recent_folders.json` and update `last.cwd`
/// while preserving the other `last` session fields (`kind`, `account`, `mode`, `model`, `effort`).
pub fn remember_cwd(shared: &Shared, cwd: &str) -> Result<String, &'static str> {
    let canon = check_folder(shared, cwd)?;
    let _one = RECENT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut list, mut last) = stored(shared);
    list.retain(|f| f != &canon);
    list.insert(0, canon.clone());
    list.truncate(RECENT);
    last.insert("cwd".to_string(), json!(canon));
    write_recent(shared, &list, &last);
    Ok(canon)
}

/// Rewrite `from` (and its subpaths) to `to` across `recent_folders.json` (`folders` and `last.cwd`), deduplicating while keeping order.
pub fn migrate_recent(shared: &Shared, from: &str, to: &str) -> bool {
    let _one = RECENT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (list, mut last) = stored(shared);
    let mut changed = false;
    let mut next: Vec<String> = Vec::with_capacity(list.len());
    for entry in list {
        let mapped = match crate::host_settings::remap_path(&entry, from, to) {
            Some(m) => {
                changed = true;
                m
            }
            None => entry,
        };
        if !next.contains(&mapped) {
            next.push(mapped);
        }
    }
    next.truncate(RECENT);
    if let Some(mapped) = last.get("cwd").and_then(Value::as_str).and_then(|c| crate::host_settings::remap_path(c, from, to)) {
        last.insert("cwd".to_string(), json!(mapped));
        changed = true;
    }
    if changed {
        write_recent(shared, &next, &last);
    }
    changed
}

// ----------------------------------------------------------------- what the program offers

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Help {
    pub models: Vec<String>,  // the aliases the help text names ('fable', 'opus', 'sonnet')
    pub efforts: Vec<String>, // the levels in the parentheses after `--effort`
    pub issue: Option<&'static str>,
}

/// The options of `--help` as (flag, text) pairs: an option starts at a line with two spaces and a dash and goes on
/// over the more indented lines under it.
fn option_blocks(text: &str) -> Vec<(String, String)> {
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        if indent == 2 && line.trim_start().starts_with('-') {
            let mut words = line.split_whitespace();
            let flag = words.clone().find(|w| w.starts_with("--")).unwrap_or("").trim_end_matches(',').to_string();
            blocks.push((flag, words.by_ref().collect::<Vec<_>>().join(" ")));
            open = true;
        } else if open && indent > 2 {
            if let Some(last) = blocks.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
        } else {
            open = false;
        }
    }
    blocks
}

pub fn parse_help(text: &str) -> Help {
    let blocks = option_blocks(text);
    let body = |flag: &str| blocks.iter().find(|(f, _)| f == flag).map(|(_, b)| b.as_str());
    let efforts: Vec<String> = body("--effort")
        .and_then(|b| b.rsplit_once('(').and_then(|(_, rest)| rest.split_once(')')).map(|(list, _)| list.split(',').map(|w| w.trim().to_string()).collect()))
        .filter(|list: &Vec<String>| list.iter().all(|w| valid_effort(w)))
        .unwrap_or_default();
    let mut models: Vec<String> = Vec::new();
    for (n, part) in body("--model").unwrap_or("").split('\'').enumerate() {
        if n % 2 == 1 && part.len() >= 2 && part.len() <= 20 && part.bytes().all(|b| b.is_ascii_lowercase()) && !models.iter().any(|m| m == part) {
            models.push(part.to_string());
        }
    }
    let issue = if blocks.is_empty() { Some("help_unreadable") } else if efforts.is_empty() && models.is_empty() { Some("help_unrecognised") } else { None };
    Help { models, efforts, issue }
}

fn run_help(shared: &Shared) -> Help {
    let mut command = Command::new(&shared.cfg.claude);
    command.args(&shared.cfg.claude_args).arg("--help").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).env_bare();
    for key in ["PATH", "LANG"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    match command.spawn() {
        Ok(child) => read_help(child, HELP_LIMIT, HELP_GRACE),
        Err(_) => Help { issue: Some("help_unreadable"), ..Help::default() },
    }
}

/// What the child prints, within `limit`; then the reader gets `grace` more to finish, because a wrapper program may
/// leave a process behind that keeps the pipe open (`kill` reaches only the child). What was read by then is parsed.
fn read_help(mut child: Child, limit: Duration, grace: Duration) -> Help {
    let Some(stdout) = child.stdout.take() else { return Help { issue: Some("help_unreadable"), ..Help::default() } };
    let text = Arc::new(Mutex::new(Vec::new()));
    let (done, finished) = mpsc::channel();
    let sink = Arc::clone(&text);
    std::thread::spawn(move || {
        let (mut stdout, mut chunk) = (stdout.take(1 << 20), [0u8; 8192]);
        while let Ok(n @ 1..) = stdout.read(&mut chunk) {
            sink.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&chunk[..n]);
        }
        let _ = done.send(());
    });
    let end = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            Ok(Some(_)) => break,
            _ => {
                let _ = child.kill(); // too slow, or not askable
                let _ = child.wait();
                break;
            }
        }
    }
    let _ = finished.recv_timeout(grace);
    let read = std::mem::take(&mut *text.lock().unwrap_or_else(|e| e.into_inner()));
    parse_help(&String::from_utf8_lossy(&read))
}

/// The file the program is, for its modification time: the configured path, or the first match on PATH.
fn program_stamp(program: &Path) -> Option<SystemTime> {
    let found = if program.components().count() > 1 {
        Some(program.to_path_buf())
    } else {
        std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(program)).find(|p| p.is_file()))
    };
    found.and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok())
}

/// Ask the installed program once (no account, no network, three seconds at most), and again when it was replaced.
pub fn claude_help(shared: &Shared) -> Help {
    static CACHE: Mutex<Option<(SystemTime, Help)>> = Mutex::new(None);
    let stamp = program_stamp(&shared.cfg.claude);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let (Some(stamp), Some((seen, help))) = (stamp, cache.as_ref()) {
        if *seen == stamp {
            return help.clone();
        }
    }
    let help = run_help(shared);
    *cache = stamp.filter(|_| help.issue.is_none()).map(|s| (s, help.clone()));
    help
}

/// Whether a folder can be used now: it is there, and it answers (one of the network may not, `M31-P07w`).
fn there(folder: &str) -> bool {
    lico_reach::is_dir(Path::new(folder), lico_reach::PATIENCE) == Some(true)
}

/// The models of Codex, as a live session of it or the program itself last said them.
fn codex_models(shared: &Shared) -> Vec<lico_offered::Model> {
    crate::offered_probe::models("codex", &shared.cfg.codex, &shared.cfg.codex_args)
}

/// `session.options`: what the new-session screen offers, and what the last session was started with. Folders that are
/// no longer directories are left out of both.
pub fn options(shared: &Shared) -> Reply {
    // both programs are asked at once: the first time each is started for it, and the window waits
    let (codex, claude) = std::thread::scope(|both| {
        let codex = both.spawn(|| codex_models(shared));
        let claude = crate::offered_probe::models("claude", &shared.cfg.claude, &shared.cfg.claude_args);
        (codex.join().unwrap_or_default(), claude)
    });
    let mut help = claude_help(shared);
    for model in claude {
        if model.id != lico_offered::DEFAULT && !help.models.contains(&model.id) {
            help.models.push(model.id); // the help names three aliases; the program lists more (Haiku)
        }
    }
    let (folders, mut last) = stored(shared);
    let recent: Vec<String> = folders.into_iter().filter(|f| there(f)).collect();
    if last.get("cwd").and_then(Value::as_str).map_or(false, |f| !there(f)) {
        last.remove("cwd");
    }
    Ok(obj(json!({"models": help.models, "efforts": help.efforts, "issue": help.issue, "recent": recent, "last": last,
        "codex": {"models": codex.iter().map(|m| &m.id).collect::<Vec<_>>(), "efforts": lico_offered::union(&codex)}})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::valid_name;

    /// The part of `claude --help` of Claude Code 2.1.310 that names the two options (wrapped as the program wraps it).
    const HELP: &str = "Usage: claude [options] [command] [prompt]\n\nOptions:\n  --effort <level>                      Effort level for the current session\n                                        (low, medium, high, xhigh, max)\n  --environment <environment_id>        Create a new cloud session that runs on\n                                        the given self-hosted environment\n  --fallback-model <model>              Enable automatic fallback to specified\n                                        model(s) when the default model is\n  --model <model>                       Model for the current session. Provide\n                                        an alias for the latest model (e.g.\n                                        'fable', 'opus', or 'sonnet') or a\n                                        model's full name.\n  -v, --version                         Output the version number\n";

    /// The table of what a name, a folder path, an input text and an account label may hold, that the protocol rule (`tests/stage/src/protocol.rs`) is tested against as well.
    #[test]
    fn the_name_folder_and_text_rules_agree_with_the_shared_table() {
        let table: Value = serde_json::from_str(include_str!("../../../../tests/fixtures/text_rules.json")).unwrap();
        let entries = |rule: &str, kind: &str| -> Vec<(String, String)> {
            table[rule][kind].as_array().unwrap().iter().map(|e| {
                let text = e["text"].as_str().map(str::to_string).unwrap_or_else(|| e["unit"].as_str().unwrap().repeat(e["times"].as_u64().unwrap() as usize));
                (text, e["why"].as_str().unwrap().to_string())
            }).collect()
        };
        let rules: [(&str, fn(&str) -> bool); 4] = [
            ("name", valid_name),
            ("folder", valid_path_shape),
            ("text", |text| crate::wire::valid_text(&Value::String(text.to_string()))),
            ("label", |text| crate::wire::valid_label(&Value::String(text.to_string()))),
        ];
        for (rule, accepts) in rules {
            let wrong = |kind: &str, want: bool| entries(rule, kind).into_iter().filter(|(text, _)| accepts(text) != want).map(|(_, why)| why).collect::<Vec<_>>();
            assert_eq!(wrong("valid", true), Vec::<String>::new(), "{rule}: refused, but valid in the table");
            assert_eq!(wrong("invalid", false), Vec::<String>::new(), "{rule}: accepted, but invalid in the table");
        }
    }

    #[test]
    fn a_stored_record_gives_back_only_fields_of_the_right_shape() {
        let text = |last: Value| json!({"folders": ["/a", "relative/ok-as-a-list-entry?", 7, "/b\0c"], "last": last}).to_string();
        let good = json!({"kind": "claude", "account": "acc-1", "mode": "default", "cwd": "/work/p", "model": "opus", "effort": "high"});
        assert_eq!(parse_record(&text(good.clone())).1, obj(good.clone()));
        assert_eq!(parse_record(&text(good)).0, ["/a"]);          // a list entry is a full path like `cwd` (a relative one would be read from the host's own folder)
        let bad = json!({"kind": "synthetic", "account": "", "mode": "ask", "cwd": "work", "model": "-x", "effort": "High"});
        assert_eq!(parse_record(&text(bad)).1, Map::new());
        assert_eq!(parse_record(&text(json!({"kind": 1, "model": ["opus"], "effort": null}))).1, Map::new());
        assert_eq!(parse_record("not json"), (Vec::new(), Map::new()));
        for kind in ["claude", "codex", "local", "agy"] {
            assert_eq!(parse_record(&json!({"last": {"kind": kind}}).to_string()).1, obj(json!({"kind": kind})), "{kind}");
        }
        assert_eq!(parse_record(&json!({"last": {"kind": "Agy"}}).to_string()).1, Map::new());
        assert_eq!(parse_record(&json!({"folders": (0..30).map(|n| format!("/f{n}")).collect::<Vec<_>>()}).to_string()).0.len(), RECENT);
    }

    #[test]
    fn what_the_last_session_chose_is_kept_and_what_it_left_out_is_not() {
        let chosen = Settings { cwd: None, name: Some("n".into()), model: Some("opus".into()), effort: None, ..Settings::default() };
        assert_eq!(last_of("codex", None, "auto", &chosen), obj(json!({"kind": "codex", "mode": "auto", "model": "opus"})));
        let all = Settings { cwd: Some("/w".into()), name: None, model: Some("sonnet".into()), effort: Some("low".into()), ..Settings::default() };
        assert_eq!(last_of("claude", Some("a1"), "default", &all), obj(json!({"kind": "claude", "mode": "default", "account": "a1", "cwd": "/w", "model": "sonnet", "effort": "low"})));
    }

    #[test]
    fn the_help_text_gives_the_levels_and_the_aliases_and_nothing_else() {
        let help = parse_help(HELP);
        assert_eq!(help.efforts, ["low", "medium", "high", "xhigh", "max"]);
        assert_eq!(help.models, ["fable", "opus", "sonnet"]);
        assert_eq!(help.issue, None);
    }

    #[test]
    fn a_wrapper_that_leaves_a_process_holding_the_pipe_does_not_hold_the_help_reader() {
        let dir = std::env::temp_dir().join(format!("lico-help-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (script, left) = (dir.join("wrapper.sh"), dir.join("left.pid"));
        std::fs::write(&script, format!("cat <<'END'\n{HELP}END\nsleep 30 &\necho $! > {}\n", left.display())).unwrap();
        let child = Command::new("sh").arg(&script).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let started = Instant::now();
        let help = read_help(child, HELP_LIMIT, HELP_GRACE);
        let took = started.elapsed();
        let _ = Command::new("kill").arg(std::fs::read_to_string(&left).unwrap().trim()).status();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(took < HELP_LIMIT + Duration::from_secs(2), "{took:?}");
        assert_eq!((help.efforts.len(), help.models.len(), help.issue), (5, 3, None));
    }

    #[test]
    fn a_help_text_without_the_entries_offers_nothing_and_says_why() {
        assert_eq!(parse_help("").issue, Some("help_unreadable"));
        let none = parse_help("Usage: tool\n\nOptions:\n  -v, --version   Output the version number\n");
        assert!(none.models.is_empty() && none.efforts.is_empty());
        assert_eq!(none.issue, Some("help_unrecognised"));
    }

    #[test]
    fn only_the_scratch_workspace_of_a_real_session_id_is_ever_removed() {
        let base = std::env::temp_dir().join(format!("lico-folders-unit-{}", std::process::id()));
        let (root, outside) = (base.join("workspaces"), base.join("outside"));
        let file = |dir: &Path| {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("keep.txt"), "x").unwrap();
        };
        let id = "s0123456789abcdef";
        file(&root.join(id));
        file(&outside);
        remove_scratch_in(&root, id, false); // a session with a chosen folder has no scratch workspace to remove
        assert!(root.join(id).join("keep.txt").exists());
        remove_scratch_in(&root, "../outside", true); // not a session id: never joined to the root
        remove_scratch_in(&root, "s0123456789abcdef/../../outside", true);
        remove_scratch_in(&root, "", true);
        assert!(outside.join("keep.txt").exists());
        remove_scratch_in(&root, id, true);
        assert!(!root.join(id).exists());
        lico_os::unix::fs::symlink(&outside, root.join(id)).unwrap(); // a link in its place is not followed
        remove_scratch_in(&root, id, true);
        assert!(outside.join("keep.txt").exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}

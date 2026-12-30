//! `M29-P19`: the folder a tab belongs to. The window shows the tabs of one folder at a time (the folder of its left side), so the host says of every session, of every folder it lists and of
//! every terminal and browser tab which folder that is, in one word, the `workspace`: nothing for a session in no folder, the root of the project for a folder of this machine (the nearest
//! folder at or above it that holds `.git`, else the folder itself: what the board calls a project), and `HOST:` for every folder of another machine (its folders are not looked at: a session is given a folder there as it was written, the left side lists it as that machine resolved it). A terminal
//! or a browser tab has no folder of its own to tell it by (a shell is started wherever the person says, a page is in no folder), so the one that opens it says where it stood, and the host
//! remembers that beside the tab (`Tagged`); the terminals and the browser themselves know nothing of it.

use crate::core::Shared;
use lico_driver::{Opaque, Ops};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

/// The longest word taken: a path of the longest length and the name of a machine before it.
const MAX_WORD: usize = 4096 + 130;
/// The roots remembered: a folder is looked at once, and again each time the person lists it.
const MAX_ROOTS: usize = 4096;

static ROOTS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
/// The folders of the network that are looked at now, on a thread of their own.
static LOOKING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn trimmed(dir: &str) -> &str {
    let cut = dir.trim_end_matches('/');
    if cut.is_empty() && lico_os::rooted(dir) { "/" } else { cut }
}

/// The root of the project `dir` is in, read from the disk: the nearest folder at or above the real path of `dir` that holds `.git`, else that real path; a folder that is not there is itself.
fn root_on_disk(dir: &str) -> String {
    let Ok(real) = lico_os::real_path(dir) else { return trimmed(dir).to_string() };
    let found = real.ancestors().find(|at| at.join(".git").exists()).unwrap_or(&real);
    found.to_str().map_or_else(|| trimmed(dir).to_string(), str::to_string)
}

fn known(dir: &str) -> Option<String> {
    ROOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|roots| roots.get(dir).cloned())
}

/// Looks at the folder and remembers what was found. The table is not held while the disk is read: a folder that does not answer keeps nobody else waiting (`M31-P07w`).
fn look(dir: &str, read: &dyn Fn(&str) -> String) -> String {
    let found = read(dir);
    let mut roots = ROOTS.lock().unwrap_or_else(|e| e.into_inner());
    let roots = roots.get_or_insert_with(HashMap::new);
    if roots.len() >= MAX_ROOTS {
        roots.clear();
    }
    roots.insert(dir.to_string(), found.clone());
    found
}

/// Looks at a folder of the network on a thread of its own, one thread for a folder; what it finds is said from the next status on. One that does not answer is asked again by a later status.
fn look_apart(dir: &str) {
    if !LOOKING.lock().unwrap_or_else(|e| e.into_inner()).insert(dir.to_string()) {
        return;
    }
    let owned = dir.to_string();
    let started = std::thread::Builder::new().name("lico-folder".into()).spawn(move || {
        if lico_reach::answers(Path::new(&owned), lico_reach::PATIENCE) {
            look(&owned, &root_on_disk);
        }
        LOOKING.lock().unwrap_or_else(|e| e.into_inner()).remove(&owned);
    });
    if started.is_err() {
        LOOKING.lock().unwrap_or_else(|e| e.into_inner()).remove(dir);
    }
}

/// The root of `dir`: what is remembered, else what the disk says. A status line asks with its session held, so a folder of the network is itself until a look at it has come back.
fn root(dir: &str) -> String {
    if let Some(found) = known(dir) {
        return found;
    }
    if lico_reach::far(Path::new(dir)) {
        look_apart(dir);
        return trimmed(dir).to_string();
    }
    look(dir, &root_on_disk)
}

fn word(ssh_host: Option<&str>, dir: &str, again: bool) -> String {
    match (ssh_host.filter(|h| !h.is_empty()), dir) {
        (_, "") => String::new(),
        (Some(host), _) => format!("{host}:"),
        (None, dir) if again => look(dir, &root_on_disk), // the folder was listed a moment ago: it answers
        (None, dir) => root(dir),
    }
}

/// The workspace of `dir` on `ssh_host` (none: this machine), from what is remembered of the folder.
pub(crate) fn of(ssh_host: Option<&str>, dir: &str) -> String {
    word(ssh_host, dir, false)
}

/// The workspace of a session: of the repository its worktree was made from, else of its folder.
pub(crate) fn of_session(shared: &Shared, session: &str) -> Option<String> {
    let found = crate::core::find(shared, session)?;
    let dir = {
        let s = found.lock().unwrap();
        s.settings.worktree_repo.clone().or_else(|| s.settings.cwd.clone()).unwrap_or_default()
    };
    Some(of(crate::file_place::works_on(shared, session).as_deref(), &dir))
}

/// The status line of a session says its workspace last, when the line has its folder and its machine.
pub(crate) fn annotate(entry: &mut Value) {
    let dir = entry["worktree"]["repo"].as_str().or_else(|| entry["cwd"].as_str()).unwrap_or("");
    let said = of(entry["ssh_host"].as_str(), dir);
    entry["workspace"] = json!(said);
}

/// The answer of `folder.list` (of this machine or of `ssh_host`, over the socket and over HTTP alike) says the workspace of the folder it listed; the folder is looked at again, so a
/// repository made since is seen when the person goes there.
pub(crate) fn folder_list(shared: &Shared, ssh_host: Option<&str>, cwd: &str, show_hidden: bool) -> Result<Map<String, Value>, &'static str> {
    let listed = match ssh_host {
        Some(host) => crate::ssh_port::folder_list(shared, host, cwd, show_hidden, &crate::ssh_port::RemoteHostPort),
        None => crate::fsview::folder_list(shared, cwd, show_hidden),
    };
    told(listed, ssh_host)
}

fn told(reply: Result<Map<String, Value>, &'static str>, ssh_host: Option<&str>) -> Result<Map<String, Value>, &'static str> {
    let mut reply = reply?;
    if let Some(said) = reply.get("cwd").and_then(Value::as_str).map(|dir| word(ssh_host, dir, true)) {
        reply.insert("workspace".into(), json!(said));
    }
    Ok(reply)
}

fn takes(op: &str) -> bool {
    matches!(op, "terminal.open" | "browser.open" | "browser.reopen")
}

fn valid_word(value: &Value) -> bool {
    matches!(value, Value::String(s) if s.len() <= MAX_WORD && !s.chars().any(lico_util::shape::refused_char))
}

fn without(request: &Map<String, Value>) -> Map<String, Value> {
    request.iter().filter(|(key, _)| key.as_str() != "workspace").map(|(key, value)| (key.clone(), value.clone())).collect()
}

/// The operations of the terminals, or of the browser, with the workspace of each tab kept beside them: an open may say `workspace`, and every line of a tab in an answer says it.
pub(crate) struct Tagged {
    inner: Arc<dyn Ops>,
    kept: Mutex<HashMap<String, String>>,
}

static TAGGED: Mutex<Vec<Weak<Tagged>>> = Mutex::new(Vec::new());

impl Tagged {
    pub(crate) fn around(inner: Arc<dyn Ops>) -> Arc<Tagged> {
        let tagged = Arc::new(Tagged { inner, kept: Mutex::new(HashMap::new()) });
        let mut reg = TAGGED.lock().unwrap_or_else(|e| e.into_inner());
        reg.retain(|w| w.strong_count() > 0);
        reg.push(Arc::downgrade(&tagged));
        tagged
    }
}

/// Rebind all live terminal/browser tab workspace tags from `old_ws` to `new_ws` and invalidate cached roots for both.
pub(crate) fn rebind_workspace(old_ws: &str, new_ws: &str) -> usize {
    let old_t = trimmed(old_ws);
    let new_t = trimmed(new_ws);
    if old_t.is_empty() || new_t.is_empty() || old_t == new_t {
        return 0;
    }
    if let Some(roots) = ROOTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        roots.retain(|k, v| {
            crate::host_settings::remap_path(k, old_t, new_t).is_none()
                && crate::host_settings::remap_path(v, old_t, new_t).is_none()
                && k != new_t
        });
    }
    let live: Vec<Arc<Tagged>> = {
        let mut reg = TAGGED.lock().unwrap_or_else(|e| e.into_inner());
        reg.retain(|w| w.strong_count() > 0);
        reg.iter().filter_map(Weak::upgrade).collect()
    };
    let mut updated = 0usize;
    for tagged in live {
        let mut kept = tagged.kept.lock().unwrap_or_else(|e| e.into_inner());
        for ws in kept.values_mut() {
            if let Some(mapped) = crate::host_settings::remap_path(ws, old_t, new_t) {
                *ws = mapped;
                updated += 1;
            }
        }
    }
    updated
}

fn tag(row: &mut Value, kept: &HashMap<String, String>) {
    if let Some(said) = row.get("tab").and_then(Value::as_str).map(|id| kept.get(id).cloned().unwrap_or_default()) {
        row["workspace"] = json!(said);
    }
}

fn terminal_workspace(request: &Map<String, Value>, reply: &Map<String, Value>) -> String {
    let asked = request.get("workspace").and_then(Value::as_str).unwrap_or("");
    let has_place = request.get("cwd").and_then(Value::as_str).is_some_and(|c| !c.is_empty())
        || request.get("ssh_host").and_then(Value::as_str).is_some_and(|h| !h.is_empty());
    let ssh = reply.get("ssh_host").or_else(|| request.get("ssh_host")).and_then(Value::as_str);
    if let Some(dir) = reply.get("cwd").and_then(Value::as_str).filter(|d| !d.is_empty()) {
        if has_place || asked.is_empty() {
            return of(ssh, dir);
        }
    }
    asked.to_string()
}

impl Ops for Tagged {
    fn names(&self) -> &'static [&'static str] {
        self.inner.names()
    }
    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool {
        match request.get("workspace") {
            None => self.inner.valid(op, request),
            Some(said) => takes(op) && valid_word(said) && self.inner.valid(op, &without(request)),
        }
    }
    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        if takes(op) {
            // the table is held while the tab is made, so a listing never shows the new tab without its workspace
            let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
            let mut reply = self.inner.call(shared, op, &without(request))?;
            let said = if op == "terminal.open" {
                terminal_workspace(request, &reply)
            } else {
                request.get("workspace").and_then(Value::as_str).unwrap_or("").to_string()
            };
            if let Some(id) = reply.get("tab").and_then(Value::as_str) {
                kept.insert(id.to_string(), said.clone());
                reply.insert("workspace".into(), json!(said));
            }
            return Ok(reply);
        }
        let mut reply = self.inner.call(shared, op, request)?;
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(row) = reply.get_mut("tab").filter(|row| row.is_object()) {
            tag(row, &kept);
        }
        // the browser lists its `tabs`, the terminals list `terminals`
        if let Some(Value::Array(rows)) = ["tabs", "terminals"].iter().find(|key| reply.contains_key(**key)).and_then(|key| reply.get_mut(*key)) {
            rows.iter_mut().for_each(|row| tag(row, &kept));
            if op.ends_with(".list") {
                let listed: Vec<&str> = rows.iter().filter_map(|row| row["tab"].as_str()).collect();
                kept.retain(|id, _| listed.contains(&id.as_str())); // a tab that is gone is forgotten
            }
        }
        Ok(reply)
    }
    fn stop(&self) {
        self.inner.stop()
    }
    fn hand_over(&self, until: std::time::Instant) -> Option<(Value, Vec<i32>)> {
        let (said, open) = self.inner.hand_over(until)?;
        Some((json!({"tabs": said, "workspaces": *self.kept.lock().unwrap_or_else(|e| e.into_inner())}), open))
    }
    fn take_over(&self, said: &Value) {
        self.inner.take_over(&said["tabs"]);
        *self.kept.lock().unwrap_or_else(|e| e.into_inner()) = serde_json::from_value(said["workspaces"].clone()).unwrap_or_default();
    }
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/workspace_tests.rs"]
mod tests;

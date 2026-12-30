//! The project of a board (M27-P01): the folder a session works in, taken up to the repository root when there is one, with an id made once. The record is `<state>/projects.json` (owner-only,
//! replaced atomically, like `bots.json`). A project that is moved keeps its id and its board, and the folder it leaves is kept in `former` (newest first, at most `MAX_FORMER`, none twice, never the folder
//! it is in). Lico reads a folder's name and whether `.git` is there; it writes nothing in the folder. A file that cannot be read is an error and is never written over.

use super::Error;
use serde_json::{json, Value};
use std::io::Write;
use lico_os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const ID_LEN: usize = 12;
pub const MAX_FORMER: usize = 8;
pub const MAX_PROJECTS: usize = 1024;
const FILE: &str = "projects.json";

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub id: String,
    pub dir: String,
    pub former: Vec<String>,
    pub created_at: i64,
}

impl Project {
    pub fn json(&self, dir_missing: bool) -> Value {
        json!({"project": self.id, "dir": self.dir, "former": self.former, "created_at": self.created_at, "dir_missing": dir_missing})
    }
}

pub fn valid_id(id: &str) -> bool {
    id.len() == ID_LEN && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The folder a session's work belongs to: the nearest folder at or above `dir` that holds `.git` (a folder or a file, as a worktree has), else `dir` itself; both as the real path.
pub fn root_of(dir: &Path) -> Result<PathBuf, Error> {
    if !lico_reach::answers(dir, lico_reach::PATIENCE) {
        return Err(Error::Refused(lico_reach::SILENT));
    }
    let real = lico_os::real_path(dir).map_err(|_| Error::Refused("dir_missing"))?;
    if !real.is_dir() {
        return Err(Error::Refused("not_a_dir"));
    }
    let mut at: &Path = &real;
    loop {
        if at.join(".git").exists() {
            return Ok(at.to_path_buf());
        }
        match at.parent() {
            Some(up) => at = up,
            None => return Ok(real),
        }
    }
}

pub fn load(state: &Path) -> Result<Vec<Project>, Error> {
    let path = state.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::Failed(format!("{FILE}: {e}"))),
    };
    let value: Value = serde_json::from_str(&text).map_err(|e| Error::Damaged(format!("{FILE}: {e}")))?;
    let list = value.get("projects").and_then(Value::as_array).ok_or_else(|| Error::Damaged(format!("{FILE}: no list")))?;
    let mut out: Vec<Project> = Vec::new();
    for p in list {
        let id = p.get("project").and_then(Value::as_str).unwrap_or("");
        let dir = p.get("dir").and_then(Value::as_str).unwrap_or("");
        if !valid_id(id) || dir.is_empty() || out.iter().any(|q| q.id == id) {
            return Err(Error::Damaged(format!("{FILE}: a record breaks a rule")));
        }
        let former: Vec<String> = p.get("former").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        out.push(Project { id: id.to_string(), dir: dir.to_string(), former, created_at: p.get("created_at").and_then(Value::as_i64).unwrap_or(0) });
    }
    Ok(out)
}

fn save(state: &Path, projects: &[Project]) -> Result<(), Error> {
    std::fs::create_dir_all(state)?;
    let path = state.join(FILE);
    let temporary = state.join(format!("{FILE}.tmp"));
    let list: Vec<Value> = projects.iter().map(|p| json!({"project": p.id, "dir": p.dir, "former": p.former, "created_at": p.created_at})).collect();
    let mut out = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary)?;
    out.write_all(serde_json::to_string_pretty(&json!({"projects": list})).unwrap_or_default().as_bytes())?;
    out.sync_all()?;
    std::fs::rename(&temporary, &path)?;
    Ok(())
}

fn edit<T>(state: &Path, change: impl FnOnce(&mut Vec<Project>) -> Result<(bool, T), Error>) -> Result<T, Error> {
    let _one = LOCK.lock().unwrap();
    let mut projects = load(state)?;
    let (changed, out) = change(&mut projects)?;
    if changed {
        save(state, &projects)?;
    }
    Ok(out)
}

pub fn get(state: &Path, id: &str) -> Result<Project, Error> {
    load(state)?.into_iter().find(|p| p.id == id).ok_or(Error::NotFound)
}

/// A new project id: `ID_LEN` lowercase hexadecimal characters from the system's random source (this module names nothing of the host, so that the tools can use the board without joining its cycle).
fn random_id() -> String {
    #[cfg(not(windows))]
    use std::io::Read;
    let mut buf = vec![0u8; ID_LEN / 2];
    #[cfg(windows)]
    lico_os::sys::random(&mut buf);
    #[cfg(not(windows))]
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).expect("urandom");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// The project of the folder `dir` (its root by `root_of`), made when there is none. A folder that was the project's before a move finds that project too.
pub fn for_folder(state: &Path, dir: &Path) -> Result<Project, Error> {
    let root = root_of(dir)?.to_string_lossy().to_string();
    edit(state, |all| {
        if let Some(p) = all.iter().find(|p| p.dir == root).or_else(|| all.iter().find(|p| p.former.contains(&root))) {
            return Ok((false, p.clone()));
        }
        if all.len() >= MAX_PROJECTS {
            return Err(Error::Refused("too_many_projects"));
        }
        let p = Project { id: random_id(), dir: root, former: Vec::new(), created_at: super::now_ms() };
        all.push(p.clone());
        Ok((true, p))
    })
}

/// Say where the folder of project `id` is now: the board and the id stay, the folder it leaves goes to `former`. Refused when the new folder is already another project's, or is not a folder.
/// Moving to the folder it is in changes nothing (`Ok(None)`); otherwise the project as it is now.
pub fn move_to(state: &Path, id: &str, new_dir: &Path) -> Result<Option<Project>, Error> {
    if !lico_reach::answers(new_dir, lico_reach::PATIENCE) {
        return Err(Error::Refused(lico_reach::SILENT));
    }
    let root = lico_os::real_path(new_dir).map_err(|_| Error::Refused("dir_missing"))?;
    if !root.is_dir() {
        return Err(Error::Refused("not_a_dir"));
    }
    let root = root.to_string_lossy().to_string();
    edit(state, |all| {
        if !all.iter().any(|p| p.id == id) {
            return Err(Error::NotFound);
        }
        if all.iter().any(|p| p.id != id && (p.dir == root || p.former.contains(&root))) {
            return Err(Error::Refused("project_exists"));
        }
        let me = all.iter_mut().find(|p| p.id == id).ok_or(Error::NotFound)?;
        if me.dir == root {
            return Ok((false, None));
        }
        let left = std::mem::replace(&mut me.dir, root.clone());
        me.former.retain(|f| *f != left && *f != root);
        me.former.insert(0, left);
        me.former.truncate(MAX_FORMER);
        Ok((true, Some(me.clone())))
    })
}

/// Take the project out of the record (the data of its board is `Boards::purge`'s to remove, after this).
pub fn remove(state: &Path, id: &str) -> Result<Project, Error> {
    edit(state, |all| {
        let at = all.iter().position(|p| p.id == id).ok_or(Error::NotFound)?;
        Ok((true, all.remove(at)))
    })
}

/// Read-only lookup of a project by folder path (never creates a project). Checks both the exact path (trimmed)
/// and, when the path still exists on disk, its git root (`root_of`), matching `dir` first and then `former`.
pub fn find_for_dir(state: &Path, dir: &str) -> Result<Option<Project>, Error> {
    let projects = load(state)?;
    let trimmed = dir.trim_end_matches('/');
    let norm = if trimmed.is_empty() && dir.starts_with('/') { "/".to_string() } else { trimmed.to_string() };
    let mut candidates = vec![norm];
    if let Ok(root) = root_of(Path::new(dir)) {
        let root_s = root.to_string_lossy().to_string();
        if !candidates.contains(&root_s) {
            candidates.insert(0, root_s);
        }
    }
    for cand in &candidates {
        if let Some(p) = projects.iter().find(|p| p.dir == *cand) {
            return Ok(Some(p.clone()));
        }
    }
    for cand in &candidates {
        if let Some(p) = projects.iter().find(|p| p.former.contains(cand)) {
            return Ok(Some(p.clone()));
        }
    }
    Ok(None)
}

/// Pre-flight check before moving project `id` (or checking whether `new_root` is free of another project).
/// Returns `Ok(true)` if `id` would move, `Ok(false)` if `id` is already at `new_root` or `id` is `None`.
pub fn check_move_target(state: &Path, id: Option<&str>, new_root: &str) -> Result<bool, Error> {
    let projects = load(state)?;
    if projects.iter().any(|p| Some(p.id.as_str()) != id && (p.dir == new_root || p.former.contains(&new_root.to_string()))) {
        return Err(Error::Refused("project_exists"));
    }
    match id {
        Some(pid) => {
            let me = projects.iter().find(|p| p.id == pid).ok_or(Error::NotFound)?;
            Ok(me.dir != new_root)
        }
        None => Ok(false),
    }
}

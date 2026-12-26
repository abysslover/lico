//! The two roles of agy's Orchestrator, as the host ties them to a session (`M31-P07`): the planner and the executor.
//!
//! The program has no option of its protocol for them (every id that was tried is answered `Unknown config option`); it reads them from the settings file of the home it
//! runs in. A choice is therefore a change of that file: the one under the home of the session's account, else under the person's own home, where a session with no account
//! runs. The file is the only record of the choice: every other key of it is kept, a file that is not the settings of the program is not written over, and what the person
//! sets with the program's own `/model` is what the host shows next. The pure part (what the text says, what a role may be, the text with a role changed) is
//! `lico_offered::roles`.
//!
//! What is not known, and so is said nowhere: whether a program that is running takes a change of the file, or only the next one that starts.

use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::core::{check_generation, find, Shared};
use crate::session::{Session, State};
use lico_offered::roles;

static OWN_HOME: OnceLock<PathBuf> = OnceLock::new();
/// One change of a settings file at a time: a second one reads what the first wrote.
static CHANGING: Mutex<()> = Mutex::new(());

/// Said once by the host at its start: the person's own home. A host that was not told (a unit test) has no settings file for a session with no account.
pub fn own_home(home: PathBuf) {
    let _ = OWN_HOME.set(home);
}

/// The settings file of the home the program of the session runs in; None for a session that is not of agy, an account that is gone, or a home that is not known.
fn file(shared: &Shared, found: &Arc<Mutex<Session>>) -> Option<PathBuf> {
    let (provider, account) = {
        let s = found.lock().unwrap();
        (s.provider, s.account.clone())
    };
    if provider != "agy" {
        return None;
    }
    let home = match account {
        Some(id) => crate::accounts::of(shared).lock().unwrap().homes(&id)?.home,
        None => OWN_HOME.get()?.clone(),
    };
    Some(home.join(roles::FILE))
}

/// The text of the settings file; empty for a file that is not there yet. A thing that is not a file, or one too large to be the settings, is not read.
fn text(path: &Path) -> Result<String, &'static str> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Ok(meta) if meta.is_file() && meta.len() <= roles::MAX_FILE => std::fs::read_to_string(path).map_err(|_| "option_unavailable"),
        _ => Err("option_unavailable"),
    }
}

/// What `session.choices` says of the roles of an agy session: what the settings name now (null: the role's own default) and what a role may be set to.
pub fn listed(shared: &Shared, found: &Arc<Mutex<Session>>) -> Option<Value> {
    let path = file(shared, found)?;
    let (planner, executor) = roles::read(&text(&path).unwrap_or_default());
    let values = roles::values(&found.lock().unwrap().offered.models);
    Some(json!({"planner": planner, "executor": executor, "values": values}))
}

/// The whole text in the place of the file, at once (a reader sees the old text or the new one), readable by its owner only, as the program keeps it.
fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()); // a settings file that is a link stays a link
    let dir = target.parent().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!(".settings.lico-{}", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&part)?;
    let done = file.write_all(text.as_bytes()).and_then(|()| file.sync_all()).and_then(|()| std::fs::rename(&part, &target));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// A choice of the roles of a session (`session.choose` with `planner` and/or `executor`): `default` gives a role back to the program, any other value is one of `listed`.
/// A role is never changed under a running turn: what is chosen while one runs, or while an approval waits, is written when the turn ends (`choices::turn_over`).
pub fn set(shared: &Shared, session: &str, generation: i64, planner: Option<&str>, executor: Option<&str>) -> Result<(), &'static str> {
    let found = find(shared, session).ok_or("unknown_session")?;
    {
        let s = found.lock().unwrap();
        check_generation(&s, Some(generation))?;
        match (s.provider, s.state) {
            ("agy", State::Running) => {}
            ("agy", State::Exited) => return Err("session_exited"),
            ("agy", _) => return Err("session_disconnected"),
            _ => return Err("option_unavailable"),
        }
        roles::check(&s.offered.models, planner)?;
        roles::check(&s.offered.models, executor)?;
    }
    if super::choices::in_turn(&found.lock().unwrap()) {
        let path = file(shared, &found).ok_or("option_unavailable")?;
        let now = roles::read(&text(&path)?);
        let own = |now: Option<String>| now.unwrap_or_else(|| "default".into());
        let (now_planner, now_executor) = (own(now.0), own(now.1));
        let mut s = found.lock().unwrap();
        if let Some(value) = planner {
            s.choice.planner = lico_offered::unless_now(value.to_string(), Some(&now_planner));
        }
        if let Some(value) = executor {
            s.choice.executor = lico_offered::unless_now(value.to_string(), Some(&now_executor));
        }
        return Ok(());
    }
    write_both(shared, &found, planner, executor)
}

/// The change of the file, and the line of it in the transcript.
pub(super) fn write_both(shared: &Shared, found: &Arc<Mutex<Session>>, planner: Option<&str>, executor: Option<&str>) -> Result<(), &'static str> {
    let path = file(shared, found).ok_or("option_unavailable")?;
    {
        let _one = CHANGING.lock().unwrap();
        let merged = roles::merged(&text(&path)?, planner, executor)?;
        write(&path, &merged).map_err(|_| "option_unavailable")?;
    }
    let mut s = found.lock().unwrap();
    for (name, role) in [("planner", planner), ("executor", executor)] {
        if let Some(value) = role {
            s.append(format!("[{name}: {value}]").into_bytes());
        }
    }
    Ok(())
}

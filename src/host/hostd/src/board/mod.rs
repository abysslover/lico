//! The decision board of a project (M27-P01): the shared store that the sessions of one project stand on.
//!
//! One database for each project, `<state>/boards/<project id>/board.sqlite`, owner-only (sqlite 3.46 inside the program, so there is no other program to install). The project is a folder
//! (the repository root when there is one) that has an id made once and kept in `<state>/projects.json`; a folder that is moved keeps its id (`project::move_to`), so the board follows it
//! and Lico writes nothing in the folder. Nobody gets free SQL: the verbs of `store` and `search` are the whole of what a caller can do, each write carries the version it read, and `answers`
//! and `events` can never be altered (triggers of the database refuse it). The module names no other module of the host: a leaf like `bots`, so the operations that serve it live elsewhere.
//!
//! Nothing here can make a person's answer: `Board::answer` is for the host's own code that has checked who answers (the window of a later phase, a chat quote checked by the host), and
//! no operation of the protocol calls it in P01.

pub mod db;
pub mod ops;
pub mod project;
pub mod schema;
pub mod search;
pub mod store;

#[cfg(test)]
mod db_tests;
#[cfg(test)]
mod ops_tests;
#[cfg(test)]
mod project_tests;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod store_tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use store::Board;

/// A refusal or a failure, with a code of the protocol.
#[derive(Debug, PartialEq)]
pub enum Error {
    /// The write carried an older version than the row has: the current one is told, so the caller can read and write again.
    Stale { current: i64 },
    NotFound,
    /// A rule of the board said no (`not_open`, `append_only`, `too_long`, `board_full`, ...).
    Refused(&'static str),
    /// The file is not a database or fails its own check: it is never replaced by an empty one (see `db::set_aside`).
    Damaged(String),
    /// The database was made by a newer program (its `user_version`).
    Newer(i64),
    Failed(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Stale { .. } => "stale",
            Error::NotFound => "not_found",
            Error::Refused(code) => code,
            Error::Damaged(_) => "board_damaged",
            Error::Newer(_) => "board_newer",
            Error::Failed(_) => "board_failed",
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        use rusqlite::ErrorCode;
        if let rusqlite::Error::SqliteFailure(f, said) = &e {
            match f.code {
                ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt => return Error::Damaged(e.to_string()),
                ErrorCode::ConstraintViolation if said.as_deref() == Some("append-only") => return Error::Refused("append_only"),
                ErrorCode::ConstraintViolation if said.as_deref() == Some("never-deleted") => return Error::Refused("never_deleted"),
                _ => {}
            }
        }
        Error::Failed(e.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Failed(e.to_string())
    }
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The boards a host has open: one connection for each project, opened at the first use and kept, one writer at a time.
pub struct Boards {
    state: PathBuf,
    open: Mutex<HashMap<String, Arc<Mutex<Board>>>>,
}

impl Boards {
    pub fn new(state: &Path) -> Boards {
        Boards { state: state.to_path_buf(), open: Mutex::new(HashMap::new()) }
    }

    /// `<state>/boards/<id>/board.sqlite`.
    pub fn path(&self, id: &str) -> PathBuf {
        self.state.join("boards").join(id).join("board.sqlite")
    }

    /// Run `f` on the board of the project `id` (a valid id of `project`), opening it if it is not open.
    pub fn with<T>(&self, id: &str, f: impl FnOnce(&mut Board) -> Result<T, Error>) -> Result<T, Error> {
        if !project::valid_id(id) {
            return Err(Error::Refused("bad_project"));
        }
        let board = {
            let mut open = self.open.lock().unwrap();
            if let Some(b) = open.get(id) {
                b.clone()
            } else {
                let b = Arc::new(Mutex::new(Board::open(&self.path(id))?));
                open.insert(id.to_string(), b.clone());
                b
            }
        };
        let mut guard = board.lock().unwrap();
        f(&mut guard)
    }

    /// Let go of the connection of a project (before its folder of data is purged or set aside).
    pub fn forget(&self, id: &str) {
        self.open.lock().unwrap().remove(id);
    }

    /// Delete everything of the project: the connection, the folder of its data and its record. The only way a board is deleted; the caller has asked the person.
    pub fn purge(&self, id: &str) -> Result<(), Error> {
        if !project::valid_id(id) {
            return Err(Error::Refused("bad_project"));
        }
        project::get(&self.state, id)?;
        self.forget(id);
        let folder = self.state.join("boards").join(id);
        if folder.exists() {
            std::fs::remove_dir_all(&folder)?;
        }
        project::remove(&self.state, id)?;
        Ok(())
    }

    /// Put a damaged database aside (kept as `board.sqlite.damaged-<ms>`, with its side files) so that the next use of the board makes a new one. For the person's say-so only; nothing does it by itself.
    pub fn aside(&self, id: &str) -> Result<(), Error> {
        if !project::valid_id(id) {
            return Err(Error::Refused("bad_project"));
        }
        project::get(&self.state, id)?;
        self.forget(id);
        match db::set_aside(&self.path(id), now_ms()) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::NotFound),
            Err(e) => Err(e.into()),
        }
    }

    pub fn state(&self) -> &Path {
        &self.state
    }
}

/// Registers the operations of the board with the host (called once, from the root); nothing is opened until a board is asked for.
pub fn register() {
    crate::driver::register_ops(ops::BoardOps::new());
}

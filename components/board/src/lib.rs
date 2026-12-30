//! The decision board of a project (M27-P01): the shared store that the sessions of one project stand on.
//!
//! One database for each project, `<state>/boards/<project id>/board.sqlite`, owner-only (sqlite 3.46 inside the program, so there is no other program to install). The project is a folder
//! (the repository root when there is one) that has an id made once and kept in `<state>/projects.json`; a folder that is moved keeps its id (`project::move_to`), so the board follows it
//! and Lico writes nothing in the folder. Nobody gets free SQL: the verbs of `store` and `search` are the whole of what a caller can do, each write carries the version it read, and `answers`
//! and `events` can never be altered (triggers of the database refuse it). The module names no other module of the host: a leaf like `bots`, so the operations that serve it live elsewhere.
//!
//! Nothing here lets an agent make a person's answer: `Board::answer` is for the host's own code that has checked who answers (the terminal command of P02, the window of a later phase, a chat
//! quote checked by the host); no tool of an agent calls it. While the person is away the host answers with what the asker recommends, when the person turned that on (`auto`).

pub mod answer;
pub mod auto;
pub mod asked_in_text;
pub mod cards;
pub mod db;
pub mod project;
pub mod revise;
pub mod schema;
pub mod search;
pub mod stats;
pub mod store;
pub mod tabs;
pub mod view;
pub mod decision_tell;
pub mod tools_decision;

/// What a test that works on a board needs (a folder of its own); for whoever tests with the component, never in the production build.
#[cfg(any(test, feature = "testing"))]
pub mod testing;

#[cfg(test)]
#[path = "../../../tests/components/board/unit/answer_tests.rs"]
mod answer_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/auto_tests.rs"]
mod auto_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/cards_tests.rs"]
mod cards_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/db_tests.rs"]
mod db_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/project_tests.rs"]
mod project_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/revise_tests.rs"]
mod revise_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/search_tests.rs"]
mod search_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/stats_tests.rs"]
mod stats_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/store_tests.rs"]
mod store_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/rev_tests.rs"]
mod rev_tests;
#[cfg(test)]
#[path = "../../../tests/components/board/unit/tabs_tests.rs"]
mod tabs_tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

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

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The boards a host has open: one connection for each project, opened at the first use and kept, one writer at a time.
pub struct Boards {
    state: PathBuf,
    open: Mutex<HashMap<String, Arc<Mutex<Board>>>>,
    /// The revision of each board that was asked for: a number that rises whenever a use of the board changed it (M27-P04c). A window that shows a board sends the last one it saw and is answered at once if it is not the
    /// current one, else when the board changes or its wait is over. The first number of a board is made from the time, so a host that was restarted never repeats a number a window may still hold.
    revs: Mutex<HashMap<String, u64>>,
    changed: Condvar,
}

impl Boards {
    pub fn new(state: &Path) -> Boards {
        Boards { state: state.to_path_buf(), open: Mutex::new(HashMap::new()), revs: Mutex::new(HashMap::new()), changed: Condvar::new() }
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
        let before = guard.changes();
        let done = f(&mut guard);
        if guard.changes() != before {
            self.bump(id);
        }
        done
    }

    /// The revision of the board `id` now.
    pub fn rev(&self, id: &str) -> u64 {
        *self.revs.lock().unwrap_or_else(|e| e.into_inner()).entry(id.to_string()).or_insert_with(|| now_ms() as u64 * 1000)
    }

    fn bump(&self, id: &str) {
        *self.revs.lock().unwrap_or_else(|e| e.into_inner()).entry(id.to_string()).or_insert_with(|| now_ms() as u64 * 1000) += 1;
        self.changed.notify_all();
    }

    /// The revision of the board `id` once it is not `seen` any more, or `seen` itself when `hold` is over and nothing changed. A change that is already there answers at once; a board that does not change costs the
    /// waiting thread and nothing else (no timer of the host, no read of the board).
    pub fn wait_change(&self, id: &str, seen: u64, hold: Duration) -> u64 {
        let until = Instant::now() + hold;
        let mut revs = self.revs.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            let now = *revs.entry(id.to_string()).or_insert_with(|| now_ms() as u64 * 1000);
            let left = until.saturating_duration_since(Instant::now());
            if now != seen || left.is_zero() {
                return now;
            }
            revs = self.changed.wait_timeout(revs, left).unwrap_or_else(|e| e.into_inner()).0;
        }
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
        self.bump(id);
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
            Ok(_) => {
                self.bump(id);
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(Error::NotFound),
            Err(e) => Err(e.into()),
        }
    }

    /// Ask SQLite to release cached pages on every open board connection without blocking active writers.
    pub fn shrink_memory(&self) {
        let Ok(open) = self.open.try_lock() else { return };
        for board in open.values() {
            if let Ok(b) = board.try_lock() {
                let _ = b.conn.execute_batch("PRAGMA shrink_memory;");
            }
        }
    }

    pub fn state(&self) -> &Path {
        &self.state
    }
}

fn all() -> &'static Mutex<HashMap<PathBuf, Arc<Boards>>> {
    static ALL: OnceLock<Mutex<HashMap<PathBuf, Arc<Boards>>>> = OnceLock::new();
    ALL.get_or_init(Default::default)
}

/// The boards of one state folder, shared by everything of this process that reads or writes a board (the operations of the socket and the tools of the agents): one open connection for each
/// project, whoever asks. A host has one state folder; the tests have one each.
pub fn boards_for(state: &Path) -> Arc<Boards> {
    all().lock().unwrap_or_else(|e| e.into_inner()).entry(state.to_path_buf()).or_insert_with(|| Arc::new(Boards::new(state))).clone()
}

/// Ask SQLite to release cached pages across all currently open `Boards` sets without blocking or opening anything new.
pub fn shrink_all_memory() {
    let Ok(map) = all().try_lock() else { return };
    for boards in map.values() {
        boards.shrink_memory();
    }
}

/// Let go of every open connection (the host is stopping); what was written is on disk and the next `boards_for` opens again.
pub fn release_all() {
    all().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

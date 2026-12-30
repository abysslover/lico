//! What was said, found at once (M33-P52). One sqlite file keeps every line by its number; the words are found by an FM-index over the same numbers. The index has units that are never changed,
//! small ones for what is new, which are merged into larger ones, and a tail: the lines newer than the last unit, which a search reads as they are. So a line is found from the moment it is written, and
//! no search opens the record of a program. The index never answers: it names lines, and the plain rule of the words (`bot_find::Terms`) judges the saying they are in.
//!
//! The component has no thread of its own. Whoever holds the `Store` writes with `add`, and calls `tend` from a thread of low priority until it says there is nothing to do.

mod aside;
mod db;
mod find;
mod proof;
mod recover;
pub mod report;
mod torn;
mod units;

#[cfg(test)]
#[path = "../../../tests/components/said/unit/anew_tests.rs"]
mod anew_tests;
#[cfg(test)]
#[path = "../../../tests/components/said/unit/recover_tests.rs"]
mod recover_tests;
#[cfg(test)]
#[path = "../../../tests/components/said/unit/report_tests.rs"]
mod report_tests;
#[cfg(test)]
#[path = "../../../tests/components/said/unit/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../../../tests/components/said/unit/torn_history_tests.rs"]
mod torn_history_tests;
#[cfg(test)]
#[path = "../../../tests/components/said/unit/torn_tests.rs"]
mod torn_tests;

pub use find::{Found, Hit};
pub use recover::to_recover;
pub use report::{ReportQuery, TalkItem, TalkReport};
pub use units::{SEALED, TAIL};

use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use units::Unit;

/// A failure, with a word for it. Nothing of what was said is ever in it.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The file is not a database or fails its own check: it is put aside (`put_aside`) and a new one is filled from the records.
    Damaged,
    /// The file was made by a newer program.
    Newer,
    Failed(String),
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        match e.sqlite_error_code() {
            Some(NotADatabase | DatabaseCorrupt) => Error::Damaged,
            code => Error::Failed(format!("sqlite {code:?}")),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Failed(format!("{:?}", e.kind()))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// One line to keep. `saying` counts the sayings of its conversation: the lines of one side in a row have the same number, and a search asks for all its words in one saying.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub seq: i64,
    pub saying: i64,
    pub at: i64,
    pub person: bool,
    /// Another session of agents began the turn. It is the same for every line of a saying.
    pub between: bool,
    pub text: String,
}

/// Who speaks with whom in a saying.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sort {
    /// The person and the agent.
    Main,
    /// Another session of agents sent it, or it answers what one sent.
    Between,
    /// Its conversation is that of a sub-agent, whoever began the turn.
    Sub,
}

/// The sorts a search asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sorts {
    pub main: bool,
    pub between: bool,
    pub sub: bool,
}

impl Sorts {
    pub const ALL: Sorts = Sorts { main: true, between: true, sub: true };

    pub fn has(self, sort: Sort) -> bool {
        match sort {
            Sort::Main => self.main,
            Sort::Between => self.between,
            Sort::Sub => self.sub,
        }
    }
}

impl Default for Sorts {
    fn default() -> Sorts {
        Sorts::ALL
    }
}

/// What a conversation is, as its program and the list of the conversations say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    /// It is the conversation of a sub-agent, and `parent` is the one that started it.
    pub sub: bool,
    pub parent: String,
    pub title: String,
    pub folder: String,
    pub at: i64,
    /// Its record is there no more: what is kept here is all there is of it.
    pub gone: bool,
    /// Another agent began it, not the person: its title is what that one said.
    pub begun: bool,
}

impl About {
    /// From the first seven columns of a row.
    fn of(r: &Row) -> rusqlite::Result<About> {
        Ok(About { sub: r.get(0)?, parent: r.get(1)?, title: r.get(2)?, folder: r.get(3)?, at: r.get(4)?, gone: r.get(5)?, begun: r.get(6)? })
    }
}

/// How far a conversation was read: the next line to read, and what the reader has to remember (its own words).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reached {
    pub next: i64,
    pub note: String,
}

/// What the store holds, in numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    pub talks: u64,
    pub lines: u64,
    pub units: usize,
    /// The bytes of the lines that are in no unit yet.
    pub tail: u64,
}

pub struct Store {
    dir: PathBuf,
    write: Mutex<Connection>,
    /// The connections that no search uses now.
    readers: Mutex<Vec<Connection>>,
    units: RwLock<Vec<Arc<Unit>>>,
    tail: AtomicU64,
    /// One `tend` at a time.
    tending: Mutex<()>,
    /// Lines were deleted and the write-ahead log may still hold them.
    log_full: AtomicBool,
    /// There may be a file of a unit that nothing names.
    litter: AtomicBool,
    damaged: AtomicBool,
    /// How often `settle` took sayings out of what is aside.
    settled: AtomicU64,
}

pub(crate) fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The folder of the store in the state folder of the host.
pub fn folder(state: &Path) -> PathBuf {
    state.join("said")
}

/// The mark of a store in which damage was found while it was in use.
const DAMAGED: &str = "damaged";
/// How many connections are kept for the next searches.
const READERS: usize = 3;

/// The folder 0700 and every file in it 0600, also of a store that was there with wider modes (one that was copied back, for example).
fn close_to_others(dir: &Path) -> Result<()> {
    let only = |path: &Path, mode: u32| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    only(dir, 0o700)?;
    for entry in std::fs::read_dir(dir)?.flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file())) {
        match only(&entry.path(), 0o600) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => return Err(why.into()), // (the host before this one may remove a file just now)
            _ => {}
        }
    }
    Ok(())
}

/// Writes the lines into the row `talk` of the conversation `handle`, and says how many bytes of text they are.
pub(crate) fn put_lines(tx: &Transaction, talk: i64, handle: &str, lines: &[Line]) -> Result<u64> {
    let mut put = tx.prepare_cached("INSERT INTO line (talk, saying, seq, at, person, agents, proof, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
    for line in lines {
        put.execute(params![talk, line.saying, line.seq, line.at, line.person, line.between, proof::of(handle, line), line.text])?;
    }
    Ok(lines.iter().map(|line| line.text.len() as u64).sum())
}

impl Store {
    /// Opens (or makes) the store in `dir`: the folder 0700, every file 0600. It reads every unit once. A unit that cannot be used is made again by the next `tend`.
    pub fn open(dir: &Path) -> Result<Store> {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        lico_os::restrict_private(dir);
        close_to_others(dir)?;
        if dir.join(DAMAGED).exists() {
            return Err(Error::Damaged);
        }
        db::make(&dir.join(db::FILE))?;
        let write = db::open(&dir.join(db::FILE))?;
        let emptied = db::empty_the_log(&write)?; // a program that was killed after it forgot a conversation left the lines there
        let clean = units::sweep(dir, &write)?;
        let units = units::load(dir, &write)?;
        let store = Store {
            dir: dir.to_path_buf(),
            write: Mutex::new(write),
            readers: Mutex::default(),
            units: RwLock::new(units),
            tail: AtomicU64::new(0),
            tending: Mutex::new(()),
            log_full: AtomicBool::new(!emptied),
            litter: AtomicBool::new(!clean),
            damaged: AtomicBool::new(false),
            settled: AtomicU64::new(0),
        };
        store.measure_tail(&locked(&store.write))?;
        Ok(store)
    }

    /// Damage was found: nothing is written or found any more until the store is put aside. The next `open` says so too.
    pub fn is_damaged(&self) -> bool {
        self.damaged.load(Ordering::Relaxed)
    }

    /// Every answer goes through here, so that damage is remembered, whoever met it.
    pub(crate) fn seen<T>(&self, answer: Result<T>) -> Result<T> {
        if matches!(answer, Err(Error::Damaged)) && !self.damaged.swap(true, Ordering::Relaxed) {
            let _ = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(self.dir.join(DAMAGED));
        }
        answer
    }

    /// Lends a connection for reading. No search waits for another or for the writer.
    pub(crate) fn with_reader<T>(&self, ask: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let kept = locked(&self.readers).pop();
        let conn = match kept { Some(conn) => conn, None => db::open(&self.dir.join(db::FILE))? };
        let answer = ask(&conn);
        let mut readers = locked(&self.readers);
        if readers.len() < READERS {
            readers.push(conn);
        }
        answer
    }

    /// How far the conversation `talk` was read; nothing for one that is not known.
    pub fn reached(&self, talk: &str) -> Result<Option<Reached>> {
        let ask = |conn: &Connection| Ok(conn.prepare_cached("SELECT next, note FROM talk WHERE handle = ?1 AND aside = 0")?.query_row([talk], |r| Ok(Reached { next: r.get(0)?, note: r.get(1)? })).optional()?);
        self.seen(self.with_reader(ask))
    }

    /// Writes the lines of `talk` and how far it is read now, both or neither. They are found from the moment this returns.
    pub fn add(&self, talk: &str, reached: &Reached, lines: &[Line]) -> Result<()> {
        self.seen(self.write_lines(talk, reached, lines))
    }

    fn write_lines(&self, talk: &str, reached: &Reached, lines: &[Line]) -> Result<()> {
        let mut write = locked(&self.write);
        let tx = write.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.prepare_cached("INSERT INTO talk (handle, next, note) VALUES (?1, ?2, ?3) ON CONFLICT (handle, aside) DO UPDATE SET next = excluded.next, note = excluded.note")?
            .execute(params![talk, reached.next, reached.note])?;
        let id: i64 = tx.prepare_cached("SELECT id FROM talk WHERE handle = ?1 AND aside = 0")?.query_row([talk], |r| r.get(0))?;
        let bytes = put_lines(&tx, id, talk, lines)?;
        tx.commit()?;
        self.tail.fetch_add(bytes, Ordering::Relaxed);
        Ok(())
    }

    /// Says what the conversation `talk` is. Nothing is written when that is known already. False: the conversation is not known.
    pub fn tell(&self, talk: &str, about: &About) -> Result<bool> {
        self.seen(self.write_about(talk, about))
    }

    fn write_about(&self, talk: &str, about: &About) -> Result<bool> {
        let ask = |conn: &Connection| Ok(conn.prepare_cached("SELECT sub, parent, title, folder, at, gone, begun FROM talk WHERE handle = ?1 AND aside = 0")?.query_row([talk], About::of).optional()?);
        match self.with_reader(ask)? {
            None => return Ok(false),
            Some(before) if before == *about => return Ok(true),
            Some(_) => {}
        }
        let written = locked(&self.write)
            .prepare_cached("UPDATE talk SET sub = ?2, parent = ?3, title = ?4, folder = ?5, at = ?6, gone = ?7, begun = ?8 WHERE handle = ?1")? // what is aside too: a search takes the sort of a saying from its own row
            .execute(params![talk, about.sub, about.parent, about.title, about.folder, about.at, about.gone, about.begun])?;
        Ok(written > 0)
    }

    /// Forgets a conversation, with everything of it that is aside. It is for a deletion the person asks for, and for nothing else: a record that is gone is no reason.
    /// No search shows its lines from the moment this returns. They are gone from the file, and from its log unless somebody reads just then; `tend` does the rest: the log, and the units that hold the
    /// words. So `tend` has to follow. False: the conversation was not known.
    pub fn forget(&self, talk: &str) -> Result<bool> {
        self.seen(self.delete_lines(talk))
    }

    fn delete_lines(&self, talk: &str) -> Result<bool> {
        let mut write = locked(&self.write);
        let tx = write.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let ids = tx.prepare("SELECT id FROM talk WHERE handle = ?1")?.query_map([talk], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
        if ids.is_empty() {
            return Ok(false);
        }
        for id in ids {
            // (also a unit of which `settle` took something out: that may have been said here, and the index still has the words)
            tx.execute("UPDATE unit SET stale = stale + 1 WHERE gone > 0 OR EXISTS (SELECT 1 FROM line WHERE line.talk = ?1 AND line.id BETWEEN unit.first AND unit.last)", [id])?;
            tx.execute("DELETE FROM line WHERE talk = ?1", [id])?;
            tx.execute("DELETE FROM talk WHERE id = ?1", [id])?;
        }
        self.log_full.store(true, Ordering::Relaxed);
        tx.commit()?;
        // From here on the conversation is forgotten. What fails now is done by the next `tend`, or by the next `open`.
        self.log_full.store(!db::empty_the_log(&write).unwrap_or(false), Ordering::Relaxed);
        self.mark_stale(&write).and_then(|()| self.measure_tail(&write))?;
        Ok(true)
    }

    /// Empties the write-ahead log when deleted lines may be in it. True: none is.
    pub(crate) fn empty_the_log(&self) -> Result<bool> {
        if self.log_full.load(Ordering::Relaxed) {
            let write = locked(&self.write);
            self.log_full.store(!db::empty_the_log(&write)?, Ordering::Relaxed);
        }
        Ok(!self.log_full.load(Ordering::Relaxed))
    }

    /// The conversations the store has, and what each of them is.
    pub fn known(&self) -> Result<HashMap<String, About>> {
        let ask = |conn: &Connection| {
            let mut ask = conn.prepare_cached("SELECT sub, parent, title, folder, at, gone, begun, handle FROM talk WHERE aside = 0")?;
            let all = ask.query_map([], |r| Ok((r.get(7)?, About::of(r)?)))?.collect::<rusqlite::Result<HashMap<String, About>>>()?;
            Ok(all)
        };
        self.seen(self.with_reader(ask))
    }

    pub fn size(&self) -> Result<Size> {
        let (talks, lines) = self.with_reader(|conn| Ok(conn.query_row("SELECT (SELECT count(*) FROM talk WHERE aside = 0), (SELECT count(*) FROM line)", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?))?;
        Ok(Size { talks: talks as u64, lines: lines as u64, units: self.units().len(), tail: self.tail() })
    }

    /// The bytes of the lines in no unit: whoever fills the store from old records waits while this is large, so that a search has little to read.
    pub fn tail(&self) -> u64 {
        self.tail.load(Ordering::Relaxed)
    }

    pub(crate) fn units(&self) -> Vec<Arc<Unit>> {
        self.units.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub(crate) fn measure_tail(&self, conn: &Connection) -> Result<()> {
        let bytes: i64 = conn.query_row("SELECT coalesce(sum(length(CAST(text AS BLOB))), 0) FROM line WHERE id > (SELECT coalesce(max(last), 0) FROM unit)", [], |r| r.get(0))?;
        self.tail.store(bytes as u64, Ordering::Relaxed);
        Ok(())
    }

    /// Ask SQLite to release cached pages on the writer and idle reader connections without blocking active queries or writes.
    pub fn shrink_memory(&self) {
        if let Ok(conn) = self.write.try_lock() {
            let _ = conn.execute_batch("PRAGMA shrink_memory;");
        }
        if let Ok(readers) = self.readers.try_lock() {
            for conn in readers.iter() {
                let _ = conn.execute_batch("PRAGMA shrink_memory;");
            }
        }
    }
}

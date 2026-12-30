//! The file of the store: owner-only, a write-ahead log, what is deleted is overwritten.

use crate::{Error, Result};
use lico_os::unix::fs::{OpenOptionsExt, PermissionsExt};
use rusqlite::{Connection, OpenFlags};
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

pub const FILE: &str = "said.sqlite";

/// `line.id` is never used twice (AUTOINCREMENT): a unit names lines by it, also after a conversation was forgotten. `unit.folded` is the version of the folding its words have (`units::FOLDED`),
/// `unit.stale` counts the deletions that took a line out of it, and `unit.gone` the bytes of what `settle` took out.
/// `talk.aside` is 0 for the rows a conversation has now, and 1, 2 and so on for those of a record it had before (`Store::set_aside`). `line.agents` is `Line::between`, and `line.proof` shows in a damaged store whose the
/// line is and that its text is its own (`proof.rs`); the text stands last in its row, so that it is not read to know the sort.
const MIGRATIONS: [&str; 1] = ["
CREATE TABLE talk (id INTEGER PRIMARY KEY AUTOINCREMENT, handle TEXT NOT NULL, aside INTEGER NOT NULL DEFAULT 0, next INTEGER NOT NULL, note TEXT NOT NULL,
    sub INTEGER NOT NULL DEFAULT 0, parent TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', folder TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL DEFAULT 0, gone INTEGER NOT NULL DEFAULT 0, begun INTEGER NOT NULL DEFAULT 0,
    UNIQUE (handle, aside));
CREATE TABLE line (id INTEGER PRIMARY KEY AUTOINCREMENT, talk INTEGER NOT NULL, saying INTEGER NOT NULL, seq INTEGER NOT NULL, at INTEGER NOT NULL, person INTEGER NOT NULL, agents INTEGER NOT NULL, proof INTEGER NOT NULL, text TEXT NOT NULL);
CREATE INDEX line_of_talk ON line (talk, saying);
CREATE TABLE unit (id INTEGER PRIMARY KEY AUTOINCREMENT, first INTEGER NOT NULL, last INTEGER NOT NULL, bytes INTEGER NOT NULL, file TEXT NOT NULL, spans TEXT NOT NULL, folded INTEGER NOT NULL, stale INTEGER NOT NULL DEFAULT 0, gone INTEGER NOT NULL DEFAULT 0);
"];

/// Makes the file when there is none, for the owner alone. Only before the first connection: a process that closes the file in any other way than through sqlite loses the locks sqlite has on it.
pub fn make(path: &Path) -> Result<()> {
    match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path) {
        Err(why) if why.kind() != ErrorKind::AlreadyExists => return Err(why.into()),
        _ => {}
    }
    Ok(std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?) // also a file that was there with a wider mode
}

pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?; // a power cut may lose the last lines; how far the record was read is lost with them, so they are read again
    conn.pragma_update(None, "secure_delete", "ON")?;
    conn.pragma_update(None, "cache_size", -1024)?; // cap per-connection page cache at 1 MiB (writer + up to 3 readers)
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<()> {
    let have: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if have > MIGRATIONS.len() as i64 {
        return Err(Error::Newer);
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(have as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

/// Moves the write-ahead log into the file and cuts it to nothing, so that no page of a deleted line is left in it. False: somebody reads, and it has to be done again.
pub fn empty_the_log(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0))? == 0) // a log that is held is no error for sqlite, only this number
}

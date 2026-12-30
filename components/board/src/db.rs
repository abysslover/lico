//! Opening the database of a board: the file made owner-only, the pragmas, the migrations, the check, and the way a damaged file is set aside (never replaced by an empty one).

use super::{schema, Error};
use rusqlite::{Connection, OpenFlags};
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The number of migrations this program knows: a database with a higher `user_version` was made by a newer program.
pub fn schema_version() -> i64 {
    schema::MIGRATIONS.len() as i64
}

/// Open (or make) the database at `path`: the folder `0700`, the file `0600` (the `-wal` and `-shm` files sqlite makes take the mode of the main file), write-ahead log, every write synced to
/// disk, the migrations run. A file that is not a database is `Damaged` and is left as it is.
pub fn open(path: &Path) -> Result<Connection, Error> {
    if let Some(folder) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    }
    std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(path)?;
    // a file that already exists with a wider mode is narrowed too: the rule does not depend on the umask of the process
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "cache_size", -512)?; // cap per-board page cache at 512 KiB (many boards can stay open at once)
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<(), Error> {
    let have: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if have > schema_version() {
        return Err(Error::Newer(have));
    }
    for (i, sql) in schema::MIGRATIONS.iter().enumerate().skip(have as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

/// The lines the engine's own check says: `["ok"]` when the file is whole.
pub fn check(conn: &Connection) -> Result<Vec<String>, Error> {
    let mut stmt = conn.prepare("PRAGMA integrity_check")?;
    let lines = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    Ok(lines)
}

/// Put a damaged database (and its `-wal` and `-shm`) beside where it was, as `board.sqlite.damaged-<ms>`, so that the next open makes a new one; it is for the person's say-so (`lico board check --repair`), never
/// done by itself. Returns the new name of the main file.
pub fn set_aside(path: &Path, at_ms: i64) -> std::io::Result<PathBuf> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let aside = path.with_file_name(format!("{name}.damaged-{at_ms}"));
    std::fs::rename(path, &aside)?;
    for suffix in ["-wal", "-shm"] {
        let from = path.with_file_name(format!("{name}{suffix}"));
        if from.exists() {
            std::fs::rename(&from, path.with_file_name(format!("{name}.damaged-{at_ms}{suffix}")))?;
        }
    }
    Ok(aside)
}

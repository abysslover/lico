//! What was said in a conversation of `agy`, read from the program's own store without the program (`M25-P26`). `agy` keeps a conversation as one SQLite file,
//! `~/.gemini/antigravity-cli/conversations/<id>.db` (or under the home of the account that owns it), a table `steps` with one row per step; a big conversation is a file of over a hundred
//! megabytes of which what a person reads (the words of the person and the answers of the program) is a small part. The program brings all of it into memory when it resumes the
//! conversation; this reader brings only the page asked for: the last steps first, and the page above them when the person scrolls up (`before` is the number of the step the page ends
//! below). It is read-only (`sqlite.rs`), refuses what it was not made for and what is being written (a write-ahead log or a journal beside the file that holds anything), and never
//! returns the output of a tool: only the words of the person (step type 14) and of the program (type 15).

pub mod cursor;
mod proto;
mod sqlite;
#[cfg(test)]
mod tests;

use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub use sqlite::Refused;
use sqlite::{record, Db, MAX_PAYLOAD};

/// The longest text of one step that is kept, in bytes; a longer one is cut at a character and says so with `cut`.
pub const MAX_TEXT: usize = 64 * 1024;

/// The most lines one saying has as lines of a log (the seeding and the page above cut a saying there): the numbers of the lines of one step are this many.
pub const LINES: usize = 16;

/// The number of a line of the store as the window holds it: below every line of a log (a line of a log is never below zero), in the order of the conversation, and close to zero, because
/// the window asks for the times of a stretch of numbers at a time and a gap of billions between the store's lines and the log's would never be crossed. It is made of the step, the line of
/// the saying and the `cursor` (the step the log's tail began at, `cursor.rs`), so it needs no table and no memory: `(step - cursor) * 16 + line`, and the newest step below the cursor
/// takes the numbers `-16..=-1`. `None` for a step that is not below the cursor.
pub fn seq_of(idx: i64, line: usize, cursor: i64) -> Option<i64> {
    (0..cursor).contains(&idx).then_some(())?;
    idx.checked_sub(cursor)?.checked_mul(LINES as i64)?.checked_add(line.min(LINES - 1) as i64)
}

/// The step that a number below zero names; `None` for the number of a line of a log.
pub fn idx_of(seq: i64, cursor: i64) -> Option<i64> {
    (seq < 0).then_some(())?;
    cursor.checked_add(seq.div_euclid(LINES as i64))
}

const O_NOFOLLOW: i32 = 0o400_000;
const O_CLOEXEC: i32 = 0o2_000_000;
const O_NONBLOCK: i32 = 0o4_000;

/// One thing said: `idx` is the number of its step, `at` its time in seconds (0 when the step has none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub idx: i64,
    pub user: bool,
    pub at: i64,
    pub text: String,
    pub cut: bool,
}

/// A page, oldest first. `next_before` is the `before` that asks for the page above this one, and is `None` when nothing is above.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub said: Vec<Said>,
    pub next_before: Option<i64>,
}

/// How much one page may hold: things said, bytes of their text, and steps looked at (most of the steps are tools, which say nothing here).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub said: usize,
    pub bytes: usize,
    pub rows: usize,
}

/// Where `agy` keeps the conversation `id` under a home: the id is a plain session id (letters, digits, `-`, `_`), never a path.
pub fn store_path(home: &Path, id: &str) -> Option<PathBuf> {
    if !crate::provider_record::valid_provider_session(id) {
        return None;
    }
    Some(home.join(".gemini").join("antigravity-cli").join("conversations").join(format!("{id}.db")))
}

/// The file, opened for what this module does with it: a regular file of the asking user with no group or other permission bit, not a link, and with nothing being written beside it.
fn open(path: &Path) -> Result<std::fs::File, Refused> {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        return Err(Refused("not_a_file"));
    }
    let file = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK).open(path).map_err(|_| Refused("open"))?;
    let meta = file.metadata().map_err(|_| Refused("open"))?;
    let me = std::fs::metadata("/proc/self").map_err(|_| Refused("open"))?.uid();
    if !meta.file_type().is_file() || meta.uid() != me || meta.permissions().mode() & 0o077 != 0 {
        return Err(Refused("not_private"));
    }
    for suffix in ["-wal", "-journal"] {
        let mut beside = path.as_os_str().to_os_string();
        beside.push(suffix);
        // a log with frames in it is a write in progress (or one the program has not folded back yet): the file alone is not the conversation
        if std::fs::symlink_metadata(&beside).is_ok_and(|m| m.len() > 0) {
            return Err(Refused("being_written"));
        }
    }
    Ok(file)
}

/// The columns of the table as its `CREATE TABLE` text names them, in order.
fn columns(sql: &str) -> Vec<String> {
    let (Some(a), Some(b)) = (sql.find('('), sql.rfind(')')) else { return Vec::new() };
    if a >= b {
        return Vec::new();
    }
    let (mut out, mut depth, mut cur) = (Vec::new(), 0i32, String::new());
    for c in sql[a + 1..b].chars().chain(std::iter::once(',')) {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                let name: String = cur.trim().trim_start_matches(['"', '`', '[']).chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if !name.is_empty() {
                    out.push(name.to_lowercase());
                }
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out
}

fn clip(text: &str) -> (String, bool) {
    if text.len() <= MAX_TEXT {
        return (text.to_string(), false);
    }
    let mut end = MAX_TEXT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), true)
}

/// The page of what was said that ends below the step `before` (the newest page when `None`).
pub fn read_page(path: &Path, before: Option<i64>, limits: Limits) -> Result<Page, Refused> {
    page_of(&Db::open(open(path)?)?, before, limits)
}

/// The root page of the table of steps and the places of the two columns that are read, found by the names the table's own text gives, never by place.
fn steps(db: &Db) -> Result<(u32, usize, usize), Refused> {
    let (root, sql) = db.table("steps")?;
    let names = columns(&sql);
    // the number of the step is the rowid, which a table of the usual shape keeps in its first column as a NULL
    let (Some(kind), Some(payload)) = (names.iter().position(|n| n == "step_type"), names.iter().position(|n| n == "step_payload")) else {
        return Err(Refused("columns"));
    };
    if names.first().map(String::as_str) != Some("idx") {
        return Err(Refused("columns"));
    }
    Ok((root, kind, payload))
}

fn page_of(db: &Db, before: Option<i64>, limits: Limits) -> Result<Page, Refused> {
    let (root, kind, payload) = steps(db)?;
    let (mut said, mut bytes, mut seen) = (Vec::new(), 0usize, 0usize);
    let (mut last, mut more) = (None::<i64>, false);
    db.rows_before(root, before.unwrap_or(i64::MAX), &mut |row| {
        if said.len() >= limits.said || bytes >= limits.bytes || seen >= limits.rows {
            more = true; // this step is not taken: the page above starts with it
            return Ok(false);
        }
        seen += 1;
        last = Some(row.rowid);
        // the type is in the first bytes of the row, so a tool's step is passed without reading what it carries
        let Some(head) = record(&row.local) else { return Err(Refused("record")) };
        let Some(step_type) = head.int(kind) else { return Ok(true) };
        if step_type != proto::USER && step_type != proto::AGENT {
            return Ok(true);
        }
        let Some(data) = db.payload(&row, MAX_PAYLOAD)? else { return Ok(true) };
        let Some(full) = record(&data) else { return Err(Refused("record")) };
        let Some(body) = full.blob(payload) else { return Ok(true) };
        if let Some((user, at, text)) = proto::said(step_type, body) {
            let (text, cut) = clip(text);
            bytes += text.len();
            said.push(Said { idx: row.rowid, user, at, text, cut });
        }
        Ok(true)
    })?;
    said.reverse();
    Ok(Page { said, next_before: if more { last.or(before) } else { None } })
}

/// When the things said at the steps `lo` up to `hi` (not included) were said, as `(step, seconds)`, oldest first: for the times beside the lines of a page the person scrolled to. A step
/// with no time says nothing; at most `TIMES_ROWS` steps are looked at, counted from `hi` down, so what is asked for is a screen or two and never the file.
pub fn times(path: &Path, lo: i64, hi: i64) -> Result<Vec<(i64, i64)>, Refused> {
    let db = Db::open(open(path)?)?;
    let (root, kind, payload) = steps(&db)?;
    let (mut out, mut seen) = (Vec::new(), 0usize);
    db.rows_before(root, hi, &mut |row| {
        if row.rowid < lo || seen >= TIMES_ROWS {
            return Ok(false);
        }
        seen += 1;
        let Some(head) = record(&row.local) else { return Err(Refused("record")) };
        let Some(step_type) = head.int(kind) else { return Ok(true) };
        if step_type != proto::USER && step_type != proto::AGENT {
            return Ok(true);
        }
        let Some(data) = db.payload(&row, MAX_PAYLOAD)? else { return Ok(true) };
        let Some(full) = record(&data) else { return Err(Refused("record")) };
        if let Some((_, at, _)) = full.blob(payload).and_then(|body| proto::said(step_type, body)) {
            if at > 0 {
                out.push((row.rowid, at));
            }
        }
        Ok(true)
    })?;
    out.reverse();
    Ok(out)
}

/// The most steps `times` looks at.
const TIMES_ROWS: usize = 20_000;

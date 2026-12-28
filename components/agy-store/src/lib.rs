//! What was said in a conversation of `agy`, read from the program's own store without the program (`M25-P26`). `agy` keeps a conversation as one SQLite file,
//! `~/.gemini/antigravity-cli/conversations/<id>.db` (or under the home of the account that owns it), a table `steps` with one row per step; a big conversation is a file of over a hundred
//! megabytes of which what a person reads (the words of the person and the answers of the program) is a small part. The program brings all of it into memory when it resumes the
//! conversation; this reader brings only the page asked for: the last steps first, and the page above them when the person scrolls up (`before` is the number of the step the page ends
//! below). It is read-only (`sqlite.rs`), refuses what it was not made for and what is being written (a rollback journal beside the file that holds anything, a write-ahead log that is not
//! one of this file), and never returns the output of a tool: only the words of the person (step type 14) and of the program (type 15). A conversation that a program is writing is read
//! with its write-ahead log (`wal.rs`, `M25-P32`): the pages of the last committed transactions are read from it, as the program that wrote them sees the file.

pub mod cursor;
mod proto;
mod sqlite;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
#[cfg(test)]
mod tests;
mod wal;
#[cfg(test)]
mod wal_tests;

use lico_os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub use sqlite::Refused;
use sqlite::{record, Db, MAX_PAYLOAD};
use wal::{Resume, Wal};

/// The longest text of one step that is kept, in bytes; a longer one is cut at a character and says so with `cut`.
pub const MAX_TEXT: usize = 64 * 1024;

/// The address of the block of embedded context in which the host tells the program where it is (M25-P39, `conn.rs` of the component `lico-agy`), and what `agy` writes in front of such a block inside the words of the person
/// (measured with the real program 1.5.21, 2026-12-01); the reader cuts the note out of what the person said (`proto.rs`).
pub const NOTE_URI: &str = "lico://note/place";
pub const NOTE_HEADER: &str = "Content of lico://note/place:\n";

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
    /// The number of the newest step of the store when the page is the newest one (any kind of step: a tool's counts; a saying that the program is still writing is not on the page, and the
    /// number is the one below it), `None` for a page above and for an empty store. What the follower goes on from.
    pub top: Option<i64>,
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
    if !lico_util::shape::valid_provider_session(id) {
        return None;
    }
    Some(home.join(".gemini").join("antigravity-cli").join("conversations").join(format!("{id}.db")))
}

/// A file as this module opens it: a regular file of the asking user with no group or other permission bit, not a link.
fn open_private(path: &Path) -> Result<std::fs::File, Refused> {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        return Err(Refused("not_a_file"));
    }
    let file = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK).open(path).map_err(|_| Refused("open"))?;
    let meta = file.metadata().map_err(|_| Refused("open"))?;
    let me = if cfg!(windows) {
        if !lico_os::path_is_mine(path) {
            return Err(Refused("not_private"));
        }
        1000
    } else {
        std::fs::metadata("/proc/self").map_err(|_| Refused("open"))?.uid()
    };
    if !meta.file_type().is_file() || meta.uid() != me || meta.permissions().mode() & 0o077 != 0 {
        return Err(Refused("not_private"));
    }
    Ok(file)
}

/// The file and the log beside it, opened for what this module does with them, and what the file looked like then.
struct Opened {
    file: std::fs::File,
    wal: Option<std::fs::File>,
    stamp: (i64, i64, u64),
}

fn stamp_of(file: &std::fs::File) -> Option<(i64, i64, u64)> {
    file.metadata().ok().map(|m| (m.mtime(), m.mtime_nsec(), m.len()))
}

fn open(path: &Path) -> Result<Opened, Refused> {
    let file = open_private(path)?;
    let beside = |suffix: &str| {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        PathBuf::from(name)
    };
    // a rollback journal with something in it is a write in progress that this reader does not know how to read
    if std::fs::symlink_metadata(beside("-journal")).is_ok_and(|m| m.len() > 0) {
        return Err(Refused("being_written"));
    }
    let wal = match std::fs::symlink_metadata(beside("-wal")) {
        Ok(_) => Some(open_private(&beside("-wal"))?),
        Err(_) => None,
    };
    let stamp = stamp_of(&file).ok_or(Refused("open"))?;
    Ok(Opened { file, wal, stamp })
}

/// Opens the file with its log, runs `read` on it and gives its answer when nothing changed under the read: the log that a program writes is not locked, so a read that saw the log started
/// anew or the file folded back into (a checkpoint) is made again, and gives up after three tries (`changing`). `keep` is where the log was read to, for the next read of the same file.
fn with_db<T>(path: &Path, keep: &mut Option<Resume>, read: impl Fn(&Db) -> Result<T, Refused>) -> Result<T, Refused> {
    for _ in 0..3 {
        let opened = open(path)?;
        let wal = match opened.wal {
            Some(log) => Wal::open(log, Db::page_size_of(&opened.file)?, keep.take())?,
            None => None,
        };
        let db = Db::open_walled(opened.file, wal)?;
        let out = read(&db);
        if db.log_unchanged() && db.stamp() == Some(opened.stamp) {
            *keep = db.resume();
            return out;
        }
        *keep = None;
    }
    Err(Refused("changing"))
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
    with_db(path, &mut None, |db| page_of(db, before, limits))
}

/// The root page of the table of steps and the places of the columns that are read (the type, the payload and, when the table has one, the status), found by the names the table's own text
/// gives, never by place.
fn steps(db: &Db) -> Result<(u32, usize, usize, Option<usize>, Option<usize>), Refused> {
    let (root, sql) = db.table("steps")?;
    let names = columns(&sql);
    // the number of the step is the rowid, which a table of the usual shape keeps in its first column as a NULL
    let (Some(kind), Some(payload)) = (names.iter().position(|n| n == "step_type"), names.iter().position(|n| n == "step_payload")) else {
        return Err(Refused("columns"));
    };
    if names.first().map(String::as_str) != Some("idx") {
        return Err(Refused("columns"));
    }
    Ok((root, kind, payload, names.iter().position(|n| n == "status"), names.iter().position(|n| n == "step_format")))
}

/// The only format of a step that was measured (`step_format` 0 in every store looked at, `M25-P20`): a saying of any other is refused, not decoded as if it were this one.
const STEP_FORMAT: i64 = 0;

fn format_known(head: &sqlite::Record<'_>, format: Option<usize>) -> Result<(), Refused> {
    match format.and_then(|col| head.int(col)) {
        Some(f) if f != STEP_FORMAT => Err(Refused("step_format")),
        _ => Ok(()),
    }
}

/// What the file says of its own layout: the version the program wrote into its header and the text that made the table of steps. A reader that is pinned to the layout that was measured
/// (`records`, `M25-P20`) compares both with what it knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub user_version: u32,
    pub steps: String,
}

pub fn layout(path: &Path) -> Result<Layout, Refused> {
    with_db(path, &mut None, |db| {
        let (_, steps) = db.table("steps")?;
        Ok(Layout { user_version: db.user_version()?, steps })
    })
}

fn page_of(db: &Db, before: Option<i64>, limits: Limits) -> Result<Page, Refused> {
    let (root, kind, payload, status, format) = steps(db)?;
    let (mut said, mut bytes, mut seen) = (Vec::new(), 0usize, 0usize);
    let (mut last, mut more, mut top) = (None::<i64>, false, None::<i64>);
    db.rows_before(root, before.unwrap_or(i64::MAX), &mut |row| {
        if before.is_none() && top.is_none() {
            top = Some(row.rowid); // the first row is the newest, whether or not this page takes it
        }
        if before.is_none() && status.is_some_and(|col| record(&row.local).is_some_and(|h| h.int(col) == Some(RUNNING) && matches!(h.int(kind), Some(proto::USER | proto::AGENT)))) {
            top = top.map(|t| t.min(row.rowid - 1)); // the program is writing this saying: it is not on the page, and the follower starts below it, so that it is read whole when it is done
            return Ok(true);
        }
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
        format_known(&head, format)?;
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
    Ok(Page { said, next_before: if more { last.or(before) } else { None }, top })
}

/// When the things said at the steps `lo` up to `hi` (not included) were said, as `(step, seconds)`, oldest first: for the times beside the lines of a page the person scrolled to. A step
/// with no time says nothing; at most `TIMES_ROWS` steps are looked at, counted from `hi` down, so what is asked for is a screen or two and never the file.
pub fn times(path: &Path, lo: i64, hi: i64) -> Result<Vec<(i64, i64)>, Refused> {
    with_db(path, &mut None, |db| times_of(db, lo, hi))
}

fn times_of(db: &Db, lo: i64, hi: i64) -> Result<Vec<(i64, i64)>, Refused> {
    let (root, kind, payload, _, _) = steps(db)?;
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


/// What was said after a step, oldest first, and how far the reading got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Follow {
    pub said: Vec<Said>,
    /// The newest step that was looked at: the next call goes on after it. It is the `after` that was asked for when nothing is above it.
    pub reached: i64,
    /// Whether more is above `reached` (a limit stopped the page).
    pub more: bool,
    /// Whether the reading stopped before a saying that the program is still writing: it is read again, whole, when it is done.
    pub unfinished: bool,
}

/// The status that a step has while the program is still writing it (measured on the stores of `agy`: the newest step of a conversation that is being driven has it, the rest have 3 or 5). A
/// saying with it may be half of what will be said, and is waited for.
const RUNNING: i64 = 1;

fn follow_of(db: &Db, after: i64, limits: Limits, hold: bool) -> Result<Follow, Refused> {
    let (root, kind, payload, status, format) = steps(db)?;
    let (mut said, mut bytes, mut seen) = (Vec::new(), 0usize, 0usize);
    let (mut reached, mut more, mut unfinished) = (after, false, false);
    db.rows_after(root, after, &mut |row| {
        if said.len() >= limits.said || bytes >= limits.bytes || seen >= limits.rows {
            more = true; // this step is not taken: the next page starts with it
            return Ok(false);
        }
        let Some(head) = record(&row.local) else { return Err(Refused("record")) };
        let step_type = head.int(kind);
        let says = step_type == Some(proto::USER) || step_type == Some(proto::AGENT);
        if hold && says && status.and_then(|col| head.int(col)) == Some(RUNNING) {
            unfinished = true; // the program is writing it: the reading stops before it and looks at it again
            return Ok(false);
        }
        seen += 1;
        reached = row.rowid;
        let (Some(step_type), true) = (step_type, says) else { return Ok(true) };
        format_known(&head, format)?;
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
    Ok(Follow { said, reached, more, unfinished })
}

/// The number of the newest step of the store (any kind), `None` when it has no step.
fn newest_of(db: &Db) -> Result<Option<i64>, Refused> {
    let (root, ..) = steps(db)?;
    let mut top = None;
    db.rows_before(root, i64::MAX, &mut |row| {
        top = Some(row.rowid);
        Ok(false)
    })?;
    Ok(top)
}

/// How the program of a conversation stands, by its newest steps (`M31-P07z`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rest {
    /// The newest step is a saying of the program that is written to its end: it has answered and does nothing more. While it works the newest step is a tool, a word to it, or a saying that is not finished.
    pub rests: bool,
    /// The last thing the program said, when the newest saying near the end is its own.
    pub said: Option<String>,
}

/// How far back the last saying is looked for, in steps.
const REST_ROWS: usize = 200;

fn rest_of(db: &Db) -> Result<Rest, Refused> {
    let (root, kind, _, status, _) = steps(db)?;
    let mut rests = false;
    db.rows_before(root, i64::MAX, &mut |row| {
        let Some(head) = record(&row.local) else { return Err(Refused("record")) };
        rests = head.int(kind) == Some(proto::AGENT) && status.and_then(|col| head.int(col)) != Some(RUNNING);
        Ok(false)
    })?;
    let last = page_of(db, None, Limits { said: 1, bytes: MAX_TEXT, rows: REST_ROWS })?.said.pop();
    Ok(Rest { rests, said: last.filter(|s| !s.user).map(|s| s.text) })
}

/// One store followed over time (`M25-P32`): the part of the write-ahead log that was read is kept, so that a log of tens of megabytes that grows by a few frames is not read again from its
/// start at every look.
pub struct Reader {
    path: PathBuf,
    keep: Option<Resume>,
}

impl Reader {
    pub fn new(path: PathBuf) -> Reader {
        Reader { path, keep: None }
    }

    /// What was said after the step `after` (the steps whose number is above it), oldest first, within `limits`. With `hold` the reading stops before a saying that the program is still writing
    /// (and says so in `unfinished`); without it such a saying is taken as it is (the caller has waited long enough: a program that ended in the middle of it leaves it so for ever).
    pub fn read_after(&mut self, after: i64, limits: Limits, hold: bool) -> Result<Follow, Refused> {
        with_db(&self.path, &mut self.keep, |db| follow_of(db, after, limits, hold))
    }

    /// The number of the newest step of the store.
    pub fn newest(&mut self) -> Result<Option<i64>, Refused> {
        with_db(&self.path, &mut self.keep, newest_of)
    }

    /// Whether the program of this conversation rests, and the last thing it said.
    pub fn rest(&mut self) -> Result<Rest, Refused> {
        with_db(&self.path, &mut self.keep, rest_of)
    }

    /// The size and the time of the last write of the file and of its log (zeros for a log that is not there): what the follower looks at before it reads, a store that did not change is not read.
    pub fn signature(&self) -> Option<[u64; 4]> {
        let of = |suffix: &str| {
            let mut name = self.path.as_os_str().to_os_string();
            name.push(suffix);
            std::fs::symlink_metadata(PathBuf::from(name)).ok().map(|m| [m.len(), u64::try_from(m.mtime()).unwrap_or(0).wrapping_mul(1_000_000_000).wrapping_add(m.mtime_nsec() as u64)])
        };
        let (file, log) = (of("")?, of("-wal").unwrap_or([0, 0]));
        Some([file[0], file[1], log[0], log[1]])
    }
}

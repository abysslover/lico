//! A store like the one `agy` keeps of a conversation (`~/.gemini/antigravity-cli/conversations/ID.db`), made with the real SQLite library: the reader of the host (`components/agy-store`, written
//! by hand) is held to the real format and not to what its author believed of it. The table is the one `agy` makes, and a step is protobuf in the fields the reader looks at: the type (1), the
//! status (4), the time (5.1.1), the words of the person (19.3.1), the answer of the program (20.8 as it renders it, else 20.1) and, in the step of a tool, a text in 20.1 that is never shown.

use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

const TABLE: &str = "CREATE TABLE `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`status` integer NOT NULL DEFAULT 0,`has_subtrajectory` numeric NOT NULL DEFAULT false,\
    `metadata` blob,`error_details` blob,`permissions` blob,`task_details` blob,`render_info` blob,`step_payload` blob,`step_format` integer NOT NULL DEFAULT 0,PRIMARY KEY (`idx`))";

pub const PERSON: i64 = 14;
pub const PROGRAM: i64 = 15;
pub const TOOL: i64 = 132;

fn varint(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

pub fn number(field: u64, value: u64) -> Vec<u8> {
    [varint(field << 3), varint(value)].concat()
}

pub fn bytes(field: u64, data: impl AsRef<[u8]>) -> Vec<u8> {
    let data = data.as_ref();
    [varint(field << 3 | 2), varint(data.len() as u64), data.to_vec()].concat()
}

/// One row of the store.
#[derive(Clone)]
pub struct Step {
    pub idx: i64,
    pub kind: i64,
    /// 3 is a step that is over.
    pub status: i64,
    pub payload: Vec<u8>,
}

fn step(idx: i64, kind: i64, at: Option<u64>, said: Vec<u8>) -> Step {
    let time = at.map(|at| bytes(5, bytes(1, [number(1, at), number(2, 7)].concat()))).unwrap_or_default();
    Step { idx, kind, status: 3, payload: [number(1, kind as u64), number(4, 3), time, said].concat() }
}

impl Step {
    pub fn person(idx: i64, at: Option<u64>, text: &str) -> Step {
        Step::person_in_blocks(idx, at, None, &[text])
    }

    /// A question of several blocks, as the program writes it (measured, 1.5.21): the whole text as field 2 and a part for each block.
    pub fn person_in_blocks(idx: i64, at: Option<u64>, whole: Option<&str>, blocks: &[&str]) -> Step {
        let whole = whole.map(|text| bytes(2, text)).unwrap_or_default();
        let parts: Vec<u8> = blocks.iter().flat_map(|block| bytes(3, bytes(1, block))).collect();
        step(idx, PERSON, at, bytes(19, [whole, parts, number(9, 1)].concat()))
    }

    /// An answer: its plain text, what the program thought, and the text as it renders it.
    pub fn program(idx: i64, at: Option<u64>, text: Option<&str>, thought: Option<&str>, rendered: Option<&str>) -> Step {
        let said: Vec<u8> = [(1, text), (3, thought), (8, rendered)].into_iter().filter_map(|(field, text)| Some(bytes(field, text?))).flatten().collect();
        step(idx, PROGRAM, at, bytes(20, said))
    }

    pub fn tool(idx: i64, at: Option<u64>, text: &str) -> Step {
        step(idx, TOOL, at, [bytes(20, bytes(1, text)), bytes(23, bytes(2, "x".repeat(40)))].concat())
    }

    pub fn with_status(mut self, status: i64) -> Step {
        self.status = status;
        self
    }
}

fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(end);
    name.into()
}

fn put(db: &Connection, step: &Step) {
    db.execute("INSERT INTO steps (idx, step_type, status, step_payload) VALUES (?, ?, ?, ?)", params![step.idx, step.kind, step.status, step.payload]).unwrap();
}

/// How a store is made.
pub struct Store {
    pub page: u32,
    pub wal: bool,
    /// The program writes 1 into the header of every store (M25-P20).
    pub user_version: u32,
}

impl Default for Store {
    fn default() -> Store {
        Store { page: 4096, wal: true, user_version: 0 }
    }
}

impl Store {
    /// Makes the store new, closed clean: no log is left beside it.
    #[track_caller]
    pub fn make(&self, path: &Path, steps: &[Step]) {
        for file in [path.to_path_buf(), beside(path, "-wal"), beside(path, "-shm")] {
            let _ = std::fs::remove_file(file);
        }
        crate::seeds::private_folder(path.parent().unwrap());
        let mut db = Connection::open(path).unwrap();
        db.pragma_update(None, "page_size", self.page).unwrap();
        if self.wal {
            db.pragma_update(None, "journal_mode", "WAL").unwrap();
        }
        db.execute_batch(&format!("{TABLE}; CREATE INDEX `idx_steps_step_type` ON `steps`(`step_type`);")).unwrap();
        let all = db.transaction().unwrap();
        steps.iter().for_each(|step| put(&all, step));
        all.commit().unwrap();
        if self.user_version != 0 {
            db.pragma_update(None, "user_version", self.user_version).unwrap();
        }
        if self.wal {
            db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
        }
    }

    /// A store a program is writing: `base` is folded into the file, and every step of `late` is a transaction of its own in the log beside it.
    #[track_caller]
    pub fn make_with_log(&self, path: &Path, base: &[Step], late: &[Step]) {
        let work = beside(path, ".work");
        let _ = std::fs::remove_dir_all(&work);
        let from = work.join("a.db");
        self.make(&from, base);
        let db = Connection::open(&from).unwrap();
        db.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        late.iter().for_each(|step| put(&db, step));
        // both are copied while the connection that wrote them is open: the library removes the log when the last one closes
        std::fs::copy(&from, path).unwrap();
        std::fs::copy(beside(&from, "-wal"), beside(path, "-wal")).unwrap();
        // the real library reads the two copies as every step
        let check = work.join("check.db");
        std::fs::copy(path, &check).unwrap();
        std::fs::copy(beside(path, "-wal"), beside(&check, "-wal")).unwrap();
        let seen: i64 = Connection::open(&check).unwrap().query_row("SELECT count(*) FROM steps", [], |row| row.get(0)).unwrap();
        assert_eq!(seen as usize, base.len() + late.len());
        drop(db);
        std::fs::remove_dir_all(&work).unwrap();
    }
}

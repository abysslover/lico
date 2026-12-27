//! The sums of the days and how far each record was read, kept in one file of the state folder.

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::{day_from, day_of, day_text, Used};

const VERSION: u64 = 1;

/// How far a record was read, and what the next line is compared with: the mark of the last answer (Claude) or the last sum (Codex).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub read: u64,
    pub mark: u64,
    pub sum: Used,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Book {
    /// The days (since 1970), and in each what each program used.
    pub days: BTreeMap<i64, BTreeMap<String, Used>>,
    /// The records that were read, by path.
    pub seen: BTreeMap<String, Seen>,
}

fn three(v: &Value) -> Option<Used> {
    let n = |i: usize| v.get(i).and_then(Value::as_u64);
    Some(Used { fresh: n(0)?, again: n(1)?, out: n(2)? })
}

fn listed(u: &Used) -> Value {
    json!([u.fresh, u.again, u.out])
}

impl Book {
    pub fn add(&mut self, day: i64, program: &str, used: Used) {
        self.days.entry(day).or_default().entry(program.to_string()).or_default().add(used);
    }

    /// The book of `file`. None is there, or one that cannot be read: an empty one, and the records are counted anew.
    pub fn load(file: &Path) -> Book {
        std::fs::read(file).ok().and_then(|text| serde_json::from_slice(&text).ok()).and_then(|v| Book::from_json(&v)).unwrap_or_default()
    }

    fn from_json(v: &Value) -> Option<Book> {
        if v.get("version")?.as_u64()? != VERSION {
            return None;
        }
        let mut book = Book::default();
        for (day, programs) in v.get("days")?.as_object()? {
            let day = day_from(day)?;
            for (program, used) in programs.as_object()? {
                book.add(day, program, three(used)?);
            }
        }
        for (path, seen) in v.get("records")?.as_object()? {
            let n = |i: usize| seen.get(i).and_then(Value::as_u64);
            book.seen.insert(path.clone(), Seen { read: n(0)?, mark: n(1)?, sum: Used { fresh: n(2)?, again: n(3)?, out: n(4)? } });
        }
        Some(book)
    }

    /// Writes the book beside `file` and puts it in its place: the one that was there stays whole when this fails.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        let days: Map<String, Value> = self.days.iter().map(|(day, programs)| (day_text(*day), programs.iter().map(|(p, u)| (p.clone(), listed(u))).collect::<Map<_, _>>().into())).collect();
        let records: Map<String, Value> = self.seen.iter().map(|(path, s)| (path.clone(), json!([s.read, s.mark, s.sum.fresh, s.sum.again, s.sum.out]))).collect();
        let new = file.with_extension("new");
        let mut out = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
        out.write_all(json!({"version": VERSION, "days": days, "records": records}).to_string().as_bytes())?;
        std::fs::rename(&new, file)
    }

    /// What each program used from day `from` to day `to`, both counted.
    pub fn between(&self, from: i64, to: i64) -> BTreeMap<String, Used> {
        let mut sums: BTreeMap<String, Used> = BTreeMap::new();
        for programs in self.days.range(from..=to).map(|(_, p)| p) {
            for (program, used) in programs {
                sums.entry(program.clone()).or_default().add(*used);
            }
        }
        sums
    }
}

/// The sums of the programs that write no record which says what they used: what each turn used is added here as it ends.
const TURNS: &str = "usage_turns.json";

/// Adds what a turn of `program` that just ended used to the sums of today, kept in the folder `state`.
pub fn turn_used(state: &Path, program: &str, used: Used) {
    static ONE: Mutex<()> = Mutex::new(()); // two turns that end together are written one after the other
    if used == Used::default() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let file = state.join(TURNS);
    let mut book = Book::load(&file);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    book.add(day_of(now), program, used);
    if let Err(e) = book.save(&file) {
        eprintln!("lico host: {TURNS} is not written, a turn of {program} is not counted: {e}");
    }
}

/// What the turns told by [`turn_used`] used, by day and program.
pub fn turns(state: &Path) -> BTreeMap<i64, BTreeMap<String, Used>> {
    Book::load(&state.join(TURNS)).days
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_comes_back_as_it_was_written_and_a_damaged_one_is_begun_anew() {
        let dir = std::env::temp_dir().join(format!("lico_usage_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("usage.json");
        assert_eq!(Book::load(&file), Book::default());
        let mut book = Book::default();
        book.add(20_814, "claude", Used { fresh: 1, again: 2, out: 3 });
        book.add(20_814, "claude", Used { fresh: 1, again: 0, out: 0 });
        book.add(20_813, "codex", Used { fresh: 9, again: 9, out: 9 });
        book.seen.insert("/a b/c.jsonl".into(), Seen { read: 77, mark: u64::MAX, sum: Used { fresh: 4, again: 5, out: 6 } });
        book.save(&file).unwrap();
        assert_eq!(Book::load(&file), book);
        assert_eq!(book.between(20_814, 20_814), BTreeMap::from([("claude".to_string(), Used { fresh: 2, again: 2, out: 3 })]));
        assert_eq!(book.between(20_800, 20_813).keys().collect::<Vec<_>>(), ["codex"]);
        for damaged in ["{", "{\"version\":2,\"days\":{},\"records\":{}}", "{\"version\":1,\"days\":{\"today\":{}},\"records\":{}}"] {
            std::fs::write(&file, damaged).unwrap();
            assert_eq!(Book::load(&file), Book::default(), "{damaged}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn turns_that_end_together_are_all_added_and_one_that_used_nothing_writes_nothing() {
        let dir = std::env::temp_dir().join(format!("lico_usage_turns_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir(&dir).unwrap();
        turn_used(&dir, "agy", Used::default());
        assert!(turns(&dir).is_empty() && !dir.join(TURNS).exists());
        std::thread::scope(|s| {
            for program in ["agy", "local", "agy", "agy"] {
                let dir = &dir;
                s.spawn(move || turn_used(dir, program, Used { fresh: 10, again: 5, out: 1 }));
            }
        });
        let mut sums: BTreeMap<String, Used> = BTreeMap::new();
        for (program, used) in turns(&dir).into_values().flatten() {
            sums.entry(program).or_default().add(used); // (a run over midnight has two days)
        }
        assert_eq!(sums, BTreeMap::from([("agy".to_string(), Used { fresh: 30, again: 15, out: 3 }), ("local".to_string(), Used { fresh: 10, again: 5, out: 1 })]));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

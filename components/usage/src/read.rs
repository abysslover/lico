//! The records of a home, and the counting of what was added to them.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::book::{Book, Seen};
use crate::line::{claude_line, codex_line};
use crate::day_of;

/// The longest line that is looked at: a longer one holds a tool's result or a picture, never an answer's count.
pub const MAX_LINE: usize = 4 << 20;
const CHUNK: usize = 256 << 10;
/// How deep the folders of a home are walked (a sub-agent's record stands two folders below its project) and how many entries at the most.
const DEPTH: usize = 6;
const MAX_ENTRIES: usize = 200_000;

/// A record: whose it is, where, how long, and when it was last written (seconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub program: &'static str,
    pub path: PathBuf,
    pub size: u64,
    pub written: u64,
}

fn walk(program: &'static str, dir: &Path, depth: usize, left: &mut usize, found: &mut Vec<Record>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let (path, Ok(kind)) = (entry.path(), entry.file_type()) else { continue };
        if kind.is_dir() && depth > 0 {
            walk(program, &path, depth - 1, left, found);
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "jsonl") {
            if let Ok(meta) = entry.metadata() {
                found.push(Record { program, path, size: meta.len(), written: meta.mtime().max(0) as u64 });
            }
        }
    }
}

/// The records of the homes given (`claude` or `codex`, and the home of the program) that were written since `since`, the newest first. A link is not followed.
pub fn records(homes: &[(&'static str, PathBuf)], since: u64) -> Vec<Record> {
    let (mut found, mut left) = (Vec::new(), MAX_ENTRIES);
    for (program, home) in homes {
        let dirs: &[&str] = if *program == "codex" { &["sessions", "archived_sessions"] } else { &["projects"] };
        for dir in dirs {
            walk(program, &home.join(dir), DEPTH, &mut left, &mut found);
        }
    }
    found.retain(|r| r.written >= since);
    found.sort_by(|a, b| b.written.cmp(&a.written).then_with(|| a.path.cmp(&b.path)));
    found.dedup_by(|a, b| a.path == b.path);
    found
}

/// Counts what was added to the records since the book was written. `go_on(bytes)` is told what was read and says whether to go on; what was counted before it said no stays counted.
/// A record that became shorter is begun at its new end: what it held was counted. A last line without its end is left for the next time. Whether every record was read to its end.
pub fn count(book: &mut Book, records: &[Record], go_on: &mut dyn FnMut(u64) -> bool) -> bool {
    let mut chunk = vec![0u8; CHUNK];
    let mut line: Vec<u8> = Vec::new();
    for record in records {
        let name = record.path.to_string_lossy().into_owned();
        let mut seen = book.seen.get(&name).copied().unwrap_or_default();
        if seen.read == record.size {
            continue;
        }
        if seen.read > record.size {
            book.seen.insert(name, Seen { read: record.size, ..Seen::default() });
            continue;
        }
        let Ok(mut file) = File::open(&record.path) else { continue };
        if file.seek(SeekFrom::Start(seen.read)).is_err() {
            continue;
        }
        let (mut at, mut long, mut more) = (seen.read, false, true);
        line.clear();
        while more {
            let got = match file.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(got) => got,
            };
            let mut rest = &chunk[..got];
            while let Some(end) = memchr::memchr(b'\n', rest) {
                if !long && line.len() + end <= MAX_LINE {
                    line.extend_from_slice(&rest[..end]);
                    one(book, record.program, &line, &mut seen);
                }
                at += end as u64 + 1;
                seen.read = at;
                line.clear();
                long = false;
                rest = &rest[end + 1..];
            }
            at += rest.len() as u64;
            if !long && line.len() + rest.len() <= MAX_LINE {
                line.extend_from_slice(rest);
            } else {
                long = true;
                line.clear();
            }
            more = go_on(got as u64);
        }
        book.seen.insert(name, seen);
        if !more {
            return false;
        }
    }
    true
}

fn one(book: &mut Book, program: &str, line: &[u8], seen: &mut Seen) {
    if program == "codex" {
        if let Some((said, sum)) = codex_line(line, seen.sum) {
            seen.sum = sum;
            book.add(day_of(said.at), program, said.used);
        }
    } else if let Some(said) = claude_line(line).filter(|said| said.mark != seen.mark) {
        seen.mark = said.mark;
        book.add(day_of(said.at), program, said.used);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{day_from, Used};
    use std::io::Write;

    fn answer(id: &str, day: &str, out: u64) -> String {
        format!("{{\"type\":\"assistant\",\"timestamp\":\"{day}T12:00:00Z\",\"message\":{{\"id\":\"{id}\",\"usage\":{{\"input_tokens\":1,\"output_tokens\":{out}}}}}}}\n")
    }

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
    }

    struct Home(PathBuf);
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_record_is_read_once_and_later_only_what_was_added() {
        let home = Home(std::env::temp_dir().join(format!("lico_usage_{}", lico_util::random::random_hex(6))));
        let (main, sub) = (home.0.join("projects/p/a.jsonl"), home.0.join("projects/p/a/subagents/agent-1.jsonl"));
        put(&main, &(answer("m1", "2026-12-26", 5) + &answer("m1", "2026-12-26", 5) + "not json\n" + &answer("m2", "2026-12-26", 7)));
        put(&sub, &answer("s1", "2026-12-26", 100));
        put(&home.0.join("projects/p/notes.txt"), "no record\n");
        let homes = [("claude", home.0.clone())];
        let (mut book, day) = (Book::default(), day_from("2026-12-26").unwrap());
        let mut read = 0;
        assert!(count(&mut book, &records(&homes, 0), &mut |n| { read += n; true }));
        let (whole, sum) = (read, |b: &Book| b.between(day - 1, day + 2)["claude"]);
        assert_eq!((sum(&book), whole), (Used { fresh: 3, again: 0, out: 112 }, std::fs::metadata(&main).unwrap().len() + std::fs::metadata(&sub).unwrap().len()), "an answer on two lines is one");

        let (half, end) = (answer("m3", "2026-12-26", 1000), answer("m2", "2026-12-26", 7));
        put(&main, &(end + &half[..40]));
        read = 0;
        assert!(count(&mut book, &records(&homes, 0), &mut |n| { read += n; true }));
        assert_eq!(sum(&book).out, 112, "the answer it ended with stands there again, and a line without its end waits");
        assert!(read < 400, "{read}");
        put(&main, &half[40..]);
        assert!(count(&mut book, &records(&homes, 0), &mut |_| true));
        assert_eq!(sum(&book).out, 1112);

        std::fs::write(&main, answer("m9", "2026-12-26", 50)).unwrap();
        assert!(count(&mut book, &records(&homes, 0), &mut |_| true));
        assert_eq!(sum(&book).out, 1112, "a record that became shorter was counted");
        assert_eq!(records(&homes, u64::MAX), [], "none is so new");
    }

    #[test]
    fn a_line_that_is_too_long_is_passed_over_and_a_count_that_is_told_to_stop_goes_on_later() {
        let home = Home(std::env::temp_dir().join(format!("lico_usage_{}", lico_util::random::random_hex(6))));
        let file = home.0.join("sessions/2026/12/26/rollout-a.jsonl");
        let sum = |n: u64| format!("{{\"timestamp\":\"2026-12-26T12:00:00Z\",\"payload\":{{\"type\":\"token_count\",\"info\":{{\"total_token_usage\":{{\"input_tokens\":{n},\"output_tokens\":{n}}}}}}}}}\n");
        put(&file, &sum(10));
        put(&file, &(sum(7).trim_end().to_string() + &"x".repeat(MAX_LINE) + "\n"));
        put(&file, &sum(25));
        let homes = [("codex", home.0.clone())];
        let (mut book, day) = (Book::default(), day_from("2026-12-26").unwrap());
        let mut asked = 0;
        assert!(!count(&mut book, &records(&homes, 0), &mut |_| { asked += 1; asked < 3 }));
        assert_eq!(book.between(day - 1, day + 2)["codex"].out, 10);
        assert!(count(&mut book, &records(&homes, 0), &mut |_| true));
        assert_eq!(book.between(day - 1, day + 2)["codex"], Used { fresh: 25, again: 0, out: 25 });
    }
}

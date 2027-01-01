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
    assert_eq!((sum(&book), whole), (Used { fresh: 3, again: 0, out: 112, cache_write: 0 }, std::fs::metadata(&main).unwrap().len() + std::fs::metadata(&sub).unwrap().len()), "an answer on two lines is one");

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
    assert_eq!(book.between(day - 1, day + 2)["codex"], Used { fresh: 25, again: 0, out: 25, cache_write: 0 });
}

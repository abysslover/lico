//! The contract of `lico-usage` (SPEC.md), through the public names only. The records are written here; no real one is read.

use lico_usage::{count, day_from, records, Book, Used};

#[test]
fn what_the_records_of_two_programs_say_is_one_book_that_is_kept_and_taken_up_again() {
    let dir = std::env::temp_dir().join(format!("lico_usage_contract_{}", std::process::id()));
    let (claude, codex, file) = (dir.join("claude"), dir.join("codex"), dir.join("usage.json"));
    std::fs::create_dir_all(claude.join("projects/p")).unwrap();
    std::fs::create_dir_all(codex.join("archived_sessions")).unwrap();
    let line = |id: &str| format!("{{\"type\":\"assistant\",\"timestamp\":\"2026-12-26T12:00:00Z\",\"message\":{{\"id\":\"{id}\",\"usage\":{{\"input_tokens\":2,\"cache_read_input_tokens\":30,\"output_tokens\":4}}}}}}\n");
    std::fs::write(claude.join("projects/p/one.jsonl"), line("a")).unwrap();
    std::fs::write(codex.join("archived_sessions/two.jsonl"), "{\"timestamp\":\"2026-12-26T12:00:00Z\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"input_tokens\":9,\"cached_input_tokens\":3,\"output_tokens\":1}}}}\n").unwrap();
    let homes = [("claude", claude.clone()), ("codex", codex)];
    let mut book = Book::default();
    assert!(count(&mut book, &records(&homes, 0), &mut |_| true));
    book.save(&file).unwrap();
    std::fs::write(claude.join("projects/p/one.jsonl"), line("a") + &line("b")).unwrap();
    let mut later = Book::load(&file);
    assert!(count(&mut later, &records(&homes, 0), &mut |_| true));
    let day = day_from("2026-12-26").unwrap();
    let used = later.between(day - 1, day + 1);
    assert_eq!((used["claude"], used["codex"]), (Used { fresh: 4, again: 60, out: 8, cache_write: 0 }, Used { fresh: 6, again: 3, out: 1, cache_write: 0 }));
    std::fs::remove_dir_all(&dir).unwrap();
}

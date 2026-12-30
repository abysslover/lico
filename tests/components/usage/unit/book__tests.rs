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

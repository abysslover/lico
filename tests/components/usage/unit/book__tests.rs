use super::*;

#[test]
fn a_book_comes_back_as_it_was_written_and_a_damaged_one_is_begun_anew() {
    let dir = std::env::temp_dir().join(format!("lico_usage_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("usage.json");
    assert_eq!(Book::load(&file), Book::default());
    let mut book = Book::default();
    book.add(20_814, "claude", Used { fresh: 10, again: 2, out: 3, cache_write: 4 });
    book.add(20_814, "claude", Used { fresh: 1, again: 0, out: 0, cache_write: 2 });
    book.add(20_813, "codex", Used { fresh: 9, again: 9, out: 9, cache_write: 0 });
    book.seen.insert("/a b/c.jsonl".into(), Seen { read: 77, mark: u64::MAX, sum: Used { fresh: 4, again: 5, out: 6, cache_write: 3 } });
    book.save(&file).unwrap();
    let raw: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(raw["version"], json!(2));
    assert_eq!(raw["days"]["2026-12-27"]["claude"], json!([11, 2, 3, 6]), "4-element array when cache_write > 0");
    assert_eq!(raw["days"]["2026-12-26"]["codex"], json!([9, 9, 9]), "3-element array when cache_write == 0");
    assert_eq!(raw["records"]["/a b/c.jsonl"], json!([77, u64::MAX, 4, 5, 6, 3]), "6-element record entry");
    assert_eq!(Book::load(&file), book);
    assert_eq!(book.between(20_814, 20_814), BTreeMap::from([("claude".to_string(), Used { fresh: 11, again: 2, out: 3, cache_write: 6 })]));
    assert_eq!(book.between(20_800, 20_813).keys().collect::<Vec<_>>(), ["codex"]);
    for damaged in [
        "{",
        "{\"version\":1,\"days\":{},\"records\":{}}",
        "{\"version\":3,\"days\":{},\"records\":{}}",
        "{\"version\":2,\"days\":{\"today\":{}},\"records\":{}}",
    ] {
        std::fs::write(&file, damaged).unwrap();
        assert_eq!(Book::load(&file), Book::default(), "{damaged}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn v1_usage_turns_file_is_preserved_and_upgraded_without_wiping_history() {
    let dir = std::env::temp_dir().join(format!("lico_usage_v1_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir(&dir).unwrap();
    let v1 = json!({
        "version": 1,
        "days": {
            "2026-12-20": {"agy": [100, 200, 30], "local": [50, 0, 10]}
        },
        "records": {}
    });
    std::fs::write(dir.join(TURNS), v1.to_string()).unwrap();
    let before = turns(&dir);
    let old_day = day_from("2026-12-20").unwrap();
    assert_eq!(before[&old_day]["agy"], Used { fresh: 100, again: 200, out: 30, cache_write: 0 });
    assert_eq!(before[&old_day]["local"], Used { fresh: 50, again: 0, out: 10, cache_write: 0 });
    turn_used(&dir, "agy", Used { fresh: 10, again: 5, out: 2, cache_write: 0 });
    let after = turns(&dir);
    assert_eq!(after[&old_day]["agy"], Used { fresh: 100, again: 200, out: 30, cache_write: 0 }, "prior day history stays intact");
    assert_eq!(after[&old_day]["local"], Used { fresh: 50, again: 0, out: 10, cache_write: 0 });
    let upgraded: Value = serde_json::from_slice(&std::fs::read(dir.join(TURNS)).unwrap()).unwrap();
    assert_eq!(upgraded["version"], json!(2));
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
            s.spawn(move || turn_used(dir, program, Used { fresh: 10, again: 5, out: 1, cache_write: 0 }));
        }
    });
    let mut sums: BTreeMap<String, Used> = BTreeMap::new();
    for (program, used) in turns(&dir).into_values().flatten() {
        sums.entry(program).or_default().add(used); // (a run over midnight has two days)
    }
    assert_eq!(sums, BTreeMap::from([("agy".to_string(), Used { fresh: 30, again: 15, out: 3, cache_write: 0 }), ("local".to_string(), Used { fresh: 10, again: 5, out: 1, cache_write: 0 })]));
    std::fs::remove_dir_all(&dir).unwrap();
}

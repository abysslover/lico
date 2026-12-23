//! The word search of the records kept on another computer, with the stand-in for `ssh` of `ssh_record`'s tests: the far end runs here, in a home of its own.

use super::*;
use crate::ssh_record::tests::Far;
use std::os::unix::fs::PermissionsExt;

const A: &str = "s00000000000000aa";
const B: &str = "s00000000000000bb";
const C: &str = "s00000000000000cc";

fn line(kind: &str, text: &str) -> String {
    format!("{}\n", json!({"v": 1, "t": kind, "text": text, "at": 1_700_000_000u64}))
}

fn record(far: &Far, name: &str, sayings: &[(&str, &str)], at: i64) {
    let lines: String = sayings.iter().map(|(kind, text)| line(kind, text)).collect();
    far.with_record(name, lines.as_bytes(), 0o600);
    aged(far, name, at);
}

fn aged(far: &Far, name: &str, secs: i64) {
    let done = std::process::Command::new("touch").arg("-d").arg(format!("@{secs}")).arg(far.record(name)).status().unwrap();
    assert!(done.success());
}

fn note(far: &Far, name: &str, text: &str) {
    let path = far.folder().join(format!("{name}.about"));
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// The place a page starts after the record `name`.
fn place(name: &str) -> String {
    format!("local:{name}")
}

/// A search of the kept records alone, the page after the record `after`.
fn asked(far: &Far, words: &[&str], limit: usize, after: Option<&str>) -> Result<Search, &'static str> {
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    find(&far.shared, "far", "local", &Ask { words: &words, accounts: &[], limit, after: after.map(place).as_deref() })
}

fn within(far: &Far, words: &[String], after: Option<&str>, bounds: Bounds) -> Search {
    find_within(&far.shared, "far", "local", &Ask { words, accounts: &[], limit: 5, after: after.map(place).as_deref() }, bounds).unwrap()
}

fn kept(found: &Found) -> &Kept {
    match &found.source {
        Source::Kept(kept) => kept,
        Source::Theirs(theirs) => panic!("a conversation of {} where a kept record was expected", theirs.program),
    }
}

fn names(search: &Search) -> Vec<&str> {
    search.found.iter().map(|f| kept(f).name.as_str()).collect()
}

#[test]
fn a_word_is_found_in_what_the_person_or_the_model_said_and_every_word_must_be_in_one_saying() {
    let far = Far::new("");
    assert_eq!(asked(&far, &["kiwi"], 5, None), Ok(Search::default()), "a computer that keeps none");
    let tool = format!("{}\n", json!({"v": 1, "t": "tool", "call_id": "c1", "name": "run", "content": "marmalade from a tool"}));
    let nobody = [line("tool", "quince in a text of a tool line"), line("notice", "quince said by nobody")].concat(); // kinds no program writes with a text today
    let lines = [line("user", "Remember the number 42"), line("assistant", "I will remember 42."), tool, nobody, line("user", "and the WORD Kiwi")].concat();
    far.with_record(A, lines.as_bytes(), 0o600);
    let found = asked(&far, &["kiwi"], 5, None).unwrap();
    assert_eq!((names(&found), found.looked, found.matched, found.cut, found.more), (vec![A], 1, 1, None, false));
    let hit = &found.found[0];
    assert_eq!((hit.key.as_str(), hit.by_head, kept(hit).bytes, &kept(hit).about, kept(hit).first.as_str()), (place(A).as_str(), false, lines.len() as u64, &None, "Remember the number 42"));
    assert_eq!(hit.said, vec![Said { user: true, text: "and the WORD Kiwi".into(), cut_before: false, whole: true, start: String::new() }], "the letters of the saying are as they were said");
    let two = asked(&far, &["42", "remember"], 5, None).unwrap();
    assert_eq!(two.found[0].said.iter().map(|s| (s.user, s.text.as_str())).collect::<Vec<_>>(), vec![(false, "I will remember 42."), (true, "Remember the number 42")], "the newest first");
    assert_eq!(names(&asked(&far, &["marmalade"], 5, None).unwrap()), Vec::<&str>::new(), "a line of a tool is no saying");
    assert_eq!(names(&asked(&far, &["quince"], 5, None).unwrap()), Vec::<&str>::new(), "only the person and the model say something, whatever fields another line has");
    let apart = asked(&far, &["kiwi", "42"], 5, None).unwrap();
    assert_eq!((names(&apart), apart.looked, apart.matched), (Vec::<&str>::new(), 1, 0), "the words are in two sayings, in none together");
}

#[test]
fn the_title_and_the_folder_find_a_chat_and_so_do_korean_words_and_letters_of_another_case() {
    let far = Far::new("");
    record(&far, A, &[("user", "first words of a"), ("assistant", "an answer")], 1_700_000_300);
    record(&far, B, &[("user", "\u{c548}\u{b155}, \u{c11c}\u{c6b8}\u{c758} \u{b0a0}\u{c528}"), ("assistant", "\u{b9d1}\u{c74c}")], 1_700_000_200);
    record(&far, C, &[("user", "\u{39f}\u{394}\u{39f}\u{3a3} and \u{130}stanbul")], 1_700_000_100);
    note(&far, A, r#"{"cwd":"/srv/work","title":"Numbers"}"#);
    let by_note = asked(&far, &["numbers", "srv"], 5, None).unwrap();
    assert_eq!((names(&by_note), by_note.found[0].by_head, by_note.found[0].said.len()), (vec![A], true, 0), "a word of the title and one of the folder together");
    assert_eq!(kept(&by_note.found[0]).about.as_ref().and_then(|a| a.get("title")).and_then(Value::as_str), Some("Numbers"));
    assert_eq!(names(&asked(&far, &["first", "words"], 5, None).unwrap()), vec![A], "the saying holds them, whatever the title is");
    let korean = asked(&far, &["\u{c11c}\u{c6b8}"], 5, None).unwrap();
    assert_eq!((names(&korean), korean.found[0].by_head), (vec![B], true), "with no note the first words are the title");
    assert_eq!(korean.found[0].said[0].text, "\u{c548}\u{b155}, \u{c11c}\u{c6b8}\u{c758} \u{b0a0}\u{c528}");
    for folded in ["\u{3bf}\u{3b4}\u{3bf}\u{3c3}", "istanbul"] {
        assert_eq!(names(&asked(&far, &[folded], 5, None).unwrap()), vec![C], "{folded}: one character for one, as this computer folds");
    }
}

#[test]
fn the_newest_come_first_and_a_page_goes_on_after_the_last_one_named() {
    let far = Far::new("");
    for (name, at) in [(B, 1_700_000_200), (A, 1_700_000_300), (C, 1_700_000_100)] {
        record(&far, name, &[("user", "an apple a day")], at);
    }
    let first = asked(&far, &["apple"], 1, None).unwrap();
    assert_eq!((names(&first), first.looked, first.matched, first.last.clone(), first.more), (vec![A], 3, 3, Some(place(C)), false), "one in full, all three counted");
    let second = asked(&far, &["apple"], 1, Some(A)).unwrap();
    assert_eq!((names(&second), second.looked, second.matched), (vec![B], 2, 2));
    let end = asked(&far, &["apple"], 1, Some(C)).unwrap();
    assert_eq!((names(&end), end.looked, end.matched, end.last.clone(), end.more), (Vec::<&str>::new(), 0, 0, Some(place(C)), false), "the place asked for is the place still");
    assert_eq!(asked(&far, &["apple"], 1, Some("s0000000000000gone")), Err("record_not_found"), "the page is gone");
    for (words, limit, after) in [(&[][..], 1, None), (&[""][..], 1, None), (&["a"][..], 0, None), (&["a"][..], HITS_MAX + 1, None), (&["a"][..], 1, Some("../x"))] {
        assert_eq!(asked(&far, words, limit, after), Err("bad_request"), "{words:?} {limit} {after:?}: refused here, nothing is asked");
    }
}

#[test]
fn the_budget_and_the_time_end_a_page_where_the_next_one_goes_on_and_no_record_is_passed_over() {
    let far = Far::new("");
    let long = [line("user", &"filling ".repeat(200)), line("user", "the apple at the end")].concat();
    record(&far, A, &[("user", "an apple")], 1_700_000_300);
    far.with_record(B, long.as_bytes(), 0o600);
    aged(&far, B, 1_700_000_200);
    record(&far, C, &[("user", "an apple too")], 1_700_000_100);
    let words = vec!["apple".to_string()];
    let small = Bounds { secs: 5, budget: 1000 };
    let first = within(&far, &words, None, small);
    assert_eq!((names(&first), first.looked, first.cut, first.last.clone(), first.more), (vec![A], 1, Some("budget"), Some(place(A)), true), "the long record would take the call over its budget");
    let second = within(&far, &words, Some(A), small);
    assert_eq!((names(&second), second.looked, second.cut, second.last.clone(), second.more), (vec![B], 1, Some("budget"), Some(place(B)), true), "the first record of a page is read whatever its size");
    let third = within(&far, &words, Some(B), small);
    assert_eq!((names(&third), third.cut, third.more), (vec![C], None, false));
    let none = Bounds { secs: 0, budget: READ_BUDGET };
    let late = within(&far, &words, None, none);
    assert_eq!((names(&late), late.looked, late.matched, late.cut, late.last.as_deref(), late.more), (Vec::<&str>::new(), 0, 0, Some("time"), None, true), "no time: nothing is said to have been looked at");
    let later = within(&far, &words, Some(A), none);
    assert_eq!((later.looked, later.cut, later.last.clone(), later.more), (0, Some("time"), Some(place(A)), true), "no time on a later page: it starts where it was asked to start, and can be asked again");
}

#[test]
fn the_words_go_on_the_standard_input_and_never_on_the_command_line() {
    let far = Far::new("printf '%s' \"$last\" > \"$HOME/../started\"");
    record(&far, A, &[("user", "the word is pomegranate-7731")], 1_700_000_300);
    assert_eq!(names(&asked(&far, &["pomegranate-7731"], 5, None).unwrap()), vec![A]);
    let started = std::fs::read_to_string(far.dir.join("started")).unwrap();
    assert!(started.contains("python3 -I -c") && started.contains("LICO_KEPT"), "the command line of the far end was kept: {} bytes", started.len());
    assert!(!started.contains("pomegranate"), "others on that computer can read a command line");
}

#[test]
fn a_link_a_loose_record_and_a_folder_open_to_others_are_not_read() {
    let far = Far::new("");
    record(&far, A, &[("user", "an apple")], 1_700_000_300);
    far.with_record(B, line("user", "an apple open to all").as_bytes(), 0o644);
    let outside = far.dir.join("outside.jsonl");
    std::fs::write(&outside, line("user", "an apple outside")).unwrap();
    std::fs::set_permissions(&outside, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&outside, far.record(C)).unwrap();
    std::fs::write(far.folder().join("Not A Name.jsonl"), line("user", "an apple under no name")).unwrap();
    let found = asked(&far, &["apple"], 5, None).unwrap();
    assert_eq!((names(&found), found.looked, found.matched), (vec![A], 1, 1));
    std::fs::set_permissions(far.folder(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(asked(&far, &["apple"], 5, None), Err("record_refused"), "a folder others can read is refused whole");
}

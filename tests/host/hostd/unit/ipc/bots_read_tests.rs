//! Unit tests for conversation word search (`bots_read.rs`): title/saying matching, redaction, read caps, deadlines, and FM-index narrowing.

use super::*;
use lico_records::Said;
use lico_search::hist_corpus::Stamp;
use std::time::Duration;

const T0: u64 = 1_795_000_000;

pub(super) fn item(provider: &str, id: &str, cwd: Option<&str>, title: &str, at: u64) -> ChatItem {
    ChatItem {
        provider: provider.into(),
        provider_session: id.into(),
        account: None,
        account_label: None,
        ssh_host: None,
        cwd: cwd.map(str::to_string),
        global: false,
        title: title.into(),
        updated_at: at,
        open_session: None,
        open_state: None,
        file: None,
        turns: None,
        recorded: true,
        live: None,
        subagents: 0,
        deleted: false,
    }
}

pub(super) fn said(user: bool, text: &str) -> Said {
    Said { user, text: text.into(), at: Some(T0) }
}

pub(super) fn found(id: &str, said: Vec<Said>) -> Found {
    Found { program: "claude", id: id.into(), versions: Vec::new(), folder: Some("/work/proj".into()), title: None, said, left_out: 0, skipped: 0 }
}

pub(super) fn terms(query: &str) -> Terms {
    Terms::parse(query).unwrap()
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

const NEVER: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal> = &|_, _| panic!("the record of this conversation was read");

#[test]
fn a_handle_names_the_program_the_conversation_and_an_account_of_lico() {
    let own = item("claude", "abc-123", Some("/w"), "t", 1);
    assert_eq!(handle_of(&own), "claude:abc-123");
    let mut native = item("codex", "r1", Some("/w"), "t", 1);
    native.account = Some(crate::native::CODEX_ID.to_string());
    assert_eq!(handle_of(&native), "codex:r1", "the program's own home needs no account in its name");
    let mut held = item("claude", "abc-123", Some("/w"), "t", 1);
    held.account = Some("a1b2c3d4e5f6".into());
    assert_eq!(handle_of(&held), "claude:abc-123@a1b2c3d4e5f6");
}

#[test]
fn a_conversation_is_found_by_its_title_without_its_record_being_read() {
    let items = [item("claude", "a", Some("/w"), "Fix the Build Script", T0)];
    let out = search_chats(&items, &terms("build FIX"), 10, later(), &[], NEVER);
    assert_eq!((out.matched, out.looked, out.read, out.passed, out.cut), (1, 1, 0, 0, None));
    assert_eq!((out.hits[0].handle.as_str(), out.hits[0].title.as_str(), out.hits[0].said.as_deref()), ("claude:a", "Fix the Build Script", None));
}

#[test]
fn a_conversation_is_found_by_one_saying_that_holds_every_word_and_the_newest_such_saying_is_shown() {
    let record = found("a", vec![said(true, "the cache is stale, the build fails"), said(false, "it builds now"), said(true, "cache the build output again"), said(false, "done")]);
    let items = [item("claude", "a", Some("/w"), "chat", T0)];
    let read = |_: &ChatItem, _: Way| Ok(record.clone());
    let out = search_chats(&items, &terms("cache build"), 10, later(), &[], &read);
    assert_eq!((out.matched, out.read), (1, 1));
    assert_eq!(out.hits[0].said.as_deref(), Some("person: cache the build output again"), "the newest saying that holds both words, with who said it");
    let split = search_chats(&items, &terms("stale again"), 10, later(), &[], &read);
    assert_eq!(split.matched, 0, "the words are in two sayings, so no saying holds them all");
}

#[test]
fn a_value_after_a_secret_word_in_a_conversation_is_neither_shown_nor_asked_for() {
    let record = found("a", vec![said(true, "the password: hunter2 is what the server takes"), said(false, "noted")]);
    let items = [item("claude", "a", Some("/w"), "chat", T0)];
    let read = |_: &ChatItem, _: Way| Ok(record.clone());
    assert_eq!(search_chats(&items, &terms("hunter2"), 10, later(), &[], &read).matched, 0, "the value cannot be asked for");
    let out = search_chats(&items, &terms("password"), 10, later(), &[], &read);
    assert_eq!(out.matched, 1);
    let line = out.hits[0].said.as_deref().unwrap();
    assert!(line.contains("<hidden>") && !line.contains("hunter2"), "{line}");
    let titled = [item("claude", "t", Some("/w"), "the password: hunter3 for the server", T0)];
    let nothing_said = |_: &ChatItem, _: Way| Ok(found("t", Vec::new()));
    assert_eq!(search_chats(&titled, &terms("hunter3"), 10, later(), &[], &nothing_said).matched, 0, "the value in a title cannot be asked for either");
    let out = search_chats(&titled, &terms("password"), 10, later(), &[], NEVER);
    assert_eq!(out.matched, 1);
    let title = out.hits[0].title.as_str();
    assert!(title.contains("<hidden>") && !title.contains("hunter3"), "{title}");
}

#[test]
fn only_the_newest_conversations_are_read_and_the_rest_are_looked_at_by_title() {
    let items: Vec<ChatItem> = (0..CHATS_READ + 7).map(|n| item("claude", &format!("c{n}"), Some("/w"), if n == CHATS_READ + 3 { "needle in the title" } else { "chat" }, T0 - n as u64)).collect();
    let reads = std::cell::Cell::new(0usize);
    let read = |_: &ChatItem, _: Way| {
        reads.set(reads.get() + 1);
        Ok(found("x", vec![said(true, "nothing here")]))
    };
    let out = search_chats(&items, &terms("needle"), 10, later(), &[], &read);
    assert_eq!((reads.get(), out.read, out.looked, out.matched), (CHATS_READ, CHATS_READ, CHATS_READ + 7, 1));
    assert_eq!((out.titles_only, out.ruled_out), (6, 0));
}

#[test]
fn a_record_that_cannot_be_read_is_counted_and_passed_over_and_does_not_consume_the_plain_read_cap() {
    let items = [item("claude", "a", Some("/w"), "chat", T0), item("claude", "b", Some("/w"), "chat", T0 - 1), item("codex", "c", Some("/w"), "chat", T0 - 2)];
    let read = |it: &ChatItem, _: Way| match it.provider_session.as_str() {
        "a" => Err(Refusal::TooLarge),
        "b" => Err(Refusal::UnknownVersion { program: "claude", version: "9.9".into() }),
        _ => Ok(found("c", vec![said(false, "the answer is in the cache")])),
    };
    let out = search_chats(&items, &terms("cache"), 10, later(), &[], &read);
    assert_eq!((out.looked, out.read, out.passed, out.matched), (3, 3, 2, 1));

    let many: Vec<ChatItem> = (0..CHATS_READ + 50).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let read_many = |it: &ChatItem, _: Way| {
        let n: usize = it.provider_session[1..].parse().unwrap();
        if n < CHATS_READ + 5 {
            Err(Refusal::Unreadable)
        } else if n == CHATS_READ + 10 {
            Ok(found(&it.provider_session, vec![said(false, "needle found past unreadable prefix")]))
        } else {
            Ok(found(&it.provider_session, vec![said(false, "other")]))
        }
    };
    let out = search_chats(&many, &terms("needle"), 10, later(), &[], &read_many);
    assert_eq!((out.passed, out.matched, out.titles_only), (CHATS_READ + 5, 1, 5));
}

#[test]
fn the_time_ends_the_search_and_says_so() {
    let items = [item("claude", "a", Some("/w"), "chat", T0)];
    let out = search_chats(&items, &terms("chat"), 10, Instant::now() - Duration::from_secs(1), &[], NEVER);
    assert_eq!((out.looked, out.matched, out.cut), (0, 0, Some("time")));
}

#[test]
fn the_limit_cuts_the_hits_and_matched_says_how_many_there_were() {
    let items: Vec<ChatItem> = (0..5).map(|n| item("claude", &format!("c{n}"), Some("/w"), "build notes", T0 - n)).collect();
    let out = search_chats(&items, &terms("build"), 2, later(), &[], NEVER);
    assert_eq!((out.hits.len(), out.matched), (2, 5));
    assert_eq!(out.hits.iter().map(|h| h.handle.as_str()).collect::<Vec<_>>(), ["claude:c0", "claude:c1"]);
}

type ReadLog = std::cell::RefCell<Vec<(String, Way)>>;

fn logged_read<'a>(log: &'a ReadLog, said_of: impl Fn(&str) -> Vec<Said> + 'a) -> impl Fn(&ChatItem, Way) -> Result<Found, Refusal> + 'a {
    move |it: &ChatItem, way: Way| {
        log.borrow_mut().push((it.provider_session.clone(), way));
        Ok(found(&it.provider_session, said_of(&it.provider_session)))
    }
}

#[test]
fn a_conversation_the_index_rules_out_is_not_read_and_a_title_still_finds_it() {
    let items = [item("claude", "a", Some("/w"), "chat", T0), item("claude", "b", Some("/w"), "the cache notes", T0 - 1), item("claude", "c", Some("/w"), "chat", T0 - 2)];
    let log = ReadLog::default();
    let read = logged_read(&log, |_| vec![said(true, "the cache is here")]);
    let out = search_chats(&items, &terms("cache"), 10, later(), &[Way::Skip, Way::Skip, Way::Plain], &read);
    assert_eq!((out.looked, out.read, out.ruled_out, out.matched, out.titles_only, out.passed), (3, 1, 1, 2, 0, 0));
    assert_eq!(*log.borrow(), [("c".to_string(), Way::Plain)]);
    let handles: Vec<&str> = out.hits.iter().map(|h| h.handle.as_str()).collect();
    assert_eq!(handles, ["claude:b", "claude:c"]);
}

#[test]
fn a_conversation_the_index_names_is_read_in_depth_and_does_not_use_up_the_newest_forty() {
    let said_of = |_: &str| vec![said(false, "nothing to see")];
    let items: Vec<ChatItem> = (0..CHATS_READ + 7).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let ways: Vec<Way> = (0..items.len()).map(|n| if n >= CHATS_READ + 2 { Way::Deep } else { Way::Plain }).collect();
    let log = ReadLog::default();
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &logged_read(&log, said_of));
    assert_eq!((out.read, out.titles_only, out.ruled_out, out.looked), (CHATS_READ + 5, 2, 0, CHATS_READ + 7));
    assert_eq!(log.borrow().iter().filter(|(_, way)| *way == Way::Deep).count(), 5);
    let ways: Vec<Way> = (0..items.len()).map(|n| if n < 5 { Way::Deep } else { Way::Plain }).collect();
    let log = ReadLog::default();
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &logged_read(&log, said_of));
    assert_eq!((out.read, out.titles_only), (CHATS_READ + 5, 2));
    assert!(log.borrow().iter().take(5).all(|(_, way)| *way == Way::Deep) && log.borrow().iter().skip(5).all(|(_, way)| *way == Way::Plain));
}

#[test]
fn a_long_record_the_index_names_is_read_as_a_stream_and_one_left_for_the_budget_is_counted_and_still_found_by_its_title() {
    let items: Vec<ChatItem> = (0..CHATS_READ + 4).map(|n| item("claude", &format!("c{n}"), Some("/w"), if n == 1 { "the needle notes" } else { "chat" }, T0 - n as u64)).collect();
    let mut ways = vec![Way::Plain; items.len()];
    (ways[0], ways[1], ways[2]) = (Way::Huge { pieces: 0b10, left: 3 }, Way::Spent, Way::Spent);
    let log = ReadLog::default();
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &logged_read(&log, |id| vec![said(false, if id == "c0" { "a needle in a long record" } else { "nothing" })]));
    assert_eq!((out.huge, out.spent, out.pieces_left, out.read, out.titles_only, out.matched), (1, 1, 3, CHATS_READ + 1, 1, 2));
    assert_eq!(log.borrow().iter().filter(|(_, way)| matches!(way, Way::Huge { .. })).map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["c0"]);
    let handles: Vec<&str> = out.hits.iter().map(|h| h.handle.as_str()).collect();
    assert_eq!(handles, ["claude:c0", "claude:c1"]);
}

#[test]
fn a_long_record_whose_read_ends_at_the_deadline_is_left_unread_and_not_counted_as_read_and_the_call_ends_there_with_what_it_has() {
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let read = |it: &ChatItem, way: Way| -> Result<Found, Refusal> {
        if matches!(way, Way::Huge { .. }) {
            std::thread::sleep(Duration::from_millis(60));
            return Err(Refusal::Unreadable);
        }
        Ok(found(&it.provider_session, vec![said(false, "a needle")]))
    };
    let ways = [Way::Plain, Way::Huge { pieces: 1, left: 0 }, Way::Plain];
    let out = search_chats(&items, &terms("needle"), 10, Instant::now() + Duration::from_millis(30), &ways, &read);
    assert_eq!((out.read, out.passed, out.huge, out.spent, out.looked, out.cut, out.matched), (1, 0, 0, 1, 2, Some("time"), 1));
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &read);
    assert_eq!((out.read, out.passed, out.huge, out.spent, out.cut), (3, 1, 1, 0, None));
}

#[test]
fn a_conversation_known_to_be_too_long_is_not_tried_takes_none_of_the_forty_and_its_title_still_finds_it() {
    let items: Vec<ChatItem> = (0..CHATS_READ + 22).map(|n| item("claude", &format!("c{n}"), Some("/w"), if n == 1 { "the needle notes" } else { "chat" }, T0 - n as u64)).collect();
    let all_long = vec![Way::Long; items.len()];
    let out = search_chats(&items, &terms("needle"), 10, later(), &all_long, NEVER);
    assert_eq!((out.too_long, out.read, out.titles_only, out.ruled_out, out.matched), (CHATS_READ + 21, 0, 0, 0, 1));
    let ways: Vec<Way> = (0..items.len()).map(|n| if n < 20 { Way::Long } else { Way::Plain }).collect();
    let log = ReadLog::default();
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &logged_read(&log, |_| vec![said(true, "nothing here")]));
    assert_eq!((out.too_long, out.read, out.titles_only, out.looked, out.matched), (19, CHATS_READ, 2, CHATS_READ + 22, 1));
    assert!(log.borrow().iter().all(|(handle, way)| *way == Way::Plain && handle[1..].parse::<usize>().unwrap() >= 20));
}

fn composite_said(k: usize) -> Vec<String> {
    match k {
        69 | 60 | 3 => vec!["we talk about cache invalidation here".into(), format!("word{k}")],
        10 => vec!["the cache only".into(), format!("word{k}")],
        20 => vec!["invalidation only".into(), format!("word{k}")],
        _ => vec![format!("something else {k}"), format!("word{k}")],
    }
}

#[test]
fn with_the_index_a_search_finds_what_the_plain_search_finds_and_the_older_ones_it_could_not_reach() {
    let state = crate::handoff::Scratch::new("bots_read_hist");
    let items: Vec<ChatItem> = (0..70).rev().map(|k| item("claude", &format!("c{k}"), Some("/w"), "chat", T0 + k as u64)).collect();
    let number = |it: &ChatItem| it.provider_session[1..].parse::<usize>().unwrap();
    let stamp = |it: &ChatItem| Stamp { handle: handle_of(it), size: 100 + number(it) as u64, mtime_ns: (number(it) as i64 + 1) * 1_000_000_000 };
    let tune = HistTuning { unit_bytes: 300, young_ns: 2_000_000_000, spacing_ms: 0, min_new: 2, age_secs: 100, huge_bytes: 0 };
    let list: Vec<bots_chats::Candidate<usize>> = items.iter().enumerate().map(|(k, it)| bots_chats::Candidate { stamp: stamp(it), at: it.updated_at, item: k }).collect();
    let read_text = |k: &usize| bots_chats::Read::Text(lico_search::hist_corpus::doc_text(composite_said(number(&items[*k])).iter().map(String::as_str)).unwrap());
    let restamp = |k: &usize| Some(stamp(&items[*k]));
    let manifest = bots_chats::build_now(&state.0, &tune, 1_000_000_000_000, list, &read_text, &restamp, &|| false).unwrap();
    assert!(manifest.units.len() > 3 && manifest.docs() == 70);
    let stamps: Vec<Option<Stamp>> = items.iter().map(|it| Some(stamp(it))).collect();
    let mine: Vec<usize> = (0..items.len()).collect();
    let t = terms("cache invalidation");
    let plan = bots_chats::plan(&state.0, &stamps, &mine, &t, later(), &tune, 0);
    assert_eq!((plan.note.state, plan.note.covered, plan.note.uncovered, plan.note.unusable), ("fresh", 70, 0, 0));
    let read = |it: &ChatItem, _: Way| Ok(found(&it.provider_session, composite_said(number(it)).iter().map(|s| said(true, s)).collect()));
    let with = search_chats(&items, &t, 30, later(), &plan.ways, &read);
    let without = search_chats(&items, &t, 30, later(), &[], &read);
    let handles = |c: &Chats| c.hits.iter().map(|h| h.handle.clone()).collect::<Vec<_>>();
    assert_eq!(handles(&without), ["claude:c69", "claude:c60"]);
    assert_eq!(handles(&with), ["claude:c69", "claude:c60", "claude:c3"]);
    for (a, b) in without.hits.iter().zip(&with.hits) {
        assert_eq!((&a.handle, &a.said, &a.title, a.at), (&b.handle, &b.said, &b.title, b.at));
    }
    assert!(with.ruled_out > 0 && with.read < without.read);
    assert_eq!(with.read + with.ruled_out + with.titles_only, with.looked);
    lico_search::hist_corpus::forget(&state.0);
}

#[test]
fn chats_text_and_history_json_summarize_index_and_limits() {
    let mut text = String::new();
    let mut cut = Vec::new();
    let chats = Chats {
        hits: vec![ChatHit { handle: "claude:abc-123".into(), at: T0, title: "the cache".into(), folder: Some("/work/proj".into()), account: None, open: None, said: Some("agent: the cache is cleared".into()), sort: Sort::Main, gone: false, parent: None, parent_gone: false, context: None }],
        matched: 1,
        looked: 50,
        read: CHATS_READ,
        passed: 2,
        ruled_out: 4,
        too_long: 3,
        huge: 1,
        spent: 2,
        pieces_left: 0,
        titles_only: 10,
        cut: None,
        history: Some(HistNote { state: "partial", ready: true, covered: 40, uncovered: 10, unread: 3, unusable: 2, late: 1, failed: Some("cancelled") }),
    };
    chats_text(&chats, 0, &mut text, &mut cut);
    assert!(text.contains("4 ruled out by the index, 3 too long to read, 1 of them long records read in depth, 2 long records left unread)"), "{text}");
    assert!(text.contains("history: partial (40 conversations in it, 3 of them not read, 10 not in it); 2 of its parts could not be used; 1 of its parts were not reached in time; the last build ended with cancelled"), "{text}");
    assert!(text.contains("claude:abc-123 2026-11-18 11:06 \"the cache\" (/work/proj) - agent: the cache is cleared"), "{text}");
    assert_eq!(cut.len(), 2, "{cut:?}");

    assert!(history_json(None).is_null());
    assert_eq!(history_json(chats.history.as_ref()), json!({"state": "partial", "ready": true, "covered": 40, "uncovered": 10, "unread": 3, "unusable": 2, "late": 1, "failed": "cancelled"}));
}

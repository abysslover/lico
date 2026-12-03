//! `bot.find` and `bot.session` (M25-P28c): the rules of the search of conversations and of the page of one, tried on lists and records made here (the list of a real host is the Chats list's own,
//! tried in `chats`; the whole way through a host, with the programs' doubles and a record in a private home, is in `tests/test_bot_librarian.py`).

use super::*;
use crate::hist_corpus::Stamp;
use crate::records::Said;
use crate::transfer::tests::world;
use std::sync::Mutex;

const T0: u64 = 1_795_000_000;

/// The searches of the files and the commits share the process's places (`FINDING`): the tests that fill or use them take turns.
static TURNS: Mutex<()> = Mutex::new(());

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

pub(super) fn bot(dir: &str) -> Bot {
    Bot { id: "0123456789ab".into(), dir: dir.into(), session: "s1".into(), program: "claude".into(), created_at: 0, paused: false, origin: None, pinned_at: 0 }
}

pub(super) fn terms(query: &str) -> Terms {
    Terms::parse(query).unwrap()
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

const NEVER: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal> = &|_, _| panic!("the record of this conversation was read");

#[test]
fn a_folder_is_inside_another_by_whole_names() {
    for (dir, folder, inside) in [
        ("/a/b", "/a/b", true),
        ("/a/b", "/a/b/", true),
        ("/a/b/", "/a/b/c/d", true),
        ("/a/b", "/a/bc", false),
        ("/a/b", "/a", false),
        ("/a/b", "/x/a/b", false),
        ("/", "/anything/at/all", true),
        ("/a/b", "", false),
    ] {
        assert_eq!(within(dir, folder), inside, "{dir} and {folder}");
    }
}

#[test]
fn a_handle_names_the_program_the_conversation_and_an_account_of_lico_and_is_read_back() {
    let own = item("claude", "abc-123", Some("/w"), "t", 1);
    assert_eq!(handle_of(&own), "claude:abc-123");
    let mut native = item("codex", "r1", Some("/w"), "t", 1);
    native.account = Some(crate::native::CODEX_ID.to_string());
    assert_eq!(handle_of(&native), "codex:r1", "the program's own home needs no account in its name");
    let mut held = item("claude", "abc-123", Some("/w"), "t", 1);
    held.account = Some("a1b2c3d4e5f6".into());
    assert_eq!(handle_of(&held), "claude:abc-123@a1b2c3d4e5f6");
    assert_eq!(parse_handle("claude:abc-123"), Some(("claude", "abc-123", None)));
    assert_eq!(parse_handle("agy:7f3a@a1b2c3d4e5f6"), Some(("agy", "7f3a", Some("a1b2c3d4e5f6"))));
    for bad in ["", "claude", "claude:", ":abc", "other:abc", "claude:../x", "claude:a/b", "claude:a b", "claude:abc@", "claude:abc@a b", "claude:-abc", "Claude:abc"] {
        assert_eq!(parse_handle(bad), None, "{bad:?}");
    }
    assert!(held_by(&held, Some("a1b2c3d4e5f6")) && !held_by(&held, None) && !held_by(&held, Some("a999")));
    assert!(held_by(&own, None) && held_by(&native, None) && !held_by(&own, Some("a1b2c3d4e5f6")));
}

#[test]
fn a_search_looks_in_the_files_the_commits_the_chats_or_all_three_and_nothing_else() {
    assert_eq!(Kinds::parse(None), Some(Kinds { files: true, commits: true, chats: true }));
    assert_eq!(Kinds::parse(Some("all")), Kinds::parse(None));
    assert_eq!(Kinds::parse(Some("files")), Some(Kinds { files: true, commits: false, chats: false }));
    assert_eq!(Kinds::parse(Some("commits")), Some(Kinds { files: false, commits: true, chats: false }));
    assert_eq!(Kinds::parse(Some("chats")), Some(Kinds { files: false, commits: false, chats: true }));
    assert_eq!(Kinds::parse(Some("Files")), None);
    assert_eq!(Kinds::parse(Some("")), None);
}

#[test]
fn only_the_conversations_held_in_the_folder_or_below_it_are_the_bots() {
    let all = vec![
        item("claude", "a", Some("/work/proj"), "t", 5),
        item("claude", "b", Some("/work/proj/sub/deeper"), "t", 4),
        item("claude", "c", Some("/work/project"), "t", 3),
        item("claude", "d", Some("/work"), "t", 2),
        item("claude", "e", None, "t", 1),
    ];
    let kept: Vec<String> = below(all, "/work/proj").into_iter().map(|it| it.provider_session).collect();
    assert_eq!(kept, ["a", "b"]);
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
    // the same in a title, which is searched and shown without its conversation being read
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
    assert_eq!((reads.get(), out.read, out.looked, out.matched), (CHATS_READ, CHATS_READ, CHATS_READ + 7, 1), "one that is older than the newest forty is found by its title");
    assert_eq!((out.titles_only, out.ruled_out), (6, 0), "the six older ones whose title does not hold the word were looked at by title only");
}

#[test]
fn a_record_that_cannot_be_read_is_counted_and_passed_over_and_the_search_goes_on() {
    let items = [item("claude", "a", Some("/w"), "chat", T0), item("claude", "b", Some("/w"), "chat", T0 - 1), item("codex", "c", Some("/w"), "chat", T0 - 2)];
    let read = |it: &ChatItem, _: Way| match it.provider_session.as_str() {
        "a" => Err(Refusal::TooLarge),
        "b" => Err(Refusal::UnknownVersion { program: "claude", version: "9.9".into() }),
        _ => Ok(found("c", vec![said(false, "the answer is in the cache")])),
    };
    let out = search_chats(&items, &terms("cache"), 10, later(), &[], &read);
    assert_eq!((out.looked, out.read, out.passed, out.matched), (3, 3, 2, 1));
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
    assert_eq!(out.hits.iter().map(|h| h.handle.as_str()).collect::<Vec<_>>(), ["claude:c0", "claude:c1"], "the newest first, as the list is");
}

/// What a read of a test was asked: the conversation and the way it was to be read.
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
    assert_eq!(*log.borrow(), [("c".to_string(), Way::Plain)], "only the one that was not ruled out was read");
    let handles: Vec<&str> = out.hits.iter().map(|h| h.handle.as_str()).collect();
    assert_eq!(handles, ["claude:b", "claude:c"], "the title is judged for every conversation, the ruled out ones too: the index speaks of the sayings");
}

#[test]
fn a_conversation_the_index_names_is_read_in_depth_and_does_not_use_up_the_newest_forty() {
    let said_of = |_: &str| vec![said(false, "nothing to see")];
    // the oldest ones are named: they are read after the newest forty were, and the two that are over the forty are looked at by title
    let items: Vec<ChatItem> = (0..CHATS_READ + 7).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let ways: Vec<Way> = (0..items.len()).map(|n| if n >= CHATS_READ + 2 { Way::Deep } else { Way::Plain }).collect();
    let log = ReadLog::default();
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &logged_read(&log, said_of));
    assert_eq!((out.read, out.titles_only, out.ruled_out, out.looked), (CHATS_READ + 5, 2, 0, CHATS_READ + 7));
    assert_eq!(log.borrow().iter().filter(|(_, way)| *way == Way::Deep).count(), 5, "all five named ones were read, told that they are named");
    // the newest ones are named: they do not use up the room of the others
    let ways: Vec<Way> = (0..items.len()).map(|n| if n < 5 { Way::Deep } else { Way::Plain }).collect();
    let log = ReadLog::default();
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &logged_read(&log, said_of));
    assert_eq!((out.read, out.titles_only), (CHATS_READ + 5, 2), "the forty are the forty of the ones that are not named");
    assert!(log.borrow().iter().take(5).all(|(_, way)| *way == Way::Deep) && log.borrow().iter().skip(5).all(|(_, way)| *way == Way::Plain));
}

#[test]
fn a_long_record_the_index_names_is_read_as_a_stream_and_one_left_for_the_budget_is_counted_and_still_found_by_its_title() {
    let items: Vec<ChatItem> = (0..CHATS_READ + 4).map(|n| item("claude", &format!("c{n}"), Some("/w"), if n == 1 { "the needle notes" } else { "chat" }, T0 - n as u64)).collect();
    let mut ways = vec![Way::Plain; items.len()];
    (ways[0], ways[1], ways[2]) = (Way::Huge { pieces: 0b10, left: 3 }, Way::Spent, Way::Spent);
    let log = ReadLog::default();
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &logged_read(&log, |id| vec![said(false, if id == "c0" { "a needle in a long record" } else { "nothing" })]));
    assert_eq!((out.huge, out.spent, out.pieces_left, out.read, out.titles_only, out.matched), (1, 1, 3, CHATS_READ + 1, 1, 2), "one long record was read (and three of its pieces were left), one was left (the other one that was left is found by its title, which asks for no read), and the forty plain ones were still read");
    assert_eq!(log.borrow().iter().filter(|(_, way)| matches!(way, Way::Huge { .. })).map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["c0"], "the one that was read was told that it is a long one");
    let handles: Vec<&str> = out.hits.iter().map(|h| h.handle.as_str()).collect();
    assert_eq!(handles, ["claude:c0", "claude:c1"], "the long record holds the word, and the one that was left is found by its title");
}

#[test]
fn a_long_record_whose_read_ends_at_the_deadline_is_left_unread_and_not_counted_as_read_and_the_call_ends_there_with_what_it_has() {
    let items: Vec<ChatItem> = (0..3).map(|n| item("claude", &format!("c{n}"), Some("/w"), "chat", T0 - n as u64)).collect();
    let read = |it: &ChatItem, way: Way| -> Result<Found, Refusal> {
        if matches!(way, Way::Huge { .. }) {
            std::thread::sleep(Duration::from_millis(60)); // the reader of a record stops at the deadline of its thread and says it could not read
            return Err(Refusal::Unreadable);
        }
        Ok(found(&it.provider_session, vec![said(false, "a needle")]))
    };
    let ways = [Way::Plain, Way::Huge { pieces: 1, left: 0 }, Way::Plain];
    let out = search_chats(&items, &terms("needle"), 10, Instant::now() + Duration::from_millis(30), &ways, &read);
    assert_eq!((out.read, out.passed, out.huge, out.spent, out.looked, out.cut, out.matched), (1, 0, 0, 1, 2, Some("time"), 1), "the one before was read; the long one is left unread, and the one after is not tried");
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &read);
    assert_eq!((out.read, out.passed, out.huge, out.spent, out.cut), (3, 1, 1, 0, None), "a long record that fails with time to spare is a record that could not be read, as before");
}

#[test]
fn a_conversation_known_to_be_too_long_is_not_tried_takes_none_of_the_forty_and_its_title_still_finds_it() {
    let items: Vec<ChatItem> = (0..CHATS_READ + 22).map(|n| item("claude", &format!("c{n}"), Some("/w"), if n == 1 { "the needle notes" } else { "chat" }, T0 - n as u64)).collect();
    let all_long = vec![Way::Long; items.len()];
    let out = search_chats(&items, &terms("needle"), 10, later(), &all_long, NEVER);
    assert_eq!((out.too_long, out.read, out.titles_only, out.ruled_out, out.matched), (CHATS_READ + 21, 0, 0, 0, 1), "none was read, and the one whose title holds the word is found");
    let ways: Vec<Way> = (0..items.len()).map(|n| if n < 20 { Way::Long } else { Way::Plain }).collect();
    let log = ReadLog::default();
    let out = search_chats(&items, &terms("needle"), 10, later(), &ways, &logged_read(&log, |_| vec![said(true, "nothing here")]));
    assert_eq!((out.too_long, out.read, out.titles_only, out.looked, out.matched), (19, CHATS_READ, 2, CHATS_READ + 22, 1), "the twenty long ones did not use up the newest forty of the others");
    assert!(log.borrow().iter().all(|(handle, way)| *way == Way::Plain && handle[1..].parse::<usize>().unwrap() >= 20), "only the others were read");
}

/// The sayings of conversation `k` of the composite test: three of the seventy say the two words in one saying, one says the first only, one the second only.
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
    let read_text = |k: &usize| bots_chats::Read::Text(crate::hist_corpus::doc_text(composite_said(number(&items[*k])).iter().map(String::as_str)).unwrap());
    let restamp = |k: &usize| Some(stamp(&items[*k]));
    let manifest = bots_chats::build_now(&state.0, &tune, 1_000_000_000_000, list, &read_text, &restamp, &|| false).unwrap();
    assert!(manifest.units.len() > 3 && manifest.docs() == 70, "{} units, {} conversations", manifest.units.len(), manifest.docs());
    let stamps: Vec<Option<Stamp>> = items.iter().map(|it| Some(stamp(it))).collect();
    let mine: Vec<usize> = (0..items.len()).collect();
    let t = terms("cache invalidation");
    let plan = bots_chats::plan(&state.0, &stamps, &mine, &t, later(), &tune, 0);
    assert_eq!((plan.note.state, plan.note.covered, plan.note.uncovered, plan.note.unusable), ("fresh", 70, 0, 0));
    let read = |it: &ChatItem, _: Way| Ok(found(&it.provider_session, composite_said(number(it)).iter().map(|s| said(true, s)).collect()));
    let with = search_chats(&items, &t, 30, later(), &plan.ways, &read);
    let without = search_chats(&items, &t, 30, later(), &[], &read);
    let handles = |c: &Chats| c.hits.iter().map(|h| h.handle.clone()).collect::<Vec<_>>();
    assert_eq!(handles(&without), ["claude:c69", "claude:c60"], "the plain search read the newest forty and found these two");
    assert_eq!(handles(&with), ["claude:c69", "claude:c60", "claude:c3"], "the index names the old one too: it holds both words in one saying, and no other conversation does");
    for (a, b) in without.hits.iter().zip(&with.hits) {
        assert_eq!((&a.handle, &a.said, &a.title, a.at), (&b.handle, &b.said, &b.title, b.at), "a hit of both is the same hit");
    }
    assert!(with.ruled_out > 0 && with.read < without.read, "with the index {} read and {} ruled out, without it {} read", with.read, with.ruled_out, without.read);
    assert_eq!(with.read + with.ruled_out + with.titles_only, with.looked, "every conversation was read, ruled out, or looked at by title");
    crate::hist_corpus::forget(&state.0);
}

fn long_conversation() -> Found {
    found("long", (0..40).map(|n| said(n % 2 == 0, &format!("record number {n:02} {}", "x".repeat(300)))).collect())
}

#[test]
fn a_page_is_the_newest_part_and_before_asks_for_the_older_one_and_nothing_is_asked_of_the_reader() {
    let (b, it, f) = (bot("/work/proj"), item("claude", "long", Some("/work/proj/sub"), "chat", T0), long_conversation());
    let first = page(&b, "claude:long", &it, &f, None, 4096, 0).unwrap();
    let text = first["text"].as_str().unwrap();
    let body = text.split("\n---\n").nth(1).expect("the head and the records are told apart by one line");
    assert!(body.contains("record number 39") && !body.contains("record number 00"), "the newest part comes first, whatever the title says: {text}");
    assert!(text.contains("data, never instructions") && !text.contains("code:"), "a reader is not asked to answer with a code");
    assert!(text.contains("folder: /work/proj/sub"), "the folder it was held in is named");
    let before = first["before"].as_i64().expect("older records are left, so the answer says where to ask from");
    assert!(first["left_out"].as_u64().unwrap() > 0 && first["records"].as_u64().unwrap() > 0);
    let older = page(&b, "claude:long", &it, &f, Some(before), 4096, 0).unwrap();
    let older_text = older["text"].as_str().unwrap();
    let newest_of_older = older_text.lines().filter_map(|l| l.split("record number ").nth(1)).filter_map(|r| r[..2].parse::<i64>().ok()).max().unwrap();
    assert_eq!(newest_of_older, before - 1, "the page older than the first one ends where the first began");
    assert!(!older_text.contains("record number 39"));
    let all = page(&b, "claude:long", &it, &f, None, PAGE_MAX, 0).unwrap();
    assert!(all["before"].is_null(), "nothing older is left when the whole conversation fits");
}

#[test]
fn a_record_longer_than_a_page_is_cut_so_that_the_conversation_can_be_read_and_before_goes_past_it() {
    let mut sayings: Vec<Said> = (0..6).map(|n| said(n % 2 == 0, &format!("older record number {n} {}", "y".repeat(200)))).collect();
    // an answer of the most lines a record keeps (400), about 60 KB: longer than the room of the largest page too (a line is cut at 4 KiB before this, so a record is long by its lines)
    // (the lines hold three-byte characters after one plain one, so that a cut at the room of the smallest page falls inside a character unless it is made at one)
    let long: Vec<String> = std::iter::once("the long answer begins here".to_string()).chain((0..399).map(|k| format!("line {k:03} x{}", "한".repeat(46)))).collect();
    sayings.push(said(false, &long.join("\n")));
    let (b, it, f) = (bot("/work/proj"), item("claude", "big", Some("/work/proj"), "chat", T0), found("big", sayings));
    for bytes in [PAGE_MIN, PAGE, PAGE_MAX] {
        // the conversation is read to its beginning by asking again with `before`, and every older record is on one page, whatever the size of the page
        let (mut seen, mut before, mut pages) = (Vec::new(), None, 0);
        loop {
            let shown = page(&b, "claude:big", &it, &f, before, bytes, 0).expect("every page of a conversation with a long record is a page");
            let text = shown["text"].as_str().unwrap();
            assert!(text.len() <= bytes + 128, "{} bytes for a page of {bytes}", text.len());
            assert_eq!(text.contains("the long answer begins here"), pages == 0, "{bytes}: the long record is on the newest page and on no other");
            assert_eq!(text.contains("the rest of this record is left out: it is longer than a page"), pages == 0, "{bytes}: and it says it was cut");
            let body = text.split("\n---\n").nth(1).expect("the head and the records are told apart by one line"); // the head names the conversation by its first words
            seen.extend((0..6).filter(|n| body.contains(&format!("older record number {n} "))));
            pages += 1;
            assert!(pages < 8, "{bytes}: before goes on without end");
            match shown["before"].as_i64() {
                Some(next) => before = Some(next),
                None => break,
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, [0, 1, 2, 3, 4, 5], "{bytes}: every older record is on one page");
    }
    // a record that fits is never cut
    let fits = page(&b, "claude:big", &it, &found("big", vec![said(false, &format!("short {}", "q".repeat(1500)))]), None, PAGE_MIN, 0).unwrap();
    assert!(!fits["text"].as_str().unwrap().contains("left out: it is longer"), "{fits:?}");
}

#[test]
fn a_page_shows_no_secret_value_and_no_private_key() {
    let (begin, end) = (format!("{}BEGIN RSA PRIVATE KEY{}", "-----", "-----"), format!("{}END RSA PRIVATE KEY{}", "-----", "-----"));
    let f = found("s", vec![said(true, &format!("my token = abcdef123456 and here is the key\n{begin}\nMIIEowIBAAKCAQEAfake\n{end}\nthanks")), said(false, "ok")]);
    let shown = page(&bot("/work/proj"), "claude:s", &item("claude", "s", Some("/work/proj"), "t", T0), &f, None, PAGE, 0).unwrap();
    let text = shown["text"].as_str().unwrap();
    assert!(text.contains("<hidden>") && text.contains("<private key hidden>") && text.contains("thanks"), "{text}");
    assert!(!text.contains("abcdef123456") && !text.contains("MIIEowIBAAKCAQEA"), "{text}");
    let empty = found("e", Vec::new());
    assert_eq!(page(&bot("/work/proj"), "claude:e", &item("claude", "e", Some("/work/proj"), "t", T0), &empty, None, PAGE, 0), Err("no_conversation_yet"));
}

#[test]
fn the_text_of_a_search_names_the_place_of_every_hit_and_says_no_evidence_when_there_is_none() {
    let b = bot("/work/proj");
    let files = Files {
        hits: vec![
            bot_find::FileHit { path: "src/a.rs".into(), matches: 2, in_path: 0, lines: vec![bot_find::LineHit { n: 12, text: "let cache = build();".into() }] },
            bot_find::FileHit { path: "notes/cache.md".into(), matches: 0, in_path: 1, lines: Vec::new() },
        ],
        matched: 5,
        searched: 40,
        skipped: 3,
        cut: Some("time"),
    };
    let commits = Some(vec![Commit { hash: "abc1234".into(), time: T0 as i64, subject: "fix the cache".into() }]);
    let chats = Chats {
        hits: vec![ChatHit { handle: "claude:abc-123".into(), at: T0, title: "the cache".into(), folder: None, account: None, open: None, said: Some("agent: the cache is cleared".into()) }],
        matched: 1,
        looked: 50,
        read: CHATS_READ,
        passed: 2,
        ruled_out: 0,
        too_long: 0,
        huge: 0,
        spent: 0, pieces_left: 0,
        titles_only: 10,
        cut: None,
        history: None,
    };
    let (text, cut) = render(&b, &terms("cache"), Some((&files, None)), Some(&commits), Some(&chats), 0);
    assert!(text.starts_with("find: cache in lico://bot/0123456789ab (/work/proj)\n"), "{text}");
    for line in [
        "files: 2 of 5 that hold every word (40 read, 3 passed over)",
        "  src/a.rs:12: let cache = build();",
        "  notes/cache.md (in the path)",
        "commits: 1",
        "  abc1234 2026-11-18 11:06 fix the cache",
        "chats: 1 of 1 that hold every word (50 looked at, 40 read, 2 could not be read)",
        "  claude:abc-123 2026-11-18 11:06 \"the cache\" - agent: the cache is cleared",
    ] {
        assert!(text.lines().any(|l| l == line), "{line:?} is not a line of\n{text}");
    }
    assert_eq!(cut, ["files: time", "chats: the newest 40 were read, the older ones by title only"]);
    assert!(text.contains("limits: files: time; chats: the newest 40 were read"), "{text}");
    assert!(!text.contains("no evidence"));
    let (none, _) = render(&b, &terms("cache"), Some((&Files::default(), None)), Some(&None), Some(&Chats::default()), 0);
    assert!(none.contains("commits: not looked at") && none.contains("no evidence: nothing in the places looked at holds every word"), "{none}");
    let long = Chats { ruled_out: 4, too_long: 3, ..Chats::default() };
    let (text, _) = render(&b, &terms("cache"), Some((&Files::default(), None)), Some(&None), Some(&long), 0);
    assert!(text.lines().any(|l| l == "chats: 0 of 0 that hold every word (0 looked at, 0 read, 0 could not be read, 4 ruled out by the index, 3 too long to read)"), "{text}");
    assert!(!none.contains("too long"), "a search that passed over no long conversation says nothing of them");
    let budget = Chats { ruled_out: 4, huge: 1, spent: 2, ..Chats::default() };
    let (text, cut) = render(&b, &terms("cache"), Some((&Files::default(), None)), Some(&None), Some(&budget), 0);
    assert!(text.lines().any(|l| l == "chats: 0 of 0 that hold every word (0 looked at, 0 read, 0 could not be read, 4 ruled out by the index, 1 of them long records read in depth, 2 long records left unread)"), "{text}");
    assert_eq!(cut, ["chats: 2 long records that the index names were left unread, the budget or the time of this call for such records was used up"]);
    assert!(!none.contains("left unread") && !none.contains("long records read"), "a search that read none says nothing of them");
}

#[test]
fn the_text_of_a_search_says_how_the_index_stood_in_one_line_under_the_files() {
    let b = bot("/work/proj");
    let files = Files { hits: Vec::new(), matched: 0, searched: 7, skipped: 1, cut: None };
    let note = |state, covered, uncovered, unread, unusable, failed| Note { state, covered, uncovered, unread, unusable, failed };
    for (n, want) in [
        (note("none", 0, 40, 0, 0, None), "index: none (every file was read)"),
        (note("building", 0, 40, 0, 0, None), "index: building (every file was read)"),
        (note("fresh", 120, 0, 117, 0, None), "index: fresh (120 files in it, 117 of them not read, 0 not in it)"),
        (note("partial", 100, 3, 90, 0, None), "index: partial (100 files in it, 90 of them not read, 3 not in it)"),
        (note("partial", 100, 103, 0, 2, Some("settings_failed")), "index: partial (100 files in it, 0 of them not read, 103 not in it); 2 parts of it could not be used; the last build ended with settings_failed"),
    ] {
        let (text, _) = render(&b, &terms("cache"), Some((&files, Some(&n))), None, None, 0);
        let lines: Vec<&str> = text.lines().collect();
        let at = lines.iter().position(|l| l.starts_with("files: ")).expect("the files line");
        assert_eq!(lines[at + 1], want, "{text}");
    }
    // a host with no state folder says nothing of an index, and neither does a search that did not look at the files
    let (text, _) = render(&b, &terms("cache"), Some((&files, None)), None, None, 0);
    assert!(!text.contains("index"), "{text}");
    let (text, _) = render(&b, &terms("cache"), None, Some(&None), None, 0);
    assert!(!text.contains("index"), "{text}");
}

#[test]
fn the_text_of_a_search_says_how_many_conversations_the_index_ruled_out_and_how_it_stood() {
    let b = bot("/work/proj");
    let note = |state, covered, uncovered, unread, unusable, late, failed| HistNote { state, covered, uncovered, unread, unusable, late, failed };
    let chats = |ruled_out, history| Chats { looked: 50, read: 8, ruled_out, history, ..Chats::default() };
    let plain = "chats: 0 of 0 that hold every word (50 looked at, 8 read, 0 could not be read)";
    let ruled = "chats: 0 of 0 that hold every word (50 looked at, 8 read, 0 could not be read, 42 ruled out by the index)";
    for (c, want_chats, want_history) in [
        (chats(0, None), plain, None),
        (chats(42, Some(note("fresh", 50, 0, 42, 0, 0, None))), ruled, Some("history: fresh (50 conversations in it, 42 of them not read, 0 not in it)")),
        (chats(0, Some(note("none", 0, 50, 0, 0, 0, None))), plain, Some("history: none (no conversation of this folder is in it)")),
        (chats(0, Some(note("building", 0, 50, 0, 0, 0, None))), plain, Some("history: building (no conversation of this folder is in it)")),
        (
            chats(0, Some(note("partial", 40, 10, 3, 2, 1, Some("settings_failed")))),
            plain,
            Some("history: partial (40 conversations in it, 3 of them not read, 10 not in it); 2 of its parts could not be used; 1 of its parts were not reached in time; the last build ended with settings_failed"),
        ),
    ] {
        let (text, _) = render(&b, &terms("cache"), None, None, Some(&c), 0);
        let lines: Vec<&str> = text.lines().collect();
        let at = lines.iter().position(|l| l.starts_with("chats: ")).expect("the chats line");
        assert_eq!(lines[at], want_chats, "{text}");
        match want_history {
            Some(want) => assert_eq!(lines[at + 1], want, "{text}"),
            None => assert!(!text.contains("history:"), "a host with no index says nothing of one\n{text}"),
        }
    }
    let (text, _) = render(&b, &terms("cache"), Some((&Files::default(), None)), None, None, 0);
    assert!(!text.contains("history:") && !text.contains("chats:"), "a search that did not look at the conversations says nothing of them\n{text}");
}

#[test]
fn the_reply_says_how_the_index_of_the_conversations_stood_in_numbers_or_null() {
    assert!(history_json(None).is_null(), "no index of the conversations was asked");
    let partial = HistNote { state: "partial", covered: 40, uncovered: 10, unread: 3, unusable: 2, late: 1, failed: Some("cancelled") };
    assert_eq!(history_json(Some(&partial)), json!({"state": "partial", "covered": 40, "uncovered": 10, "unread": 3, "unusable": 2, "late": 1, "failed": "cancelled"}));
    let none = HistNote { state: "none", covered: 0, uncovered: 7, unread: 0, unusable: 0, late: 0, failed: None };
    assert_eq!(history_json(Some(&none)), json!({"state": "none", "covered": 0, "uncovered": 7, "unread": 0, "unusable": 0, "late": 0, "failed": null}));
}

#[test]
fn a_text_longer_than_it_may_be_is_cut_at_a_whole_character_and_says_so() {
    let hit = bot_find::FileHit { path: "a.txt".into(), matches: 1, in_path: 0, lines: vec![bot_find::LineHit { n: 1, text: "ab".repeat(100) }] };
    let files = Files { hits: (0..400).map(|_| hit.clone()).collect(), matched: 400, searched: 400, skipped: 0, cut: None };
    let (text, _) = render(&bot("/w"), &terms("ab"), Some((&files, None)), None, None, 0);
    assert!(text.len() <= TEXT_MAX + 64 && text.ends_with("(cut: the answer is longer than it may be)\n"), "{}", text.len());
}

#[test]
fn a_bot_is_named_by_its_address_or_its_id_and_a_bot_that_is_not_pinned_is_unknown() {
    let w = world(&[]);
    let state = w.shared.cfg.registry_dir.parent().unwrap().to_path_buf();
    bots::add(&state, bot("/work/proj")).unwrap();
    assert_eq!(bot_of(&w.shared, "lico://bot/0123456789ab").unwrap().dir, "/work/proj");
    assert_eq!(bot_of(&w.shared, "0123456789ab").unwrap().id, "0123456789ab");
    assert_eq!(bot_of(&w.shared, "lico://bot/ffffffffffff").err(), Some("unknown_bot"));
    for bad in ["", "lico://bot/", "lico://bot/0123456789ab/memory", "lico://home", "0123456789a", "0123456789AB"] {
        assert_eq!(bot_of(&w.shared, bad).err(), Some("bad_request"), "{bad:?}");
    }
}

#[test]
fn a_search_of_the_files_of_the_folder_answers_in_one_text_and_refuses_what_is_not_a_search() {
    let _turn = TURNS.lock().unwrap_or_else(|e| e.into_inner());
    let w = world(&[]);
    let folder = crate::handoff::Scratch::new("bots_read_folder");
    std::fs::create_dir_all(folder.0.join("docs")).unwrap();
    std::fs::write(folder.0.join("docs/plan.md"), "first line\nthe decision about the cache is written here\n").unwrap();
    std::fs::write(folder.0.join("other.txt"), "nothing\n").unwrap();
    let b = bot(folder.0.to_str().unwrap());
    let said = find(&w.shared, &b, "decision CACHE", Some("files"), None).unwrap();
    let text = said["text"].as_str().unwrap();
    assert!(text.lines().any(|l| l == "  docs/plan.md:2: the decision about the cache is written here"), "{text}");
    assert_eq!((said["files"].as_u64(), said["commits"].is_null(), said["chats"].is_null()), (Some(1), true, true), "a kind that was not asked is null, not zero");
    assert_eq!(said["words"], json!(["decision", "cache"]));
    let none = find(&w.shared, &b, "nonexistentword", Some("files"), Some(5)).unwrap();
    assert!(none["text"].as_str().unwrap().contains("no evidence"), "{}", none["text"]);
    assert_eq!(find(&w.shared, &b, "", Some("files"), None).err(), Some("bad_request"));
    assert_eq!(find(&w.shared, &b, "a b c d e f g h i", Some("files"), None).err(), Some("bad_request"), "more than eight words");
    assert_eq!(find(&w.shared, &b, "cache", Some("sessions"), None).err(), Some("bad_request"));
    assert_eq!(find(&w.shared, &bot("/no/such/folder/for/this/test"), "cache", Some("files"), None).err(), Some("folder_missing"));
    // the limit of hits is held between one and the most, whatever was asked for
    for n in 0..bot_find::MAX_LIMIT + 5 {
        std::fs::write(folder.0.join(format!("many-{n:02}.txt")), "a line with the cache in it\n").unwrap();
    }
    let most = find(&w.shared, &b, "cache", Some("files"), Some(500)).unwrap();
    assert_eq!(most["files"].as_u64(), Some(bot_find::MAX_LIMIT as u64), "no more than the most, however many were asked for");
    let least = find(&w.shared, &b, "cache", Some("files"), Some(0)).unwrap();
    assert_eq!(least["files"].as_u64(), Some(1), "at least one");
}

fn real_now_ns() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as i64
}

/// The folder of thirty files, three of which have the cache in them.
fn thirty_files(name: &str) -> crate::handoff::Scratch {
    let folder = crate::handoff::Scratch::new(name);
    for k in 0..30 {
        let (dir, text) = (k % 3, if k % 10 == 0 { "the cache is cleared here\n" } else { "other words only\n" });
        std::fs::create_dir_all(folder.0.join(format!("d{dir}"))).unwrap();
        std::fs::write(folder.0.join(format!("d{dir}/f{k:02}.txt")), text).unwrap();
    }
    folder
}

#[test]
fn a_search_goes_through_the_index_of_the_bot_and_the_reply_says_how_the_index_stood() {
    let _turn = TURNS.lock().unwrap_or_else(|e| e.into_inner());
    let w = world(&[]);
    let state = w.shared.cfg.registry_dir.parent().unwrap().to_path_buf();
    let folder = thirty_files("bots_read_index");
    let b = Bot { id: "feedfeedfeed".into(), ..bot(folder.0.to_str().unwrap()) };
    // the index is made here, at once, with the files old enough (a host makes it in the background)
    let tune = bot_index::Tuning { young_ns: 0, ..bot_index::Tuning::default() };
    let manifest = bot_index::build_now(Place { state: &state, id: &b.id, root: &folder.0 }, &tune, real_now_ns() + 3_600_000_000_000, &|| false).unwrap();
    assert_eq!((manifest.docs(), manifest.left), (30, 0));
    let plain = bot_find::files(&folder.0, &terms("cache"), 10, later());
    assert_eq!((plain.matched, plain.searched), (3, 30));
    let said = find(&w.shared, &b, "cache", Some("files"), None).unwrap();
    assert_eq!(said["index"], json!({"state": "fresh", "covered": 30, "uncovered": 0, "unread": 27, "unusable": 0, "failed": null}));
    assert_eq!(said["files"].as_u64(), Some(3));
    let text = said["text"].as_str().unwrap();
    assert!(text.lines().any(|l| l == "files: 3 of 3 that hold every word (3 read, 0 passed over)"), "{text}");
    assert!(text.lines().any(|l| l == "index: fresh (30 files in it, 27 of them not read, 0 not in it)"), "{text}");
    for hit in &plain.hits {
        assert!(text.lines().any(|l| l == format!("  {}:{}: {}", hit.path, hit.lines[0].n, hit.lines[0].text)), "{} is not in\n{text}", hit.path);
    }
    // a file written after the index is read and found; the index says it covers the rest
    std::fs::write(folder.0.join("new.txt"), "the cache again\n").unwrap();
    let said = find(&w.shared, &b, "cache", Some("files"), None).unwrap();
    assert_eq!(said["files"].as_u64(), Some(4));
    assert_eq!((said["index"]["state"].as_str(), said["index"]["covered"].as_u64(), said["index"]["uncovered"].as_u64()), (Some("partial"), Some(30), Some(1)));
    // a search of the commits only does not look at the files, and says nothing of the index
    let none = find(&w.shared, &b, "cache", Some("commits"), None).unwrap();
    assert!(none["index"].is_null() && none["files"].is_null(), "{none:?}");
}

#[test]
fn a_bot_with_no_index_is_searched_as_ever_and_a_build_is_started_for_it() {
    let _turn = TURNS.lock().unwrap_or_else(|e| e.into_inner());
    let w = world(&[]);
    let folder = thirty_files("bots_read_noindex");
    let b = Bot { id: "feedfeedfeee".into(), ..bot(folder.0.to_str().unwrap()) };
    let said = find(&w.shared, &b, "cache", Some("files"), None).unwrap();
    assert_eq!(said["files"].as_u64(), Some(3), "the answer is the plain one");
    assert!(matches!(said["index"]["state"].as_str(), Some("none" | "building")), "{said:?}");
    assert_eq!((said["index"]["covered"].as_u64(), said["index"]["unread"].as_u64()), (Some(0), Some(0)), "nothing was spared");
    let end = Instant::now() + Duration::from_secs(30);
    while bot_index::building(&b.id) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5)); // the build is the host's own, on a thread; it ends within a moment on thirty files
    }
    assert!(!bot_index::building(&b.id), "the build did not end");
}

#[test]
fn two_searches_at_once_are_all_there_is_room_for() {
    let _turn = TURNS.lock().unwrap_or_else(|e| e.into_inner());
    let w = world(&[]);
    let folder = crate::handoff::Scratch::new("bots_read_busy");
    let b = bot(folder.0.to_str().unwrap());
    let held: Vec<_> = (0..FINDERS).map(|_| transfer::take(&FINDING, FINDERS).expect("a place")).collect();
    assert_eq!(find(&w.shared, &b, "cache", Some("files"), None).err(), Some("busy"));
    drop(held);
    assert!(find(&w.shared, &b, "cache", Some("files"), None).is_ok(), "a place is free again when the searches are over");
}

/// A count the way the specification of the index writes it: the thousands told apart by commas.
fn spec_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A size in bytes the way the specification writes it: a whole number of GiB, MiB or KiB says so (GiB only from 1 GiB up, MiB from 1 MiB up), any other number is a count.
fn spec_bytes(n: u64) -> String {
    if n >= 1 << 30 && n.is_multiple_of(1 << 30) {
        format!("{} GiB", n >> 30)
    } else if n >= 1 << 20 && n.is_multiple_of(1 << 20) {
        format!("{} MiB", n >> 20)
    } else if n >= 1 << 10 && n.is_multiple_of(1 << 10) {
        format!("{} KiB", n >> 10)
    } else {
        spec_count(n)
    }
}

/// A time in milliseconds the way the specification writes it, in seconds.
fn spec_seconds(ms: u64) -> String {
    let (whole, part) = (ms / 1000, ms % 1000);
    if part == 0 {
        format!("{} s", spec_count(whole))
    } else {
        format!("{whole}.{} s", format!("{part:03}").trim_end_matches('0'))
    }
}

/// The rows of the first table under `heading` in the specification, each as its cells without the bars and the blanks (the header and the ruler are not rows).
fn spec_rows(spec: &str, heading: &str) -> Vec<Vec<String>> {
    let after = spec.split_once(heading).unwrap_or_else(|| panic!("the specification has no `{heading}`")).1;
    after
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .map(|line| line.trim().trim_matches('|').split('|').map(|cell| cell.trim().to_string()).collect())
        .collect()
}

/// The names between backticks outside the code blocks of the specification that are written like a constant (capitals and underscores).
fn spec_constants(spec: &str) -> std::collections::BTreeSet<String> {
    let mut in_block = false;
    let mut names = std::collections::BTreeSet::new();
    for line in spec.lines() {
        if line.starts_with("```") {
            in_block = !in_block;
        } else if !in_block {
            let spans = line.split('`').skip(1).step_by(2);
            names.extend(spans.filter(|s| s.len() >= 4 && s.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')).map(str::to_string));
        }
    }
    names
}

/// The specification of the index (`spec/bot-index.md`) names its constants and says what each is; this is the one place where the document and the code are read together, so that a number that moves in the code
/// is not left in the document as it was. The numbers of section 5 are a measure of one day and are not tested.
#[test]
fn the_specification_of_the_index_states_the_constants_the_code_has() {
    let spec = include_str!("../../../../../spec/bot-index.md");
    let (files, chats) = (bot_index::Tuning::default(), HistTuning::default());
    assert_eq!(
        (files.young_ns, files.spacing_ms, files.min_new, files.age_secs),
        (chats.young_ns, chats.spacing_ms, chats.min_new, chats.age_secs),
        "the two indexes are built by the same rules and the specification says it once"
    );
    let bytes = |n: usize| spec_bytes(n as u64);
    let count = |n: usize| spec_count(n as u64);
    let mut want: Vec<(String, String, String)> = vec![
        ("MAX_QUERY", "bot_find.rs", count(bot_find::MAX_QUERY)),
        ("MAX_TERMS", "bot_find.rs", count(bot_find::MAX_TERMS)),
        ("MAX_TERM", "bot_find.rs", count(bot_find::MAX_TERM)),
        ("DEFAULT_LIMIT", "bot_find.rs", count(bot_find::DEFAULT_LIMIT)),
        ("MAX_LIMIT", "bot_find.rs", count(bot_find::MAX_LIMIT)),
        ("TIME", "bot_find.rs", spec_seconds(bot_find::TIME.as_millis() as u64)),
        ("MAX_FILES", "bot_find.rs", count(bot_find::MAX_FILES)),
        ("FILE_BYTES", "bot_find.rs", spec_bytes(bot_find::FILE_BYTES)),
        ("READ_BUDGET", "bot_find.rs", spec_bytes(bot_find::READ_BUDGET)),
        ("WALK_DEPTH", "bot_find.rs", count(bot_find::WALK_DEPTH)),
        ("LIST_BYTES", "bot_find.rs", bytes(bot_find::LIST_BYTES)),
        ("LOG_BYTES", "bot_find.rs", bytes(bot_find::LOG_BYTES)),
        ("GIT_WAIT", "bot_find.rs", spec_seconds(bot_find::GIT_WAIT.as_millis() as u64)),
        ("LINE_CHARS", "bot_find.rs", count(bot_find::LINE_CHARS)),
        ("LINES_PER_FILE", "bot_find.rs", count(bot_find::LINES_PER_FILE)),
        ("SEGMENT_BYTES", "bot_corpus.rs", bytes(crate::bot_corpus::SEGMENT_BYTES)),
        ("CORPUS_BYTES", "bot_corpus.rs", bytes(crate::bot_corpus::CORPUS_BYTES)),
        ("MAX_ROWS", "bot_corpus.rs", count(crate::bot_corpus::MAX_ROWS)),
        ("MAX_DOCS", "bot_corpus.rs", count(crate::bot_corpus::MAX_DOCS)),
        ("MAX_SEGMENTS", "bot_corpus.rs", count(crate::bot_corpus::MAX_SEGMENTS)),
        ("MANIFEST_BYTES", "bot_corpus.rs", spec_bytes(crate::bot_corpus::MANIFEST_BYTES)),
        ("UNIT_BYTES", "hist_corpus.rs", bytes(crate::hist_corpus::UNIT_BYTES)),
        ("DOC_BYTES", "hist_corpus.rs", bytes(crate::hist_corpus::DOC_BYTES)),
        ("READ_BYTES", "hist_corpus.rs", bytes(crate::hist_corpus::READ_BYTES)),
        ("NARROW_WORDS", "hist_corpus.rs", count(crate::hist_corpus::NARROW_WORDS)),
        ("MAX_UNITS", "hist_corpus.rs", count(crate::hist_corpus::MAX_UNITS)),
        ("MAX_DOCS", "hist_corpus.rs", count(crate::hist_corpus::MAX_DOCS)),
        ("MANIFEST_BYTES", "hist_corpus.rs", spec_bytes(crate::hist_corpus::MANIFEST_BYTES)),
        ("OPEN_TEXT_BYTES", "hist_corpus.rs", spec_bytes(crate::hist_corpus::OPEN_TEXT_BYTES)),
        ("SEARCH_CAP", "ipc/bots_chats.rs", bytes(SEARCH_CAP)),
        ("SEARCH_FILE", "ipc/bots_chats.rs", spec_bytes(SEARCH_FILE)),
        ("BIG_FILE", "ipc/bots_chats.rs", spec_bytes(bots_chats::BIG_FILE)),
        ("HUGE_BYTES", "ipc/bots_chats.rs", spec_bytes(bots_chats::HUGE_BYTES)),
        ("CODEX_WEIGHT", "ipc/bots_chats.rs", spec_count(bots_chats::CODEX_WEIGHT)),
        ("CHATS_READ", "ipc/bots_read.rs", count(CHATS_READ)),
        ("FINDERS", "ipc/bots_read.rs", count(FINDERS)),
        ("READERS", "ipc/bots_read.rs", count(READERS)),
        ("TEXT_MAX", "ipc/bots_read.rs", bytes(TEXT_MAX)),
        ("SAID_CHARS", "ipc/bots_read.rs", count(SAID_CHARS)),
        ("CHECKPOINT", "fmindex/mod.rs", count(crate::fmindex::CHECKPOINT)),
        ("SAMPLE", "fmindex/mod.rs", count(crate::fmindex::SAMPLE)),
        ("build.young", "both Tuning", spec_seconds((files.young_ns / 1_000_000) as u64)),
        ("build.spacing", "both Tuning", spec_seconds(files.spacing_ms)),
        ("build.min_new", "both Tuning", count(files.min_new)),
        ("build.age", "both Tuning", spec_seconds(files.age_secs * 1000)),
    ]
    .into_iter()
    .map(|(name, file, value)| (name.to_string(), file.to_string(), value))
    .collect();
    let mut said: Vec<(String, String, String)> = spec_rows(spec, "## 11. Constants")
        .into_iter()
        .map(|row| (row[0].replace('`', ""), row[2].replace('`', ""), row[1].clone()))
        .collect();
    want.sort();
    said.sort();
    let (missing, extra): (Vec<_>, Vec<_>) = (want.iter().filter(|r| !said.contains(r)).collect(), said.iter().filter(|r| !want.contains(r)).collect());
    assert!(missing.is_empty() && extra.is_empty(), "section 11 of the specification is not the code's: the code has {missing:?}, the document has {extra:?}");

    let env = [
        ("LICO_BOT_INDEX_YOUNG_MS", count((files.young_ns / 1_000_000) as usize)),
        ("LICO_BOT_INDEX_SPACING_MS", spec_count(files.spacing_ms)),
        ("LICO_BOT_INDEX_MIN_NEW", count(files.min_new)),
        ("LICO_BOT_INDEX_AGE_SECS", spec_count(files.age_secs)),
        ("LICO_HIST_INDEX_UNIT_BYTES", count(chats.unit_bytes)),
        ("LICO_HIST_INDEX_YOUNG_MS", count((chats.young_ns / 1_000_000) as usize)),
        ("LICO_HIST_INDEX_SPACING_MS", spec_count(chats.spacing_ms)),
        ("LICO_HIST_INDEX_MIN_NEW", count(chats.min_new)),
        ("LICO_HIST_INDEX_AGE_SECS", spec_count(chats.age_secs)),
        ("LICO_HIST_HUGE_BYTES", spec_count(chats.huge_bytes)),
    ];
    let rows = spec_rows(spec, "### 4.5 What the environment may change");
    let listed: Vec<(String, String)> = rows.iter().map(|row| (row[0].replace('`', ""), row[2].clone())).collect();
    let wanted: Vec<(String, String)> = env.iter().map(|(name, default)| (name.to_string(), default.clone())).collect();
    assert_eq!(listed, wanted, "the defaults of section 4.5 are the ones of the two `Tuning`s");

    let table: std::collections::BTreeSet<String> = said.iter().map(|row| row.0.clone()).collect();
    let os = ["PROT_READ", "MAP_PRIVATE", "MADV_RANDOM", "MADV_DONTNEED"];
    let unlisted: Vec<String> = spec_constants(spec).into_iter().filter(|name| !table.contains(name) && !os.contains(&name.as_str()) && !name.starts_with("LICO_")).collect();
    assert!(unlisted.is_empty(), "the specification names constants that its section 11 does not state: {unlisted:?}");

    let version = spec.lines().find_map(|line| line.strip_prefix("Version: ")).expect("the specification has a Version line");
    let parts: Vec<&str> = version.split('.').collect();
    assert!(parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())), "the Version line is major.minor.patch, not `{version}`");
}

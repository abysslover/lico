//! The folder of a conversation as part of what its title is judged on (`M25-P28e`, S3): the search of the whole machine finds a conversation by a word of its path, the search of a Bot does not, and the
//! search of the whole machine looks at every conversation of the list, from the place a page starts at. The fixtures name no real folder of this machine.

use super::tests::{found, item, said, terms};
use super::*;
use crate::test_shared::world;

const T0: u64 = 1_795_000_000;

fn later() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

const NEVER: &dyn Fn(&ChatItem, Way) -> Result<Found, Refusal> = &|_, _| panic!("the record of this conversation was read");

#[test]
fn a_word_of_the_folder_finds_a_conversation_held_there_without_its_record_being_read_and_the_folder_is_shown_as_the_record_names_it() {
    let items = [item("claude", "a", Some("/work/17_lico/notes"), "chat", T0), item("claude", "b", Some("/work/other"), "chat", T0 - 1)];
    let out = search_chats_in(&items, &terms("17_lico"), 10, later(), &[Way::Skip, Way::Skip], NEVER, true);
    assert_eq!((out.matched, out.read), (1, 0), "the folder holds the word: no record is read");
    let hit = &out.hits[0];
    assert_eq!((hit.handle.as_str(), hit.folder.as_deref(), hit.said.as_deref()), ("claude:a", Some("/work/17_lico/notes"), None), "the folder is shown as the record names it (only the value of a secret is taken out: see the next test)");
}

#[test]
fn a_word_of_the_title_and_a_word_of_the_folder_may_be_typed_together_and_a_bots_search_does_not_judge_the_folder() {
    let items = [item("claude", "a", Some("/work/proj"), "Fix the build", T0)];
    let together = search_chats_in(&items, &terms("build proj"), 10, later(), &[], NEVER, true);
    assert_eq!(together.matched, 1, "one word is in the title, the other in the folder");
    let alone = search_chats_in(&items, &terms("proj"), 10, later(), &[], &|_, _| Ok(found("a", vec![said(true, "nothing here")])), true);
    assert_eq!((alone.matched, alone.hits.len()), (1, 1), "a word of the folder alone");
    let bot = search_chats(&items, &terms("proj"), 10, later(), &[], &|_, _| Ok(found("a", vec![said(true, "nothing here")])));
    assert_eq!(bot.matched, 0, "the search of a Bot is inside the Bot's folder already: its path would hold any word of the Bot's address");
    assert!(bot.hits.iter().all(|h| h.folder.is_none()));
}

#[test]
fn the_value_of_a_secret_in_a_folder_name_is_neither_searched_nor_shown() {
    let items = [item("claude", "a", Some("/work/password=hunter2/proj"), "chat", T0)];
    let asked = search_chats_in(&items, &terms("hunter2"), 10, later(), &[Way::Skip], NEVER, true);
    assert_eq!(asked.matched, 0, "a query cannot be used to ask whether a folder holds a given password");
    let shown = search_chats_in(&items, &terms("chat"), 10, later(), &[Way::Skip], NEVER, true);
    let folder = shown.hits[0].folder.as_deref().unwrap();
    assert!(folder.contains("<hidden>") && !folder.contains("hunter2"), "{folder}");
}

#[test]
fn a_conversation_with_no_folder_is_judged_on_its_title_and_a_saying_still_finds_it_with_the_folder_shown() {
    let items = [item("claude", "a", None, "chat", T0), item("claude", "b", Some("/work/proj"), "chat", T0 - 1)];
    let read = |it: &ChatItem, _: Way| Ok(found(&it.provider_session, vec![said(true, "the needle is here")]));
    let out = search_chats_in(&items, &terms("needle"), 10, later(), &[], &read, true);
    let shown: Vec<(&str, Option<&str>, Option<&str>)> = out.hits.iter().map(|h| (h.handle.as_str(), h.folder.as_deref(), h.said.as_deref())).collect();
    assert_eq!(shown, [("claude:a", None, Some("person: the needle is here")), ("claude:b", Some("/work/proj"), Some("person: the needle is here"))]);
}

#[test]
fn the_account_and_the_session_of_lico_that_hold_a_hit_are_given_for_the_window_to_open_it() {
    let mut mine = item("codex", "a", Some("/work/proj"), "needle", T0);
    mine.account = Some("acct1".into());
    mine.open_session = Some("s7".into());
    let out = search_chats_in(&[mine], &terms("needle"), 10, later(), &[], NEVER, true);
    assert_eq!((out.hits[0].account.as_deref(), out.hits[0].open.as_deref()), (Some("acct1"), Some("s7")));
}

#[test]
fn the_search_of_the_whole_machine_looks_at_every_conversation_of_the_list_from_the_place_a_page_starts_at() {
    let world = world(&[]);
    let items: Vec<ChatItem> = (0..5).map(|n| item("claude", &format!("c{n}"), Some(&format!("/work/p{n}")), &format!("note {n} needle"), T0 - n as u64)).collect();
    let tune = HistTuning::host();
    let all = search_in_folder(&world.shared, &items, &Ask { dir: None, former: &[], from: 0, terms: &terms("needle"), limit: 10, deadline: later(), wanted: Wanted::ALL }, &tune, 0);
    assert_eq!((all.matched, all.looked), (5, 5), "no folder narrows the list: the conversations of every folder are looked at");
    let page = search_in_folder(&world.shared, &items, &Ask { dir: None, former: &[], from: 3, terms: &terms("needle"), limit: 10, deadline: later(), wanted: Wanted::ALL }, &tune, 0);
    let handles: Vec<&str> = page.hits.iter().map(|h| h.handle.as_str()).collect();
    assert_eq!((handles, page.looked), (["claude:c3", "claude:c4"].to_vec(), 2), "a page starts at its place and looks at the rest");
    let past = search_in_folder(&world.shared, &items, &Ask { dir: None, former: &[], from: 99, terms: &terms("needle"), limit: 10, deadline: later(), wanted: Wanted::ALL }, &tune, 0);
    assert_eq!((past.matched, past.looked), (0, 0), "a place past the end of the list is the end of the list");
    let inside = search_in_folder(&world.shared, &items, &Ask { dir: Some("/work/p2"), former: &[], from: 0, terms: &terms("needle"), limit: 10, deadline: later(), wanted: Wanted::ALL }, &tune, 0);
    assert_eq!((inside.matched, inside.looked), (1, 1), "a Bot's search is the folder's, as before");
    let by_path = |dir| search_in_folder(&world.shared, &items, &Ask { dir, former: &[], from: 0, terms: &terms("p2"), limit: 10, deadline: later(), wanted: Wanted::ALL }, &tune, 0).matched;
    assert_eq!((by_path(None), by_path(Some("/work/p2"))), (1, 0), "a word of a path finds a conversation of the whole machine, and the search of a Bot does not judge the path");
}

#[test]
fn a_record_that_is_read_is_judged_by_who_began_each_turn_of_it() {
    let items = [item("claude", "a", Some("/work/proj"), "chat", T0)];
    let turns = vec![
        said(true, "[from session 'Two' (s000002) | 10:00 | message | 9 B]\na needle"),
        said(false, "the needle is for the other session"),
        said(true, "and now a pin"),
        said(false, "the pin is for the person"),
        said(true, "[peer reply from 'Two' (s000002) | 10:01 | 9 B]\na thimble"),
        said(false, "the thimble came"),
    ];
    let asked = |word: &str, main: bool, between: bool| {
        let wanted = Wanted { sorts: Sorts { main, between, sub: false }, others: None, begun: None, orphans: None };
        let out = search_sorts_in(&items, &terms(word), 10, later(), &[], &|_, _| Ok(found("a", turns.clone())), true, None, wanted, None);
        out.hits.into_iter().next().map(|hit| (hit.said.unwrap(), hit.sort))
    };
    let agent = |text: &str, sort| Some((format!("agent: {text}"), sort));
    assert_eq!(asked("needle", true, true), agent("the needle is for the other session", Sort::Between));
    assert_eq!((asked("needle", true, false), asked("pin", false, true)), (None, None));
    assert_eq!(asked("pin", true, false), agent("the pin is for the person", Sort::Main));
    assert_eq!(asked("thimble", true, false), agent("the thimble came", Sort::Main), "what follows an answer that came back is said to the person");
    assert!(asked("thimble", false, true).is_some_and(|(line, _)| line.starts_with("person: ")));
}

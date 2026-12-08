//! Tests of the verbs of the board (M27-P01): versions, states, answers and notes. Each test works in a temporary folder of its own.

use super::db_tests::scratch;
use super::store::{NewCard, MAX_CARDS};
use super::*;

fn board() -> Board {
    Board::open(&scratch().join("board.sqlite")).unwrap()
}

fn new_card<'a>(title: &'a str) -> NewCard<'a> {
    NewCard { id: None, expect_ver: None, title, body: "the body", options: "[{\"key\":\"A\",\"text\":\"yes\"}]", asker: "s_a" }
}

#[test]
fn a_card_is_made_at_version_one_open_and_with_an_event_of_its_own() {
    let mut b = board();
    let card = b.card_put(&new_card("Which engine?")).unwrap();
    assert_eq!((card.ver, card.state.as_str(), card.asker.as_str()), (1, "open", "s_a"));
    assert_eq!(b.card_get(card.id).unwrap(), card);
    let kinds: Vec<String> = b.conn.prepare("SELECT kind FROM events").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(kinds, vec!["card.made"]);
}

#[test]
fn a_change_at_the_version_that_was_read_goes_through_and_raises_the_version() {
    let mut b = board();
    let card = b.card_put(&new_card("one")).unwrap();
    let changed = b.card_put(&NewCard { id: Some(card.id), expect_ver: Some(1), title: "two", ..new_card("x") }).unwrap();
    assert_eq!((changed.title.as_str(), changed.ver), ("two", 2));
}

#[test]
fn a_change_at_an_older_version_is_refused_with_the_current_one_and_changes_nothing() {
    let mut b = board();
    let card = b.card_put(&new_card("one")).unwrap();
    b.card_put(&NewCard { id: Some(card.id), expect_ver: Some(1), title: "two", ..new_card("x") }).unwrap();
    let said = b.card_put(&NewCard { id: Some(card.id), expect_ver: Some(1), title: "three", ..new_card("x") });
    assert_eq!(said.err(), Some(Error::Stale { current: 2 }));
    assert_eq!(b.card_get(card.id).unwrap().title, "two");
}

#[test]
fn two_writers_that_read_the_same_version_cannot_both_win() {
    let mut b = board();
    let card = b.card_put(&new_card("one")).unwrap();
    let first = b.card_put(&NewCard { id: Some(card.id), expect_ver: Some(1), title: "from a", ..new_card("x") });
    let second = b.card_put(&NewCard { id: Some(card.id), expect_ver: Some(1), title: "from b", ..new_card("x") });
    assert!(first.is_ok() && matches!(second, Err(Error::Stale { .. })));
}

#[test]
fn a_change_needs_a_version_and_a_missing_card_is_not_found() {
    let mut b = board();
    assert_eq!(b.card_put(&NewCard { id: Some(9), expect_ver: None, ..new_card("x") }).err(), Some(Error::Refused("version_needed")));
    assert_eq!(b.card_put(&NewCard { id: Some(9), expect_ver: Some(1), ..new_card("x") }).err(), Some(Error::NotFound));
    assert_eq!(b.card_get(9).err(), Some(Error::NotFound));
}

#[test]
fn a_card_that_is_bad_is_refused_before_anything_is_written() {
    let mut b = board();
    let long = "x".repeat(store::MAX_TITLE + 1);
    for card in [new_card(""), new_card(&long), NewCard { options: "not json", ..new_card("t") }, NewCard { options: "{\"a\":1}", ..new_card("t") }] {
        assert_eq!(b.card_put(&card).err(), Some(Error::Refused("bad_card")));
    }
    assert_eq!(b.counts().unwrap().cards, 0);
    assert_eq!(b.counts().unwrap().events, 0);
}

#[test]
fn the_answer_to_an_open_card_is_one_write_of_the_answer_the_state_and_the_event() {
    let mut b = board();
    let card = b.card_put(&new_card("Which?")).unwrap();
    let answered = b.answer(card.id, "A", "go on", "window").unwrap();
    assert_eq!((answered.state.as_str(), answered.ver), ("answered", 2));
    let counts = b.counts().unwrap();
    assert_eq!((counts.answers, counts.open), (1, 0));
    let said: String = b.conn.query_row("SELECT kind FROM events ORDER BY seq DESC LIMIT 1", [], |r| r.get(0)).unwrap();
    assert_eq!(said, "card.answered");
}

#[test]
fn a_card_is_answered_once_and_an_answered_card_is_not_edited() {
    let mut b = board();
    let card = b.card_put(&new_card("Which?")).unwrap();
    let answered = b.answer(card.id, "A", "", "window").unwrap();
    assert_eq!(b.answer(card.id, "B", "", "window").err(), Some(Error::Refused("not_open")));
    assert_eq!(b.card_put(&NewCard { id: Some(card.id), expect_ver: Some(answered.ver), title: "other words", ..new_card("x") }).err(), Some(Error::Refused("not_open")));
    assert_eq!(b.counts().unwrap().answers, 1);
    assert_eq!(b.answer(77, "A", "", "window").err(), Some(Error::NotFound));
}

#[test]
fn a_card_is_withdrawn_by_version_and_done_only_after_it_was_answered() {
    let mut b = board();
    let one = b.card_put(&new_card("one")).unwrap();
    assert_eq!(b.card_done(one.id, 1, "s").err(), Some(Error::Refused("wrong_state")));
    assert_eq!(b.card_withdraw(one.id, 5, "s").err(), Some(Error::Stale { current: 1 }));
    assert_eq!(b.card_withdraw(one.id, 1, "s").unwrap().state, "withdrawn");
    assert_eq!(b.answer(one.id, "A", "", "window").err(), Some(Error::Refused("not_open")));
    let two = b.card_put(&new_card("two")).unwrap();
    let two = b.answer(two.id, "A", "", "window").unwrap();
    assert_eq!(b.card_done(two.id, two.ver, "s").unwrap().state, "done");
}

#[test]
fn cards_are_listed_in_pages_by_state_and_ids_are_never_reused() {
    let mut b = board();
    for i in 0..7 {
        b.card_put(&new_card(&format!("card {i}"))).unwrap();
    }
    b.answer(3, "A", "", "window").unwrap();
    let first = b.card_list(None, 0, 3).unwrap();
    let second = b.card_list(None, first.last().unwrap().id, 3).unwrap();
    assert_eq!(first.iter().chain(&second).map(|c| c.id).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(b.card_list(Some("answered"), 0, 10).unwrap().len(), 1);
    assert_eq!(b.card_list(Some("open"), 0, 100).unwrap().len(), 6);
    assert_eq!(b.card_put(&new_card("next")).unwrap().id, 8);
}

#[test]
fn a_note_is_made_once_and_replaced_only_at_the_version_that_was_read() {
    let mut b = board();
    let made = b.note_put("plan", "first", None).unwrap();
    assert_eq!(made.ver, 1);
    assert_eq!(b.note_put("plan", "again", None).err(), Some(Error::Stale { current: 1 }));
    assert_eq!(b.note_put("plan", "second", Some(1)).unwrap().ver, 2);
    assert_eq!(b.note_put("plan", "late", Some(1)).err(), Some(Error::Stale { current: 2 }));
    assert_eq!(b.note_put("other", "x", Some(1)).err(), Some(Error::NotFound));
    assert_eq!(b.note_get("plan").unwrap().text, "second");
    assert_eq!(b.note_get("nothing").err(), Some(Error::NotFound));
}

#[test]
fn a_note_key_and_an_event_kind_are_plain_names_and_the_sizes_are_bounded() {
    let mut b = board();
    for key in ["", "has space", "a;b", &"k".repeat(129)] {
        assert_eq!(b.note_put(key, "t", None).err(), Some(Error::Refused("bad_note")), "{key:?}");
    }
    assert_eq!(b.note_put("k", &"x".repeat(store::MAX_NOTE + 1), None).err(), Some(Error::Refused("bad_note")));
    assert_eq!(b.event_add("Not Plain", None, "s", "").err(), Some(Error::Refused("bad_event")));
    assert!(b.event_add("told", Some(1), "s_a", "text").unwrap() >= 1);
}

#[test]
fn a_board_is_full_at_the_most_cards_and_says_so() {
    let mut b = board();
    b.conn.execute_batch("PRAGMA foreign_keys = OFF; WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100000) INSERT INTO cards(title, created_at, updated_at) SELECT 't', 0, 0 FROM n;").unwrap();
    assert_eq!(b.counts().unwrap().cards, MAX_CARDS);
    assert_eq!(b.card_put(&new_card("one more")).err(), Some(Error::Refused("board_full")));
}

#[test]
fn the_boards_of_two_projects_are_apart_and_a_project_that_is_purged_is_gone() {
    let state = scratch();
    let boards = Boards::new(&state);
    let a = project::for_folder(&state, &scratch()).unwrap();
    let b2 = project::for_folder(&state, &scratch()).unwrap();
    boards.with(&a.id, |b| b.card_put(&new_card("in a")).map(|_| ())).unwrap();
    assert_eq!(boards.with(&b2.id, |b| b.counts().map(|c| c.cards)).unwrap(), 0);
    assert_eq!(boards.with("../etc", |_| Ok(())).err(), Some(Error::Refused("bad_project")));
    boards.purge(&a.id).unwrap();
    assert!(!state.join("boards").join(&a.id).exists());
    assert_eq!(project::get(&state, &a.id).err(), Some(Error::NotFound));
    assert!(boards.path(&b2.id).exists());
}

//! Tests of the card as an agent asks it (M27-P02, `cards.rs`): the request key, the options, the asker's own rights, and the replace. Each test works in a temporary folder of its own.

use super::cards::{option_ids, Ask, MAX_OPEN_PER_ASKER};
use crate::testing::scratch;
use super::*;

const YES_NO: &str = r#"[{"id":"A","text":"yes, deploy now","pro":"fast","con":"unreviewed"},{"id":"B","text":"no"}]"#;

fn board() -> Board {
    Board::open(&scratch().join("board.sqlite")).unwrap()
}

fn ask<'a>(title: &'a str, asker: &'a str, req: &'a str) -> Ask<'a> {
    Ask { title, body: "the body", options: YES_NO, recommendation: "A. tests pass", if_undecided: "B. keep waiting", not_approved: "pushing to main", asker, req }
}

#[test]
fn a_card_carries_the_dashboards_fields_and_is_made_once_with_an_event() {
    let mut b = board();
    let (card, made) = b.ask(&ask("Deploy?", "s1", "r1")).unwrap();
    assert!(made);
    assert_eq!((card.state.as_str(), card.ver, card.asker.as_str(), card.req.as_str(), card.replaces), ("open", 1, "s1", "r1", 0));
    assert_eq!((card.recommendation.as_str(), card.if_undecided.as_str(), card.not_approved.as_str()), ("A. tests pass", "B. keep waiting", "pushing to main"));
    assert_eq!(b.card_get(card.id).unwrap(), card);
    let kinds: Vec<String> = b.conn.prepare("SELECT kind FROM events").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(kinds, vec!["card.made"]);
}

#[test]
fn a_retried_ask_with_the_same_request_key_is_the_same_card_and_another_key_or_asker_is_a_new_one() {
    let mut b = board();
    let (first, _) = b.ask(&ask("Deploy?", "s1", "r1")).unwrap();
    let (again, made) = b.ask(&ask("Deploy? (retried words)", "s1", "r1")).unwrap();
    assert!(!made && again == first, "the retry returns the card as it is");
    assert_eq!(b.counts().unwrap().cards, 1);
    assert_ne!(b.ask(&ask("Deploy?", "s1", "r2")).unwrap().0.id, first.id, "another key");
    assert_ne!(b.ask(&ask("Deploy?", "s2", "r1")).unwrap().0.id, first.id, "another asker with the same key");
    assert_eq!(b.counts().unwrap().cards, 3);
    assert_ne!(b.ask(&ask("one", "s1", "")).unwrap().0.id, b.ask(&ask("two", "s1", "")).unwrap().0.id, "no key: no retry protection");
}

#[test]
fn the_options_are_a_short_list_of_ids_with_texts_and_nothing_else() {
    let mut b = board();
    fn bad(options: &str) -> Ask<'_> {
        Ask { options, ..ask("t", "s1", "") }
    }
    let too_many = format!("[{}]", (0..13).map(|i| format!(r#"{{"id":"{i}","text":"x"}}"#)).collect::<Vec<_>>().join(","));
    let long_text = format!(r#"[{{"id":"A","text":"{}"}}]"#, "x".repeat(301));
    for options in [
        "not json",
        r#"{"id":"A"}"#,
        r#"["A"]"#,
        r#"[{"id":"A"}]"#,
        r#"[{"id":"","text":"x"}]"#,
        r#"[{"id":"ABCD","text":"x"}]"#,
        r#"[{"id":"A b","text":"x"}]"#,
        r#"[{"id":"other","text":"x"}]"#,
        r#"[{"id":"A","text":"x"},{"id":"A","text":"y"}]"#,
        r#"[{"id":"A","text":"x","note":"extra"}]"#,
        r#"[{"id":"A","text":"x","pro":1}]"#,
        &too_many,
        &long_text,
    ] {
        assert_eq!(b.ask(&bad(options)).err(), Some(Error::Refused("bad_card")), "{options}");
    }
    assert!(b.ask(&bad("[]")).is_ok(), "a card with no options is answered in the person's own words");
    assert_eq!(option_ids(YES_NO), vec!["A", "B"]);
    assert_eq!(option_ids(r#"["yes","no"]"#), vec!["yes", "no"], "a card of P01 has plain words as its options");
    assert!(option_ids("garbage").is_empty());
}

#[test]
fn a_card_with_no_title_or_no_asker_or_too_long_a_field_is_refused() {
    let mut b = board();
    let long = "x".repeat(2001);
    let body = "x".repeat(64 * 1024 + 1);
    let title = "x".repeat(201);
    for a in [
        Ask { title: "", ..ask("t", "s1", "") },
        Ask { title: &title, ..ask("t", "s1", "") },
        Ask { title: "two\nlines", ..ask("t", "s1", "") },
        Ask { asker: "", ..ask("t", "s1", "") },
        Ask { body: &body, ..ask("t", "s1", "") },
        Ask { recommendation: &long, ..ask("t", "s1", "") },
        Ask { if_undecided: &long, ..ask("t", "s1", "") },
        Ask { not_approved: &long, ..ask("t", "s1", "") },
        Ask { req: "has space", ..ask("t", "s1", "") },
    ] {
        assert_eq!(b.ask(&a).err(), Some(Error::Refused("bad_card")), "{a:?}");
    }
    assert_eq!(b.counts().unwrap().cards, 0, "nothing was made");
}

#[test]
fn one_asker_cannot_fill_the_board_with_open_cards_but_a_replace_does_not_count_against_it() {
    let mut b = board();
    let mut last = 0;
    for i in 0..MAX_OPEN_PER_ASKER {
        last = b.ask(&ask(&format!("card {i}"), "s1", "")).unwrap().0.id;
    }
    assert_eq!(b.ask(&ask("one more", "s1", "")).err(), Some(Error::Refused("too_many_open")));
    assert!(b.ask(&ask("another asker", "s2", "")).is_ok(), "the limit is the asker's");
    assert!(b.replace(last, &ask("better words", "s1", "")).is_ok(), "a replace frees the place of the card it withdraws");
    b.withdraw_own(last - 1, "s1").unwrap();
    assert!(b.ask(&ask("now there is room", "s1", "")).is_ok());
}

#[test]
fn only_the_asker_withdraws_and_only_while_the_card_is_open() {
    let mut b = board();
    let (card, _) = b.ask(&ask("Deploy?", "s1", "")).unwrap();
    assert_eq!(b.withdraw_own(card.id, "s2").err(), Some(Error::Refused("not_asker")));
    assert_eq!(b.withdraw_own(99, "s1").err(), Some(Error::NotFound));
    let gone = b.withdraw_own(card.id, "s1").unwrap();
    assert_eq!((gone.state.as_str(), gone.ver), ("withdrawn", 2));
    assert_eq!(b.withdraw_own(card.id, "s1").err(), Some(Error::Refused("not_open")), "twice is refused, not silently done");
    let (second, _) = b.ask(&ask("Another?", "s1", "")).unwrap();
    b.answer(second.id, "A", "", "terminal").unwrap();
    assert_eq!(b.withdraw_own(second.id, "s1").err(), Some(Error::Refused("not_open")), "an answered card stays: the person's words are on it");
}

#[test]
fn a_replace_withdraws_the_old_card_and_links_the_new_one_in_one_step() {
    let mut b = board();
    let (old, _) = b.ask(&ask("Deploy?", "s1", "r1")).unwrap();
    let (new, made) = b.replace(old.id, &Ask { body: "clearer words", ..ask("Deploy the staging build?", "s1", "r2") }).unwrap();
    assert!(made);
    assert_eq!((new.replaces, new.body.as_str(), new.state.as_str()), (old.id, "clearer words", "open"));
    let old_now = b.card_get(old.id).unwrap();
    assert_eq!((old_now.state.as_str(), old_now.ver), ("withdrawn", 2));
    let said: Vec<(String, String)> = b.conn.prepare("SELECT kind, body FROM events WHERE kind = 'card.withdrawn'").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|r| r.unwrap()).collect();
    assert_eq!(said, vec![("card.withdrawn".to_string(), format!("replaced by {}", new.id))]);
    let (again, made_again) = b.replace(old.id, &ask("Deploy the staging build?", "s1", "r2")).unwrap();
    assert!(!made_again && again.id == new.id, "a retried replace is the card it made");
    assert_eq!(b.counts().unwrap().cards, 2);
}

#[test]
fn a_replace_is_refused_for_another_asker_a_closed_card_or_bad_words_and_changes_nothing() {
    let mut b = board();
    let (old, _) = b.ask(&ask("Deploy?", "s1", "")).unwrap();
    assert_eq!(b.replace(old.id, &ask("x", "s2", "")).err(), Some(Error::Refused("not_asker")));
    assert_eq!(b.replace(99, &ask("x", "s1", "")).err(), Some(Error::NotFound));
    assert_eq!(b.replace(old.id, &Ask { title: "", ..ask("x", "s1", "") }).err(), Some(Error::Refused("bad_card")));
    assert_eq!((b.counts().unwrap().cards, b.card_get(old.id).unwrap().state), (1, "open".to_string()), "the old card is still open and no new one exists");
    b.withdraw_own(old.id, "s1").unwrap();
    assert_eq!(b.replace(old.id, &ask("x", "s1", "")).err(), Some(Error::Refused("not_open")));
    assert_eq!(b.counts().unwrap().cards, 1);
}

#[test]
fn the_cards_of_an_asker_are_listed_oldest_first_and_filtered_by_state() {
    let mut b = board();
    let ids: Vec<i64> = (0..5).map(|i| b.ask(&ask(&format!("card {i}"), if i % 2 == 0 { "s1" } else { "s2" }, "")).unwrap().0.id).collect();
    b.withdraw_own(ids[2], "s1").unwrap();
    let titles = |rows: Vec<store::Card>| rows.into_iter().map(|c| c.title).collect::<Vec<_>>();
    assert_eq!(titles(b.cards_of(Some("s1"), None, 10).unwrap()), ["card 0", "card 2", "card 4"]);
    assert_eq!(titles(b.cards_of(Some("s1"), Some("open"), 10).unwrap()), ["card 0", "card 4"]);
    assert_eq!(titles(b.cards_of(None, Some("open"), 10).unwrap()), ["card 0", "card 1", "card 3", "card 4"]);
    assert_eq!(titles(b.cards_of(None, None, 2).unwrap()), ["card 3", "card 4"], "a limit keeps the newest");
}

#[test]
fn the_cards_of_a_session_that_goes_on_elsewhere_are_the_new_ones_until_they_are_finished() {
    let mut b = board();
    let id = |b: &mut Board, title: &str| b.ask(&ask(title, "s1", title)).unwrap().0.id;
    let (open, answered, done) = (id(&mut b, "open"), id(&mut b, "answered"), id(&mut b, "done"));
    let other = b.ask(&ask("another's", "s9", "r")).unwrap().0.id;
    for card in [answered, done] {
        b.answer(card, "A", "", "window").unwrap();
    }
    b.ack(done, "s1", "done").unwrap();
    assert_eq!(b.hand_over("s1", "s2").unwrap(), 2);
    let asker = |b: &Board, id: i64| b.card_get(id).unwrap().asker;
    assert_eq!([open, answered, done, other].map(|c| asker(&b, c)), ["s2", "s2", "s1", "s9"]);
    assert_eq!(b.delivery_get(answered).unwrap().lineage, "s2", "the answer is told to the session that goes on");
    assert_eq!(b.ack(answered, "s1", "seen").err(), Some(Error::Refused("not_asker")));
    b.ack(answered, "s2", "done").unwrap();
    assert_eq!(b.hand_over("s1", "s2").unwrap(), 0, "nothing is left to hand over");
}

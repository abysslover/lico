//! Tests of the automatic decisions (`auto.rs`): what is answered and what waits for the person, that it stays visible who decided, and that the person can correct it later.

use super::auto::{decides, recommended, set, since, AUTO, GRACE_MS};
use super::cards::Ask;
use super::tabs::Tab;
use super::*;
use crate::testing::scratch;

const TWO: &str = r#"[{"id":"A","text":"ship it"},{"id":"B","text":"wait"}]"#;

fn board() -> Board {
    Board::open(&scratch().join("board.sqlite")).unwrap()
}

fn asked(b: &mut Board, title: &str, recommendation: &str) -> i64 {
    b.ask(&Ask { title, options: TWO, recommendation, asker: "s1", ..Ask::default() }).unwrap().0.id
}

fn titles(b: &Board, tab: Tab) -> Vec<String> {
    b.tab_page(tab, None, 50).unwrap().0.into_iter().map(|r| r.title).collect()
}

#[test]
fn it_is_off_until_it_is_turned_on_and_leaves_a_moment_to_turn_it_off_again() {
    let state = scratch();
    assert!(since(&state).is_none() && !decides(&state, i64::MAX / 2));
    set(&state, true, 1_000).unwrap();
    assert!(!decides(&state, 1_000 + GRACE_MS - 1) && decides(&state, 1_000 + GRACE_MS));
    set(&state, true, 9_000).unwrap();
    assert_eq!(since(&state), Some(1_000), "turned on twice it is on since the first");
    set(&state, false, 0).unwrap();
    set(&state, false, 0).unwrap();
    assert!(since(&state).is_none());
    std::fs::write(state.join("automatic_decisions"), "no number").unwrap();
    assert!(!decides(&state, i64::MAX / 2), "what cannot be read is off");
}

#[test]
fn the_recommended_option_is_the_one_the_words_begin_with() {
    for (words, option) in [("A. it is small", Some("A")), ("b, safer", Some("B")), (" B", Some("B")), ("Both", None), ("", None), ("C. none of them", None)] {
        assert_eq!(recommended(TWO, words).as_deref(), option, "{words:?}");
    }
    assert_eq!(recommended("[]", "A. what"), None);
}

#[test]
fn every_open_card_gets_what_its_asker_recommends_and_one_without_a_recommendation_waits_for_the_person() {
    let mut b = board();
    let (one, two, none) = (asked(&mut b, "one", "A. small"), asked(&mut b, "two", "B. safe"), asked(&mut b, "none", ""));
    let own = asked(&mut b, "own", "A. small");
    b.answer(own, "B", "mine", "window").unwrap();
    assert_eq!(b.decide_open().unwrap(), [(one, "A".to_string()), (two, "B".to_string())]);
    assert!(b.decide_open().unwrap().is_empty());
    assert_eq!((b.answer_get(one).unwrap().by.as_str(), b.answer_get(own).unwrap().by.as_str()), (AUTO, "window"), "who decided is written with each answer");
    assert_eq!(b.card_get(none).unwrap().state, "open");
    assert_eq!(b.delivery_get(two).unwrap().state, "pending", "it is told like an answer of the person");
    assert_eq!((titles(&b, Tab::Automatic), b.tab_counts().unwrap().automatic, b.automatic_left().unwrap()), (vec!["two".to_string(), "one".into()], 2, 2));
    let by: Vec<(String, String)> = b.tab_page(Tab::All, None, 50).unwrap().0.into_iter().map(|r| (r.title, r.by)).collect();
    assert!(by.contains(&("one".into(), AUTO.into())) && by.contains(&("own".into(), "window".into())) && by.contains(&("none".into(), String::new())), "{by:?}");
}

#[test]
fn a_card_kept_by_the_person_leaves_the_tab_stays_closed_and_still_says_that_it_was_automatic() {
    let mut b = board();
    let id = asked(&mut b, "one", "A. small");
    b.decide_open().unwrap();
    b.delivery_told(id, 5, false, false).unwrap();
    b.ack(id, "s1", "done").unwrap();
    assert_eq!(b.automatic_left().unwrap(), 1, "also when the asker is done with it");
    let kept = b.change(id, "A", "", false, "window").unwrap();
    assert_eq!((kept.state.as_str(), b.automatic_left().unwrap(), b.deliveries_live().unwrap().len()), ("done", 0, 0), "nobody is told of it");
    let by: Vec<String> = b.answers_of(id).unwrap().into_iter().map(|a| a.by).collect();
    assert_eq!(by, [AUTO, "window"]);
}

#[test]
fn a_correction_reaches_the_asker_also_when_it_had_closed_the_card() {
    let mut b = board();
    let id = asked(&mut b, "one", "A. small");
    b.decide_open().unwrap();
    b.delivery_told(id, 5, false, false).unwrap();
    b.ack(id, "s1", "done").unwrap();
    assert!(!b.corrects_automatic(id).unwrap());
    assert_eq!(b.change(id, "B", "", true, "window").unwrap().state, "answered", "there is work again");
    assert!(b.corrects_automatic(id).unwrap());
    let live = b.deliveries_live().unwrap();
    assert!(live.len() == 1 && live[0].change_due && live[0].told_option == "A", "{live:?}");
    b.delivery_change_told(id, 9).unwrap();
    assert_eq!(b.ack(id, "s1", "done").unwrap().state, "done", "and it can be done with it again");
    // a card the person answered and the asker closed stays as it is
    let own = asked(&mut b, "own", "A. small");
    b.answer(own, "A", "", "window").unwrap();
    b.delivery_told(own, 5, false, false).unwrap();
    b.ack(own, "s1", "done").unwrap();
    assert_eq!(b.change(own, "B", "", true, "window").err(), Some(Error::Refused("not_changeable")));
}

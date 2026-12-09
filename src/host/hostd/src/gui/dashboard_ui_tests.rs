//! Tests of the Dashboard panel (`M27-P04`).
use super::*;
use serde_json::json;

fn card(id: i64, state: &str, delivery: &str) -> CardView {
    CardView::from_json(&json!({"card": id, "title": format!("title {id}"), "state": state, "asker": "s1", "created_at": 1_000_000, "options": [{"id": "a", "text": "Do it", "pro": "fast", "con": "risky"}, {"id": "b", "text": "Wait"}], "recommendation": "a. because", "delivery": {"state": delivery}, "revision": 1})).expect("a card")
}

fn name(_: &str) -> String {
    "Claude".to_string()
}

#[test]
fn the_counts_say_open_waiting_and_answered() {
    let d = Dashboard { cards: vec![card(1, "open", ""), card(2, "open", ""), card(3, "answered", "waiting"), card(4, "answered", "told"), card(5, "withdrawn", "")], ..Dashboard::default() };
    let rows = d.rows(2_000, &name);
    assert_eq!(rows[0].0, "Open 2   Waiting 1   Answered 2");
}

#[test]
fn an_empty_board_and_a_board_with_nothing_open_say_so_in_the_owners_words() {
    let none = Dashboard::default().rows(0, &name);
    assert!(none.iter().any(|r| r.0 == "No cards yet. An agent in this folder asks here with the tool decision."));
    let done = Dashboard { cards: vec![card(1, "answered", "told")], ..Dashboard::default() };
    assert!(done.rows(0, &name).iter().any(|r| r.0 == "No decisions are waiting for you."));
}

#[test]
fn an_open_card_shows_its_options_with_for_and_against_and_one_send_and_nothing_to_click_but_the_options() {
    let mut d = Dashboard { cards: vec![card(7, "open", "")], expanded: Some(7), ..Dashboard::default() };
    let rows = d.rows(2_000, &name);
    let texts: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert!(texts.iter().any(|t| t.contains("A  Do it") && t.contains("recommended")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("For: fast")) && texts.iter().any(|t| t.contains("Against: risky")));
    assert!(texts.contains(&"        Write a note if you like, choose an option, then press Send."));
    assert_eq!(rows.iter().filter(|r| r.1 == Row::Send).count(), 1, "one Send, in the card");
    assert_eq!(rows.iter().filter(|r| matches!(r.1, Row::Option(_))).count(), 3, "two options and the person's own words");
    d.chosen = Some("b".into());
    assert!(d.rows(2_000, &name).iter().any(|r| r.0.contains("(*) B")), "the choice is marked");
}

#[test]
fn an_answered_card_offers_a_change_with_the_tick_box_and_says_how_often_it_was_changed() {
    let mut c = card(8, "answered", "told");
    c.revision = 3;
    let mut d = Dashboard { cards: vec![c], expanded: Some(8), earlier: Some("a".into()), tell: true, ..Dashboard::default() };
    let rows = d.rows(2_000, &name);
    assert!(rows.iter().any(|r| r.0.contains("Changed 2 times")));
    assert!(rows.iter().any(|r| r.0.contains("A") && r.0.contains("Your answer")) && !rows.iter().any(|r| r.0.contains("Earlier")), "the answer that stands is called the person's answer until a change is asked for");
    assert!(rows.iter().any(|r| r.1 == Row::Change) && !rows.iter().any(|r| matches!(r.1, Row::Option(_))), "the options come back only when a change is asked for");
    d.changing = true;
    let rows = d.rows(2_000, &name);
    assert!(rows.iter().any(|r| r.0.contains("[x] Tell the session about the change") && r.1 == Row::Tell));
    assert!(rows.iter().any(|r| r.0.contains("(=) A") && r.0.contains("Earlier")), "while changing, the old choice is marked Earlier");
    assert!(rows.iter().any(|r| r.0.contains("Save change") && r.1 == Row::Send));
}

#[test]
fn only_a_page_of_cards_is_shown_and_the_pages_turn_by_clicks_on_the_edge_lines() {
    let cards: Vec<CardView> = (1..=12).map(|i| card(i, "open", "")).collect();
    let mut d = Dashboard { cards, ..Dashboard::default() };
    let first = d.rows(0, &name);
    assert_eq!(VISIBLE, 5, "the owner reads five cards at a time");
    assert_eq!(first.iter().filter(|r| matches!(r.1, Row::Card(_))).count(), 5);
    assert!(first.iter().any(|r| r.1 == Row::Later) && !first.iter().any(|r| r.1 == Row::Earlier));
    d.top = VISIBLE;
    assert!(d.rows(0, &name).iter().any(|r| r.1 == Row::Earlier));
}

#[test]
fn a_refusal_of_the_host_is_said_in_plain_words() {
    assert_eq!(refusal("stale"), "This card changed. Look again.");
    assert_eq!(refusal("host_timeout"), "The host did not answer in time.");
    assert_eq!(refusal("weird"), "not sent (weird)");
}

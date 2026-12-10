//! Tests of the Dashboard panel (`M27-P04`).
use super::super::board_ui::{Look, Mark};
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

#[test]
fn the_second_line_is_the_four_tabs_with_the_hosts_counts_and_the_one_on_the_screen_marked() {
    let d = Dashboard { counts: Some([2, 1, 4, 7]), tab: 1, cards: vec![card(1, "answered", "waiting")], ..Dashboard::default() };
    let lines = d.lines(2_000, &name);
    assert_eq!(lines[1].text, "Unanswered 2   [Recorded 1]   Decided 4   All 7");
    assert_eq!(lines[1].row, Row::Tabs, "the arrows stop on the tabs");
    let Look::Tabs(tabs) = &lines[1].look else { panic!("{:?}", lines[1].look) };
    assert_eq!(tabs.iter().map(|t| (t.name.as_str(), t.count, t.active)).collect::<Vec<_>>(), [("Unanswered", 2, false), ("Recorded", 1, true), ("Decided", 4, false), ("All", 7, false)]);
}

#[test]
fn without_the_hosts_counts_the_tabs_are_counted_from_the_cards_held_by_the_hosts_rule() {
    let d = Dashboard { cards: vec![card(1, "open", ""), card(2, "answered", "waiting"), card(3, "answered", "told"), card(4, "withdrawn", ""), card(5, "answered", "pending")], ..Dashboard::default() };
    assert_eq!(d.tab_counts(), [1, 2, 2, 5], "pending and waiting are Recorded; told and withdrawn are Decided");
}

#[test]
fn a_row_of_the_board_has_the_same_words_in_its_text_and_in_its_columns() {
    let d = Dashboard { cards: vec![card(7, "answered", "told"), card(8, "open", "")], expanded: Some(8), ..Dashboard::default() };
    let lines = d.lines(1_000 + 7_200, &name);
    let head = lines.iter().position(|l| matches!(l.look, Look::Head(_))).expect("a heading over the rows");
    let Look::Row { mark, cells, open, focused } = &lines[head + 1].look else { panic!("{:?}", lines[head + 1].look) };
    assert_eq!((*mark, cells.as_slice(), *open, *focused), (Mark::Decided, ["decided", "title 7", "Claude", "2h"].map(String::from).as_slice(), false, false));
    assert!(lines[head + 1].text.contains("decided") && lines[head + 1].text.contains("title 7"));
    let Look::Row { mark, open, .. } = &lines[head + 2].look else { panic!("{:?}", lines[head + 2].look) };
    assert_eq!((*mark, *open), (Mark::Open, true), "the card that is open is the lit row");
    assert!(lines.iter().filter(|l| matches!(l.look, Look::Radio { .. })).count() == 3 && lines.iter().any(|l| matches!(&l.look, Look::Button { label, .. } if label == "Send")) && lines.iter().any(|l| l.look == Look::Note));
}

#[test]
fn the_ring_goes_to_the_line_the_arrows_are_on_and_to_the_open_tab_when_that_is_the_tabs_line() {
    let d = Dashboard { cards: vec![card(1, "open", "")], tab: 2, focus: Some(1), ..Dashboard::default() };
    let lines = d.lines(0, &name);
    let Look::Tabs(tabs) = &lines[1].look else { panic!() };
    assert_eq!(tabs.iter().map(|t| t.focused).collect::<Vec<_>>(), [false, false, true, false]);
    let d = Dashboard { focus: Some(Dashboard::stops(&d.rows(0, &name))[1]), ..d };
    let lines = d.lines(0, &name);
    assert!(lines.iter().filter(|l| matches!(&l.look, Look::Row { focused: true, .. })).count() == 1);
}

#[test]
fn the_pager_lines_show_for_a_page_before_by_cursor_and_a_page_after_by_the_cursor_of_the_host() {
    let first = Dashboard { cards: vec![card(1, "open", "")], next: Some("c".into()), ..Dashboard::default() }.rows(0, &name);
    assert!(first.iter().any(|r| r.1 == Row::Later) && !first.iter().any(|r| r.1 == Row::Earlier));
    let second = Dashboard { cards: vec![card(1, "open", "")], trail: vec!["c".into()], ..Dashboard::default() }.rows(0, &name);
    assert!(second.iter().any(|r| r.1 == Row::Earlier) && !second.iter().any(|r| r.1 == Row::Later));
}

#[test]
fn the_answer_that_stands_is_the_chosen_round_choice_until_a_change_is_asked_for() {
    let radio_on = |d: &Dashboard, label: &str| d.lines(0, &name).iter().find_map(|l| match &l.look { Look::Radio { on, label: l2, .. } if l2.starts_with(label) => Some(*on), _ => None }).expect("a round choice");
    let d = Dashboard { cards: vec![card(8, "answered", "told")], expanded: Some(8), earlier: Some("a".into()), ..Dashboard::default() };
    assert!(radio_on(&d, "A") && !radio_on(&d, "B"), "the person's answer is drawn chosen");
    let changing = Dashboard { changing: true, chosen: Some("b".into()), ..d };
    assert!(!radio_on(&changing, "A") && radio_on(&changing, "B"), "while changing, the choice is the new one");
}

/// The measure of `M27-P04c-S4`: a page of 5,000 rows (far more than a window holds) is turned into lines and looks in well under a frame (16 ms in a release build; the bound here is for the slower debug build the unit tests are).
#[test]
fn five_thousand_rows_become_lines_and_looks_inside_the_frame_budget() {
    let cards: Vec<CardView> = (1..=5_000).map(|i| card(i, if i % 3 == 0 { "open" } else { "answered" }, "told")).collect();
    let d = Dashboard { cards, per_page: 5_000, ..Dashboard::default() };
    let t = std::time::Instant::now();
    let lines = d.lines(10_000, &name);
    let took = t.elapsed();
    eprintln!("5,000 rows laid out in {took:?}");
    assert_eq!(lines.iter().filter(|l| matches!(l.look, Look::Row { .. })).count(), 5_000);
    assert!(took < std::time::Duration::from_millis(150), "{took:?}");
}

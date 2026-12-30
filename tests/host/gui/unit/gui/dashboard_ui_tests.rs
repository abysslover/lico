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

/// The lines of the card that is open, as the Dashboard shows it in a window of 60 rows and 100 columns.
fn page(d: &Dashboard) -> Vec<Line> {
    d.card_lines(2_000, &name, (60, 100))
}

fn texts(lines: &[Line]) -> Vec<&str> {
    lines.iter().map(|l| l.text.as_str()).collect()
}

#[test]
fn the_dump_counts_open_waiting_and_answered() {
    let d = Dashboard { cards: vec![card(1, "open", ""), card(2, "open", ""), card(3, "answered", "waiting"), card(4, "answered", "told"), card(5, "withdrawn", "")], ..Dashboard::default() };
    assert_eq!(d.counts(), (2, 1, 2));
}

#[test]
fn an_empty_board_and_a_board_with_nothing_open_say_so_in_one_line_in_the_middle() {
    let said = |d: &Dashboard| d.lines(0, &name).into_iter().filter_map(|l| match l.look { Look::Middle(words) => Some(words), _ => None }).collect::<Vec<_>>();
    assert_eq!(said(&Dashboard::default()), ["No cards yet. An agent asks here when it needs your decision."]);
    assert_eq!(said(&Dashboard { counts: Some([0, 0, 3, 3, 0]), ..Dashboard::default() }), ["Nothing waits for you."]);
    assert_eq!(said(&Dashboard { counts: Some([2, 0, 0, 2, 0]), tab: 2, ..Dashboard::default() }), ["Nothing here."]);
    assert!(said(&Dashboard { cards: vec![card(1, "open", "")], ..Dashboard::default() }).is_empty());
}

#[test]
fn an_open_card_stands_alone_with_what_speaks_for_and_against_each_option_and_one_send() {
    let mut d = Dashboard { cards: vec![card(7, "open", ""), card(8, "open", "")], expanded: Some(7), ..Dashboard::default() };
    let lines = page(&d);
    let shown = texts(&lines);
    assert_eq!((lines[0].row.clone(), shown[0]), (Row::Back, "  < Back"));
    assert!(shown.contains(&"  title 7") && !shown.iter().any(|t| t.contains("title 8")), "{shown:?}");
    assert!(shown.contains(&"  Claude, 16m ago"), "{shown:?}");
    assert!(shown.iter().any(|t| t.contains("A  Do it") && t.contains("Recommended")), "{shown:?}");
    assert!(shown.iter().any(|t| t.trim() == "+ fast") && shown.iter().any(|t| t.trim() == "\u{2212} risky") && shown.iter().any(|t| t.trim() == "because"), "the reason without the letter of the option: {shown:?}");
    assert_eq!(lines.iter().filter(|l| l.row == Row::Send).count(), 1, "one Send");
    assert_eq!(lines.iter().filter(|l| matches!(l.row, Row::Option(_))).count(), 3, "two options and the person's own words");
    assert!(lines.iter().any(|l| l.look == Look::Note) && d.takes_a_note());
    d.chosen = Some("b".into());
    assert!(page(&d).iter().any(|l| l.text.contains("(*) B")), "the choice is marked");
}

#[test]
fn an_answered_card_has_the_form_of_the_question_with_the_answer_marked_and_a_change_only_adds_the_note_and_the_tick_box() {
    let mut c = card(8, "answered", "told");
    c.revision = 3;
    let mut d = Dashboard { cards: vec![c], expanded: Some(8), earlier: Some("a".into()), earlier_note: "but slowly".into(), tell: true, ..Dashboard::default() };
    let form = |d: &Dashboard| -> Vec<String> { page(d).iter().filter_map(|l| match &l.look { Look::Radio { label, .. } => Some(label.clone()), _ => None }).collect() };
    let asked = form(&Dashboard { cards: vec![card(8, "open", "")], expanded: Some(8), ..Dashboard::default() });
    assert_eq!((form(&d), asked.len()), (asked.clone(), 3), "every option in the order it was asked, and the person's own words");
    let lines = page(&d);
    let shown = texts(&lines);
    assert!(shown.contains(&"  Claude, 16m ago, answer changed 2 times"), "{shown:?}");
    let at = |words: &str| shown.iter().position(|t| t.trim() == words).unwrap_or_else(|| panic!("{words}: {shown:?}"));
    assert!(at("(*) A  Do it   Recommended, your answer now") < at("but slowly") && at("but slowly") < at("+ fast") && at("+ fast") < at("( ) B  Wait"), "{shown:?}");
    assert!(lines.iter().any(|l| l.row == Row::Change) && !lines.iter().any(|l| l.look == Look::Note) && !d.takes_a_note());
    d.changing = true;
    let lines = page(&d);
    let shown = texts(&lines);
    assert_eq!(form(&d), asked);
    assert!(lines.iter().any(|l| l.text.contains("[x] Tell the session about the change") && l.row == Row::Tell));
    assert!(shown.iter().any(|t| t.contains("( ) A") && t.contains("your answer now")) && shown.iter().any(|t| t.contains("( ) B")), "{shown:?}");
    assert!(lines.iter().any(|l| l.text.contains("Save change") && l.row == Row::Send) && d.takes_a_note());
}

#[test]
fn a_press_on_another_option_of_an_answered_card_begins_the_change_and_one_on_the_answer_does_nothing() {
    let mut a = super::super::scroll_oracle::app(1.0, false);
    a.panel_open(Step::Dashboard);
    a.ui.panel.as_mut().unwrap().dashboard = Some(Dashboard { cards: vec![card(8, "answered", "told")], expanded: Some(8), earlier: Some("a".into()), tell: true, ..Dashboard::default() });
    let line = |a: &App, id: &str| a.dashboard_rows().iter().position(|r| r.1 == Row::Option(id.into())).unwrap();
    let state = |a: &App| a.dashboard_ref().map(|d| (d.changing, d.chosen.clone())).unwrap();
    let on = line(&a, "a");
    assert!(!a.dashboard_click(on));
    assert_eq!(state(&a), (false, None));
    let on = line(&a, "b");
    assert!(a.dashboard_click(on));
    assert_eq!(state(&a), (true, Some("b".into())), "nothing is sent before `Save change`");
    assert!(a.dashboard_rows().iter().any(|r| r.0.contains("(*) B")) && a.dashboard_rows().iter().any(|r| r.0.contains("Save change")));
}

#[test]
fn an_answer_in_the_persons_own_words_is_shown_as_those_words() {
    let d = Dashboard { cards: vec![card(8, "answered", "waiting")], expanded: Some(8), earlier: Some("other".into()), earlier_note: "Both, one after the other".into(), ..Dashboard::default() };
    let lines = page(&d);
    let shown = texts(&lines);
    let own = shown.iter().position(|t| t.contains("(*) Other (your own words)   Your answer now")).unwrap_or_else(|| panic!("{shown:?}"));
    assert!(shown[own + 1].trim() == "Both, one after the other" && ["( ) A  Do it", "( ) B  Wait"].iter().all(|o| shown.iter().any(|t| t.contains(o))) && shown.contains(&"  Claude, 16m ago, not delivered yet"), "{shown:?}");
    let withdrawn = page(&Dashboard { cards: vec![card(9, "withdrawn", "")], expanded: Some(9), ..Dashboard::default() });
    assert!(withdrawn.iter().all(|l| matches!(l.row, Row::Nothing | Row::Back)) && texts(&withdrawn).contains(&"  Claude, 16m ago, withdrawn"), "{withdrawn:?}");
}

#[test]
fn the_reason_of_a_recommendation_leaves_out_only_the_letter_that_stands_alone() {
    let said = |words: &str| CardView { recommendation: words.into(), ..card(1, "open", "") }.reason().to_string();
    for (words, reason) in [("a. it is small", "it is small"), ("A: it is small", "it is small"), ("Option A, it is small", "it is small"), ("(A) it is small", "it is small"), ("A\u{c548}\u{c744} \u{ad8c}\u{d569}\u{b2c8}\u{b2e4}.", "A\u{c548}\u{c744} \u{ad8c}\u{d569}\u{b2c8}\u{b2e4}."), ("neither. wait", "neither. wait")] {
        assert_eq!(said(words), reason, "{words}");
    }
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
    assert_eq!(refusal("weird"), "Not sent: something went wrong (weird).");
}

#[test]
fn the_first_line_is_the_tabs_that_say_something_with_the_hosts_counts_and_the_one_on_the_screen_marked() {
    let d = Dashboard { counts: Some([2, 1, 4, 7, 0]), tab: 1, cards: vec![card(1, "answered", "waiting")], ..Dashboard::default() };
    let lines = d.lines(2_000, &name);
    assert_eq!((lines[0].text.as_str(), &lines[0].row), ("[Decisions 2]   Usage   Search", &Row::Tabs), "the arrows stop on the top-level tabs");
    let Look::Tabs(main_tabs) = &lines[0].look else { panic!("{:?}", lines[0].look) };
    assert_eq!(main_tabs.iter().map(|t| (t.name.as_str(), t.count, t.active)).collect::<Vec<_>>(), [("Decisions", 2, true), ("Usage", 0, false), ("Search", 0, false)]);
    let sub = lines.iter().find(|l| l.row == Row::SubTabs).expect("card sub-tabs line");
    assert_eq!(sub.text.as_str(), "Unanswered 2   [Recorded 1]   Decided 4   All 7");
    let Look::SubTabs(tabs) = &sub.look else { panic!("{:?}", sub.look) };
    assert_eq!(tabs.iter().map(|t| (t.name.as_str(), t.count, t.active)).collect::<Vec<_>>(), [("Unanswered", 2, false), ("Recorded", 1, true), ("Decided", 4, false), ("All", 7, false)]);
    let sub_of = |counts, tab| Dashboard { counts: Some(counts), tab, ..Dashboard::default() }.lines(0, &name).into_iter().find(|l| l.row == Row::SubTabs).unwrap().text;
    assert_eq!(sub_of([2, 0, 0, 2, 0], 0), "[Unanswered 2]   Decided", "Recorded is empty and All would say the same as Unanswered");
    assert_eq!(sub_of([2, 0, 5, 7, 0], 0), "[Unanswered 2]   Decided 5   All 7");
    assert_eq!(sub_of([0, 0, 0, 0, 0], 1), "Unanswered   [Recorded]   Decided", "the tab on the screen stays");
}

#[test]
fn without_the_hosts_counts_the_tabs_are_counted_from_the_cards_held_by_the_hosts_rule() {
    let d = Dashboard { cards: vec![card(1, "open", ""), card(2, "answered", "waiting"), card(3, "answered", "told"), card(4, "withdrawn", ""), card(5, "answered", "pending")], ..Dashboard::default() };
    assert_eq!(d.tab_counts(), [1, 2, 2, 5, 0], "pending and waiting are Recorded; told and withdrawn are Decided");
}

#[test]
fn a_card_is_one_line_with_its_dot_its_title_what_became_of_it_who_asked_and_when_and_room_under_it() {
    let answered = |id, delivery, answer: &str| CardView { answer: answer.into(), ..card(id, "answered", delivery) };
    let d = Dashboard { cards: vec![card(8, "open", ""), answered(7, "told", "Do it"), answered(6, "waiting", "Wait"), card(5, "withdrawn", "")], ..Dashboard::default() };
    let lines = d.lines(1_000 + 7_200, &name);
    let rows: Vec<(Mark, String, Vec<String>)> = lines.iter().filter_map(|l| match &l.look { Look::Row { mark, tail, cells, .. } => Some((*mark, tail.clone(), cells.clone())), _ => None }).collect();
    let cells = |title: &str| ["", title, "Claude", "2h"].map(String::from).to_vec();
    assert_eq!(rows, [(Mark::Open, String::new(), cells("title 8")), (Mark::Decided, "Do it".into(), cells("title 7")), (Mark::Recorded, "Wait, not delivered yet".into(), cells("title 6")), (Mark::Withdrawn, "withdrawn".into(), cells("title 5"))]);
    for (i, line) in lines.iter().enumerate().filter(|(_, l)| matches!(l.row, Row::Card(_))) {
        assert_eq!((lines[i + 1].text.as_str(), &lines[i + 1].row), (" ", &Row::Nothing), "room under {:?}", line.text);
    }
    assert!(lines.iter().any(|l| l.text.contains("decided") && l.text.contains("title 7   Do it   Claude   2h")), "the text says what the picture says");
}

#[test]
fn the_ring_goes_to_the_line_the_arrows_are_on_and_to_the_open_tab_when_that_is_the_tabs_line() {
    let d = Dashboard { cards: vec![card(1, "open", "")], tab: 2, focus: Some(0), ..Dashboard::default() };
    let lines = d.lines(0, &name);
    let Look::Tabs(tabs) = &lines[0].look else { panic!() };
    assert_eq!(tabs.iter().map(|t| (t.at, t.focused)).collect::<Vec<_>>(), [(MAIN_DECISIONS, true), (NUMBERS, false), (SEARCH, false)]);
    let stops = Dashboard::stops(&d.rows(0, &name));
    let d_sub = Dashboard { focus: Some(stops[1]), ..d.clone() };
    let lines_sub = d_sub.lines(0, &name);
    let Look::SubTabs(sub) = &lines_sub[stops[1]].look else { panic!() };
    assert_eq!(sub.iter().map(|t| (t.at, t.focused)).collect::<Vec<_>>(), [(0, false), (2, true)]);
    let d_row = Dashboard { focus: Some(stops[2]), ..d };
    let lines_row = d_row.lines(0, &name);
    assert!(lines_row.iter().filter(|l| matches!(&l.look, Look::Row { focused: true, .. })).count() == 1);
}

#[test]
fn the_pager_lines_show_for_a_page_before_by_cursor_and_a_page_after_by_the_cursor_of_the_host() {
    let first = Dashboard { cards: vec![card(1, "open", "")], next: Some("c".into()), ..Dashboard::default() }.rows(0, &name);
    assert!(first.iter().any(|r| r.1 == Row::Later) && !first.iter().any(|r| r.1 == Row::Earlier));
    let second = Dashboard { cards: vec![card(1, "open", "")], trail: vec!["c".into()], ..Dashboard::default() }.rows(0, &name);
    assert!(second.iter().any(|r| r.1 == Row::Earlier) && !second.iter().any(|r| r.1 == Row::Later));
}

#[test]
fn while_the_answer_is_changed_the_round_choice_is_the_new_one() {
    let d = Dashboard { cards: vec![card(8, "answered", "told")], expanded: Some(8), earlier: Some("a".into()), changing: true, chosen: Some("b".into()), ..Dashboard::default() };
    let on: Vec<bool> = page(&d).iter().filter_map(|l| match &l.look { Look::Radio { on, .. } => Some(*on), _ => None }).collect();
    assert_eq!(on, [false, true, false]);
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

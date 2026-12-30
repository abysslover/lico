//! `M27-P04c-S2`: the Dashboard's talks with the host: the page of a tab and its counts, the cursor of the pages, the tab that is chosen, the card that is opened, and the request that waits for a change.
//! The host here is a few lines that answer (the host's side is in `board_ops/list_tests.rs`, the window's in `tests/stage/tests/all/window/sessions/dashboard_window.rs`).

use serde_json::{json, Value};

use super::super::dashboard_ui::{Row, VISIBLE};
use super::super::panel::sendto::tests::fake_host;
use super::super::scroll_oracle::app;
use super::*;
use lico_host::handoff::Scratch;

fn slim(id: i64, title: &str, state: &str, delivery: &str) -> Value {
    json!({"card": id, "title": title, "state": state, "tab": "x", "asker": "s1", "created_at": 1_000_000, "updated_at": 1_000_000 + id, "delivery": delivery})
}

fn page(rows: Vec<Value>, counts: [u64; 4], next: Option<&str>, rev: u64) -> Value {
    json!({"ok": 1, "tab": "x", "counts": {"unanswered": counts[0], "recorded": counts[1], "decided": counts[2], "all": counts[3]}, "rows": rows, "next": next, "rev": rev})
}

fn full(id: i64, state: &str) -> Value {
    json!({"ok": 1, "card": id, "title": format!("title {id}"), "body": "the body", "state": state, "asker": "s1", "created_at": 1_000_000, "options": [{"id": "a", "text": "Do it"}, {"id": "b", "text": "Wait"}], "delivery": {"state": "told"}, "revision": 1, "answer": {"option": "b"}})
}

fn open_window(socket: &str) -> App {
    let mut a = app(1.0, false);
    a.socket = socket.into();
    a.ui.sidebar.global_scope = false;
    a.ui.sidebar.ssh_host = None;
    a.ui.sidebar.cwd = "/work/repo".into();
    a.ui.fixed_now = Some(2_000);
    a
}

fn d(a: &App) -> &Dashboard {
    a.ui.panel.as_ref().and_then(|p| p.dashboard.as_ref()).expect("the Dashboard is open")
}

#[test]
fn opening_asks_for_the_first_page_of_the_first_tab_and_keeps_the_counts_the_cursor_and_the_revision() {
    let dir = Scratch::new("dash-open");
    let (socket, host) = fake_host(&dir, vec![page(vec![slim(2, "second", "open", ""), slim(1, "first", "open", "")], [2, 1, 4, 7], Some("90-2"), 11)]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    assert_eq!(host.join().unwrap(), [json!({"op": "decision.list", "dir": "/work/repo", "tab": "unanswered", "limit": VISIBLE})], "no cursor on the first page, and no more than a page");
    let dash = d(&a);
    assert_eq!((dash.counts, dash.rev, dash.next.clone(), dash.cards.len(), dash.tab), (Some([2, 1, 4, 7, 0]), 11, Some("90-2".into()), 2, 0));
    assert_eq!(dash.cards[0].title, "second");
    let top = a.dashboard_rows();
    assert_eq!(top[0].0, "[Decisions 2]   Usage   Search");
    assert_eq!(top.iter().find(|r| r.1 == Row::SubTabs).unwrap().0, "[Unanswered 2]   Recorded 1   Decided 4   All 7");
    assert_eq!(a.panel_view().unwrap().0, "Dashboard  repo", "the name of the folder and not its path");
}

#[test]
fn a_tab_asks_for_its_own_first_page_and_forgets_the_cursors_of_the_tab_before() {
    let dir = Scratch::new("dash-tab");
    let decided = page(vec![slim(1, "done", "answered", "told")], [2, 0, 1, 3], None, 3);
    let (socket, host) = fake_host(&dir, vec![page(vec![slim(2, "second", "open", "")], [2, 0, 1, 3], Some("5-2"), 3), decided.clone(), decided]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    a.dashboard_mut().unwrap().trail.push("5-9".into());
    a.dashboard_tab(2);
    assert_eq!((d(&a).tab, d(&a).trail.len(), d(&a).cards[0].title.as_str()), (2, 0, "done"));
    a.dashboard_tab(2);
    let asked = host.join().unwrap();
    assert_eq!(asked[1], json!({"op": "decision.list", "dir": "/work/repo", "tab": "decided", "limit": VISIBLE}), "the first page of the other tab: no cursor of the tab before");
    assert_eq!(asked.len(), 2, "the tab that is on the screen is not asked again by a press on it");
}

#[test]
fn the_pages_turn_by_the_cursor_the_host_gave_and_back_by_the_one_before() {
    let dir = Scratch::new("dash-pages");
    let first = page(vec![slim(9, "nine", "open", "")], [9, 0, 0, 9], Some("c1"), 1);
    let second = page(vec![slim(8, "eight", "open", "")], [9, 0, 0, 9], Some("c2"), 1);
    let (socket, host) = fake_host(&dir, vec![first.clone(), second, first]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    a.dashboard_turn(true);
    assert_eq!((d(&a).trail.clone(), d(&a).cards[0].title.as_str()), (vec!["c1".to_string()], "eight"));
    a.dashboard_turn(false);
    assert!(d(&a).trail.is_empty() && d(&a).cards[0].title == "nine");
    a.dashboard_turn(false);
    let asked = host.join().unwrap();
    assert_eq!(asked.len(), 3, "Earlier on the first page asks nothing");
    assert_eq!(asked[1]["cursor"], json!("c1"));
    assert!(asked[2].get("cursor").is_none(), "back on the first page there is no cursor");
}

#[test]
fn the_last_page_has_no_later_and_a_later_without_a_cursor_asks_nothing() {
    let dir = Scratch::new("dash-last");
    let (socket, host) = fake_host(&dir, vec![page(vec![slim(1, "only", "open", "")], [1, 0, 0, 1], None, 1)]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    a.dashboard_turn(true);
    assert_eq!(host.join().unwrap().len(), 1);
    assert!(a.dashboard_rows().iter().all(|r| r.1 != Row::Later));
}

#[test]
fn opening_a_card_reads_it_whole_with_decision_get_and_a_change_of_the_board_keeps_it_open() {
    let dir = Scratch::new("dash-card");
    let mut row = slim(4, "title 4", "answered", "told");
    row["answer"] = json!("Wait");
    let list = page(vec![row], [0, 0, 1, 1], None, 5);
    let (socket, host) = fake_host(&dir, vec![list.clone(), full(4, "answered"), list, full(4, "answered")]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    assert!(d(&a).cards[0].options.is_empty(), "the page holds only the slim row");
    a.dashboard_expand(0);
    assert_eq!((d(&a).expanded, d(&a).earlier.clone(), d(&a).cards[0].options.len()), (Some(4), Some("b".into()), 2));
    a.dashboard_load();
    assert_eq!((d(&a).expanded, d(&a).cards[0].options.len()), (Some(4), 2), "the card that is open is read again after the page");
    assert_eq!(d(&a).cards[0].answer, "Wait", "the list keeps the words of the answer when the card was read whole");
    let asked = host.join().unwrap();
    assert_eq!(asked[1], json!({"op": "decision.get", "dir": "/work/repo", "card": 4}));
}

#[test]
fn a_card_that_left_the_tab_closes_with_the_page() {
    let dir = Scratch::new("dash-left");
    let (socket, host) = fake_host(&dir, vec![page(vec![slim(4, "t", "open", "")], [1, 0, 0, 1], None, 1), full(4, "open"), page(Vec::new(), [0, 0, 1, 1], None, 2)]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    a.dashboard_expand(0);
    a.dashboard_mut().unwrap().chosen = Some("a".into());
    a.dashboard_load();
    host.join().unwrap();
    assert_eq!((d(&a).expanded, d(&a).chosen.clone(), d(&a).cards.len()), (None, None, 0));
}

#[test]
fn the_request_that_waits_is_taken_only_when_it_is_the_one_asked_last_and_reads_the_page_again_only_on_a_change() {
    let dir = Scratch::new("dash-held");
    let (socket, host) = fake_host(&dir, vec![page(vec![slim(1, "a", "open", "")], [1, 0, 0, 1], None, 1), page(vec![slim(1, "a", "open", ""), slim(2, "b", "open", "")], [2, 0, 0, 2], None, 2)]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    assert_eq!(d(&a).held, 0, "with no event loop nothing waits at the host");
    a.dashboard_mut().unwrap().held = 7;
    a.on_dashboard_async(8, json!({"ok": 1, "rev": 9}));
    assert_eq!((d(&a).held, d(&a).rev), (7, 1), "an answer to an older request is not taken");
    a.on_dashboard_async(7, json!({"ok": 1, "unchanged": true, "rev": 1}));
    assert_eq!((d(&a).held, d(&a).cards.len()), (0, 1), "nothing changed: the page is not read again");
    a.dashboard_mut().unwrap().held = 7;
    a.on_dashboard_async(7, json!({"ok": 1, "rev": 2}));
    assert_eq!((d(&a).cards.len(), d(&a).rev), (2, 2), "a change: the page is read again");
    a.dashboard_mut().unwrap().held = 7;
    a.on_dashboard_async(7, json!({"ok": 0, "error": "host_unreachable"}));
    assert_eq!(d(&a).held, 0, "a host that cannot be reached is not asked again by the watch");
    assert_eq!(host.join().unwrap().len(), 2, "one ask to open and one for the change, none for the other answers");
}

#[test]
fn an_answer_sends_the_option_and_the_card_goes_to_the_tab_it_belongs_in() {
    let dir = Scratch::new("dash-send");
    let list = page(vec![slim(4, "title 4", "open", "")], [1, 0, 0, 1], None, 1);
    let after = page(Vec::new(), [0, 0, 1, 1], None, 2);
    let (socket, host) = fake_host(&dir, vec![list, full(4, "open"), json!({"ok": 1, "card": 4, "state": "answered", "delivery": {"state": "told"}}), after]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    a.dashboard_expand(0);
    a.dashboard_mut().unwrap().chosen = Some("a".into());
    a.dashboard_send("go ahead");
    let asked = host.join().unwrap();
    assert_eq!(asked[2], json!({"op": "decision.answer", "dir": "/work/repo", "card": 4, "option": "a", "via": "window", "note": "go ahead"}));
    assert_eq!((d(&a).cards.len(), d(&a).counts, d(&a).tab, d(&a).expanded), (0, Some([0, 0, 1, 1, 0]), 0, None), "the Unanswered tab no longer holds it; the Decided tab does");
    assert!(d(&a).line.starts_with("Answered: A."));
}

#[test]
fn left_and_right_choose_a_tab_only_when_the_arrows_are_on_the_tabs_line_and_a_press_goes_to_the_next() {
    use winit::keyboard::{Key, NamedKey};
    let dir = Scratch::new("dash-keys");
    let one = page(vec![slim(1, "a", "open", "")], [1, 1, 0, 2], None, 1);
    let usage = json!({"ok": 1, "rev": 1, "today": "2026-12-27", "counting": null, "days": [], "sessions": {"open": 0, "working": 0, "ended": 0, "archived": 0}, "index": {"building": false, "held": 0, "of": 0, "built": 0}});
    let (socket, host) = fake_host(&dir, vec![one.clone(), one.clone(), one.clone(), usage, one]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    assert!(!a.dashboard_press(&Key::Named(NamedKey::ArrowRight), false), "on the input line the arrow belongs to the text");
    let sub_at = a.dashboard_rows().iter().position(|r| r.1 == Row::SubTabs).unwrap();
    a.dashboard_mut().unwrap().focus = Some(sub_at);
    assert!(a.dashboard_press(&Key::Named(NamedKey::ArrowRight), false));
    assert_eq!(d(&a).tab, 1);
    assert!(a.dashboard_press(&Key::Named(NamedKey::ArrowLeft), false));
    assert_eq!(d(&a).tab, 0);
    assert!(a.dashboard_press(&Key::Named(NamedKey::ArrowLeft), false) && d(&a).tab == 0, "the first sub-tab has no tab before it");
    a.dashboard_mut().unwrap().focus = Some(0);
    assert!(a.dashboard_press(&Key::Named(NamedKey::ArrowRight), false));
    assert_eq!(d(&a).tab, NUMBERS);
    assert!(a.dashboard_press(&Key::Named(NamedKey::ArrowLeft), false));
    assert_eq!(d(&a).tab, 0);
    host.join().unwrap();
}

#[test]
fn a_refusal_of_the_page_is_said_on_the_screen_and_the_cards_held_stay() {
    let dir = Scratch::new("dash-refused");
    let (socket, host) = fake_host(&dir, vec![page(vec![slim(1, "a", "open", "")], [1, 0, 0, 1], None, 1), json!({"ok": 0, "error": "host_timeout"})]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    a.dashboard_load();
    host.join().unwrap();
    assert_eq!((d(&a).line.as_str(), d(&a).cards.len()), ("The host did not answer in time.", 1));
}

#[test]
fn a_card_opens_with_an_empty_note_and_escape_goes_back_to_the_list_before_it_closes_the_screen() {
    use winit::keyboard::{Key, NamedKey};
    let dir = Scratch::new("dash-back");
    let list = page(vec![slim(4, "title 4", "open", "")], [1, 0, 0, 1], None, 1);
    let (socket, host) = fake_host(&dir, vec![list, full(4, "open"), full(4, "open")]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    assert!(!a.text_mode(), "nothing is typed in the list");
    a.dashboard_expand(0);
    assert!(a.text_mode(), "the note of the card is typed");
    a.dashboard_submit("not yet");
    assert_eq!((a.ed.text(), d(&a).line.as_str()), ("not yet", "Choose an option first."), "the note stays when it could not be sent");
    a.dashboard_mut().unwrap().chosen = Some("a".into());
    assert!(a.dashboard_press(&Key::Named(NamedKey::Escape), false));
    assert_eq!((d(&a).expanded, d(&a).chosen.clone(), a.ed.text(), d(&a).line.as_str()), (None, None, "", ""));
    a.dashboard_expand(0);
    assert_eq!(a.ed.text(), "", "a card is not opened with the note of another");
    a.dashboard_back();
    a.dashboard_mut().unwrap().cards[0].title = "\u{ae34} ".repeat(90);
    a.ui.panel_cols = 60;
    let text = a.dashboard_rows().into_iter().find(|r| matches!(r.1, Row::Card(_))).unwrap().0;
    assert!(super::super::controls::wrap_cols(&text, 60).len() == 1 && text.ends_with('\u{2026}'), "a card is one row of text however long its title is: {text}");
    assert!(!a.dashboard_press(&Key::Named(NamedKey::Escape), false), "in the list Escape is the panel's: it closes");
    assert!(a.board_click(&super::super::controls::Action::BoardTab(super::super::numbers_view::CLOSE)) && a.ui.panel.is_none() && !a.dashboard_tab_open(), "the cross closes the screen and tab");
    host.join().unwrap();
}

#[test]
fn the_note_of_a_card_is_edited_in_the_middle_and_its_arrows_leave_the_lines() {
    use winit::keyboard::{Key, NamedKey};
    let dir = Scratch::new("dash-edit");
    let (socket, host) = fake_host(&dir, vec![page(vec![slim(4, "title 4", "open", "")], [1, 0, 0, 1], None, 1), full(4, "open")]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    assert!(!a.edit_press(&Key::Named(NamedKey::ArrowLeft), None, false), "nothing is typed in the list");
    a.dashboard_expand(0);
    host.join().unwrap();
    a.ed.put("이렇 해줘");
    let left = Key::Named(NamedKey::ArrowLeft);
    for _ in 0..3 {
        assert!(!a.dashboard_press(&left, false) && a.edit_press(&left, None, false));
    }
    a.ed.put("게");
    assert_eq!(a.ed.text(), "이렇게 해줘");
    a.dashboard_press(&Key::Named(NamedKey::ArrowDown), false);
    let rows = a.dashboard_rows();
    let stop = Dashboard::stops(&rows).into_iter().find(|s| !matches!(rows[*s].1, Row::Tabs | Row::Spans)).expect("a line to press");
    a.dashboard_mut().unwrap().focus = Some(stop);
    assert!(!a.dashboard_press(&left, false) && d(&a).focus.is_none(), "an arrow to the side goes back into the note, as a letter does");
}

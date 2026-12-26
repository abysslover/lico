use super::super::scroll_oracle::app;
use super::super::ui::Row;
use super::*;
use serde_json::{json, Value};

fn lines(from: i64, to: i64) -> Lines {
    (from..to).map(|i| (i, format!("line {i}"))).collect()
}

fn answer(from: i64, to: i64) -> String {
    let lines: Vec<Value> = lines(from, to).into_iter().map(|(i, t)| json!([i, t])).collect();
    json!({"ok": 1, "gap": false, "snapshot": {"text": true, "seq": to - 1, "lines": lines}}).to_string()
}

fn page(session: &str, from: i64, to: i64) -> String {
    let lines: Vec<Value> = lines(from, to).into_iter().map(|(i, t)| json!([i, t])).collect();
    json!({"session": session, "lines": lines, "oldest": 0, "before": to}).to_string()
}

/// A window that showed the lines `from` to `to` of the conversation `s1`, left it, and goes to it again.
fn back(from: i64, to: i64) -> App {
    let mut a = app(1.0, false);
    a.ui.show_events = true;
    a.ui.fill = (10, 100);
    a.session = "s1".into();
    a.view.as_mut().unwrap().lines = lines(from, to);
    (a.cursor, a.ui.oldest_known) = (to - 1, 0);
    a.part();
    a.session = "s1".into();
    a.view.as_mut().unwrap().lines.clear();
    (a.cursor, a.ui.oldest_known) = (-1, -1);
    a.come_back("s1", true);
    a
}

fn held(a: &App) -> Vec<i64> {
    a.view.as_ref().unwrap().lines.iter().map(|l| l.0).collect()
}

#[test]
fn a_conversation_that_was_left_is_there_at_once_with_what_came_meanwhile_and_nothing_is_asked() {
    let mut a = back(100, 200);
    assert_eq!((held(&a).len(), a.ui.oldest_known), (100, 0), "what was kept is there before the host answers");
    assert!(a.frame_held().is_some());
    a.take_snapshot(&answer(170, 210));
    assert_eq!(held(&a), (100..210).collect::<Vec<_>>(), "no line twice and none missing");
    assert_eq!((a.ui.history_requests, a.frame_held(), a.ui.oldest_known), (0, None, 0), "the screen is full: it is drawn, and no page was read");
    let mut b = back(100, 200);
    b.take_snapshot(&answer(200, 240));
    assert_eq!(held(&b), (100..240).collect::<Vec<_>>(), "lines that begin right after the last one join it too");
}

#[test]
fn what_is_missing_between_is_read_before_what_was_kept_is_put_above_it() {
    let mut a = back(100, 200);
    a.ui.fill = (100, 100);
    a.take_snapshot(&answer(300, 340));
    assert_eq!((held(&a)[0], a.ui.history_requests), (300, 1), "a hundred lines are missing: they are not hidden, and the page above is asked for");
    let session = a.session.clone();
    a.ui_history(&page(&session, 250, 300));
    assert_eq!((held(&a)[0], a.ui.history_requests), (250, 2));
    a.ui_history(&page(&session, 180, 250));
    assert_eq!(held(&a), (100..340).collect::<Vec<_>>(), "the page reaches down to it");
}

#[test]
fn a_record_that_was_written_anew_takes_the_place_of_what_was_kept() {
    let mut a = back(100, 200);
    a.view.as_mut().unwrap().lines[80].1 = "another text".into();
    a.take_snapshot(&answer(170, 210));
    assert_eq!((held(&a)[0], a.ui.oldest_known), (170, -1));
}

#[test]
fn a_conversation_opened_for_the_first_time_is_read_with_no_frame_between_until_the_screen_is_full() {
    let mut a = back(0, 0);
    a.ui.fill = (100, 100);
    a.take_snapshot(&answer(960, 1000));
    let session = a.session.clone();
    for (n, to) in [960, 930].into_iter().enumerate() {
        assert_eq!(a.ui.history_requests, n as u64 + 1);
        assert!(a.frame_held().is_some(), "it is not drawn yet");
        a.ui_history(&page(&session, to - 30, to));
    }
    assert_eq!((a.ui.history_requests, a.ui.history_pending, a.frame_held()), (2, false, None), "a hundred lines fill a hundred rows");
}

#[test]
fn a_call_room_and_a_part_that_is_not_the_end_are_not_kept_and_a_session_that_is_gone_leaves_nothing() {
    let mut a = back(100, 200);
    a.take_snapshot(&answer(170, 200));
    a.cursor = 199;
    a.part_for_room();
    a.view.as_mut().unwrap().lines = lines(1, 5);
    a.cursor = 4;
    a.part();
    assert_eq!(a.ui.parted.kept[0].lines.len(), 100, "the conversation, and not the lines of the room");
    a.come_back("other", true);
    a.session = "other".into();
    a.view.as_mut().unwrap().lines = lines(1, 5);
    a.cursor = 9;
    a.part();
    assert_eq!(a.ui.parted.kept.len(), 1);
    a.ui.rows = vec![Row { session: "s1".into(), ..Default::default() }];
    a.part_with_the_gone();
    assert_eq!(a.ui.parted.kept.len(), 1);
    a.ui.rows.clear();
    a.part_with_the_gone();
    assert!(a.ui.parted.kept.is_empty());
}

#[test]
fn what_is_kept_is_bounded_in_conversations_in_lines_and_in_bytes() {
    let mut a = app(1.0, false);
    let mut leave = |id: String, held: Lines| {
        a.session = id;
        a.cursor = held.back().unwrap().0;
        a.view.as_mut().unwrap().lines = held;
        a.come_back("none", false);
        a.part();
        a.ui.parted.kept.iter().map(|k| (k.session.clone(), k.lines.len())).collect::<Vec<_>>()
    };
    for n in 0..SESSIONS + 3 {
        leave(format!("s{n}"), lines(0, 5));
    }
    let kept = leave("long".into(), lines(0, LINES as i64 + 9));
    assert_eq!((kept.len(), kept[0].0.as_str(), kept.last().unwrap().1), (SESSIONS, "s4", LINES));
    let heavy = |n: usize| (0..n as i64).map(|i| (i, "x".repeat(1024 * 1024))).collect::<Lines>();
    let kept = leave("heavy".into(), heavy(7));
    assert_eq!(kept.last().unwrap().0, "heavy");
    let kept = leave("next".into(), heavy(4));
    assert_eq!(kept.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["next"], "the text of both is over the bound: the one left first goes");
}

#[test]
fn a_page_may_be_drawn_more_often_than_a_conversation() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    let conversation = a.frame_gap();
    a.session.clear();
    assert_eq!(a.frame_gap(), conversation, "no page is in front");
    a.ui.browser.active = Some("b1".into());
    assert!(a.frame_gap() * 3 < conversation, "a page that moves is not held to the pace of a flood of text");
}

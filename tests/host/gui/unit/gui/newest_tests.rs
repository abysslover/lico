use super::super::scroll_oracle::app;
use super::*;

const W: usize = 1400;
const H: usize = 900;

fn frame(a: &mut App) {
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
}

fn page(from: i64, to: i64) -> String {
    let lines: Vec<Value> = (from..to).map(|i| json!([i, format!("line {i}")])).collect();
    json!({"session": "session-s0", "lines": lines, "oldest": 0}).to_string()
}

/// A conversation whose window read so far up that its newest lines were let go: lines 1000 to 5999 are held, the newest is 6099.
fn far_up() -> App {
    let mut a = app(1.0, false);
    a.view.as_mut().unwrap().lines = (6000..6100).map(|i| (i, format!("line {i}"))).collect();
    (a.ui.show_events, a.ui.oldest_known, a.cursor) = (true, 0, 6099);
    frame(&mut a);
    a.scroll_by(60);
    a.ui_history(&page(1000, 6000));
    a.scroll_by(3000);
    a
}

fn last(a: &App) -> (i64, String) {
    a.view.as_ref().unwrap().lines.back().cloned().unwrap()
}

#[test]
fn the_end_is_there_at_once_with_what_was_said_meanwhile_and_the_host_is_not_asked() {
    let mut a = far_up();
    assert!(a.ui.behind);
    assert_eq!(last(&a).0, 5999, "the newest lines are not in what is held");
    a.push_line(6100, "said meanwhile".into());
    assert_eq!((last(&a).0, a.cursor), (5999, 6100), "the screen does not move");
    a.to_newest();
    assert_eq!((last(&a), a.ui.scroll, a.ui.behind), ((6100, "said meanwhile".into()), 0, false));
    let held: Vec<i64> = a.view.as_ref().unwrap().lines.iter().map(|l| l.0).collect();
    assert!(held.windows(2).all(|w| w[1] == w[0] + 1), "no line is missing between them");
    a.push_line(6101, "and after".into());
    assert_eq!(last(&a).0, 6101);
}

#[test]
fn the_queue_lets_its_oldest_go_and_a_fresh_start_of_the_stream_goes_into_it() {
    let mut a = far_up();
    for i in 0..KEPT as i64 + 50 {
        a.push_line(6100 + i, format!("line {}", 6100 + i));
    }
    assert_eq!(a.ui.newest.lines.len(), KEPT);
    let held = a.view.as_ref().unwrap().lines.len();
    a.newest_afresh();
    a.push_line(9000, "again".into());
    assert_eq!((a.view.as_ref().unwrap().lines.len(), a.ui.newest.lines.len()), (held, 1), "what the person reads stays");
}

#[test]
fn a_button_says_that_older_words_are_shown_and_brings_the_end_back() {
    let mut a = far_up();
    frame(&mut a);
    assert_eq!(a.status_line(false).as_deref(), Some(SAYS));
    let [x0, y0, x1, y1] = a.ui.newest.button.expect("the button is there");
    assert!(!a.newest_press(x0 - 5.0, y0 + 1.0));
    assert!(a.newest_press((x0 + x1) / 2.0, (y0 + y1) / 2.0));
    frame(&mut a);
    assert_eq!((a.ui.scroll, a.ui.newest.button, a.status_line(false)), (0, None, None));
}

#[test]
fn a_page_that_was_asked_for_before_the_end_came_back_is_not_put_above_it() {
    let mut a = far_up();
    a.scroll_by(5000);
    let asked = a.ui.history_before;
    assert_eq!((a.ui.history_pending, asked), (true, 1000), "the page above is on its way");
    a.to_newest();
    let first = a.view.as_ref().unwrap().lines[0].0;
    assert!(first > 1000);
    let mut late: Value = serde_json::from_str(&page(800, 1000)).unwrap();
    late["before"] = json!(asked);
    a.ui_history(&late.to_string());
    assert_eq!(a.view.as_ref().unwrap().lines[0].0, first, "the lines between them would be missing, and nobody would see it");
    a.scroll_by(5000);
    assert_eq!((a.ui.history_pending, a.ui.history_before), (true, first), "the page right above is asked for");
    a.ui_history(&late.to_string());
    assert!(a.ui.history_pending, "the late one does not end the wait for it");
    let mut right: Value = serde_json::from_str(&page(first - 200, first)).unwrap();
    right["before"] = json!(first);
    a.ui_history(&right.to_string());
    let held: Vec<i64> = a.view.as_ref().unwrap().lines.iter().map(|l| l.0).collect();
    assert!(held[0] == first - 200 && held.windows(2).all(|w| w[1] == w[0] + 1), "no line is missing");
}

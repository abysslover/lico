use super::super::scroll_oracle::app;
use super::*;

const W: usize = 1400;
const H: usize = 900;

fn frame(a: &mut App) -> Vec<u32> {
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    buf
}

/// A conversation whose window holds `lines` lines, the first of them number `from`.
fn conversation(from: i64, lines: usize) -> App {
    let mut a = app(1.0, false);
    a.view.as_mut().unwrap().lines = (0..lines).map(|i| (from + i as i64, format!("line {i}"))).collect();
    a.ui.show_events = true; // every line is a row of its own
    a.ui.oldest_known = 0;
    a
}

/// The top of the box to write in: the first row of the line `> `.
fn box_top(a: &App) -> f32 {
    a.ui.composed.as_ref().unwrap().lines.iter().find(|l| l.key == super::super::scroll::Key::Prompt).unwrap().top
}

#[test]
fn the_box_to_write_in_stands_at_the_same_place_however_much_was_said_and_wherever_the_person_looks() {
    let mut places = Vec::new();
    for lines in [0, 1, 7, 200] {
        let mut a = conversation(0, lines);
        frame(&mut a);
        places.push(box_top(&a));
        if lines == 200 {
            a.scroll_rows(90);
            frame(&mut a);
            places.push(box_top(&a));
        }
    }
    assert!(places.iter().all(|y| *y == places[0]), "{places:?}");
    assert!(places[0] > H as f32 * 0.8, "at the bottom of the window: {places:?}");
}

#[test]
fn a_line_that_wraps_moves_the_box_no_more_than_a_short_one() {
    let mut a = conversation(0, 3);
    frame(&mut a);
    let at = box_top(&a);
    a.push_line(3, "word ".repeat(400));
    frame(&mut a);
    assert_eq!(box_top(&a), at);
    a.ui.rows = vec![super::super::ui::Row { session: "session-s0".into(), provider: "claude".into(), state: "running".into(), activity: "working".into(), ..Default::default() }];
    frame(&mut a);
    assert_eq!(box_top(&a), at, "the line of the working program takes a row from the blank ones");
}

#[test]
fn the_thumb_says_where_the_screen_is_and_a_conversation_that_fits_has_none() {
    let mut short = conversation(0, 5);
    frame(&mut short);
    assert_eq!(short.ui.chat_bar.bar.track, None);
    let mut a = conversation(0, 400);
    frame(&mut a);
    let [_, top, _, bottom] = a.ui.chat_bar.bar.track.unwrap();
    assert!((a.ui.chat_bar.bar.thumb[3] - bottom).abs() < 1.0, "at the live end the thumb is at the bottom");
    a.scroll_rows(1000);
    frame(&mut a);
    assert!((a.ui.chat_bar.bar.thumb[1] - top).abs() < 1.0, "and at the first line at the top");
    let mut part = conversation(4000, 400);
    part.scroll_rows(1000);
    frame(&mut part);
    assert!(part.ui.chat_bar.bar.thumb[1] > top + 100.0, "what is held is the last tenth: its first line is not the beginning");
}

#[test]
fn a_press_and_a_drag_go_where_the_pointer_is_and_the_rest_of_the_line_is_not_the_bars() {
    let mut a = conversation(0, 400);
    frame(&mut a);
    let [_, top, _, bottom] = a.ui.chat_bar.bar.track.unwrap();
    assert!(!a.chat_bar_press(W as f32 - 40.0, (top + bottom) / 2.0), "a press on the text is the text's");
    assert!(!a.chat_bar_drag(top), "nothing is held");
    assert!(a.chat_bar_press(W as f32 - 3.0, (top + bottom) / 2.0));
    frame(&mut a);
    let place = a.ui.chat_bar.bar.place;
    assert!((place.above - place.below).abs() < 6.0, "the middle: {place:?}");
    assert!(a.chat_bar_drag(top - 50.0));
    frame(&mut a);
    assert_eq!(a.ui.chat_bar.bar.place.above, 0.0, "past the top is the top");
    assert!(a.chat_bar_drag(bottom + 50.0));
    frame(&mut a);
    assert_eq!(a.ui.scroll, 0, "past the bottom is the live end");
    assert!(a.bars_release() && !a.bars_release());
}

#[test]
fn a_message_sent_while_looking_up_brings_the_end_back() {
    let mut a = conversation(0, 400);
    frame(&mut a);
    a.scroll_rows(120);
    assert!(a.ui.scroll > 0);
    a.send_input("another", 1, "to another session".into(), false);
    assert!(a.ui.scroll > 0, "what goes to another session moves nothing here");
    a.send_input("session-s0", 1, "a word".into(), false);
    assert_eq!(a.ui.scroll, 0);
}

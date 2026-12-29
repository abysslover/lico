//! Tests of the one scroll bar (`M33-P50`): every place that has it follows the same rules.
use super::super::panel::files_ui::{Explorer, FileItem};
use super::super::panel::Step;
use super::super::scroll_oracle::app;
use super::*;

const W: usize = 1200;
const H: usize = 800;

/// Two frames: the conversation counts its lines again when it leaves its end, and goes on to where the thumb was put (`chat_bar_follow`).
fn draw(a: &mut App) {
    let mut buf = vec![0u32; W * H];
    for _ in 0..2 {
        assert!(a.compose(&mut buf, W, H, 0).is_some());
        a.chat_bar_follow();
    }
}

/// The three kinds of window with far more than fits, and which is which: a conversation, a list of files, a Markdown file that is read.
fn windows() -> Vec<(&'static str, App)> {
    let mut talk = app(1.0, false);
    talk.view.as_mut().unwrap().lines = (0..400).map(|i| (i, format!("line {i}"))).collect();
    talk.ui.show_events = true;
    talk.ui.oldest_known = 0;
    let files = |page: bool| {
        let mut a = app(1.0, false);
        let mut ex = Explorer::new(None, Vec::new(), "/srv/work".into());
        ex.entries = (0..300).map(|i| FileItem { name: format!("f{i}.txt"), kind: "file".into(), size: 1, is_html: false, external: false, modified: Some(5) }).collect();
        a.panel_open(Step::Files);
        a.ui.panel.as_mut().unwrap().files = Some(ex);
        draw(&mut a); // (the window has a size from here on)
        if page {
            let text: String = (0..200).map(|i| format!("## Part {i}\n\nThe words of part {i}.\n\n")).collect();
            a.ui.panel.as_mut().unwrap().files.as_mut().unwrap().take_preview(&json!({"ok": 1, "path": "/srv/work/a.md", "name": "a.md", "size": text.len(), "binary": false, "truncated": false, "text": text}), "/srv/work/a.md", 90, 20);
        }
        a
    };
    let mut all = vec![("conversation", talk), ("files", files(false)), ("a file", files(true))];
    all.iter_mut().for_each(|w| draw(&mut w.1));
    all
}

fn bar(a: &App) -> &Bar {
    if a.ui.files_bar.track.is_some() { &a.ui.files_bar } else { &a.ui.chat_bar.bar }
}

fn press(a: &mut App, x: f32, y: f32) -> bool {
    let hit = a.ui.controls.hit_at(x, y);
    a.panel_bar_press(&hit, x, y) || a.chat_bar_press(x, y)
}

#[test]
fn every_bar_is_taken_dragged_and_let_go_by_the_same_rules() {
    for (what, mut a) in windows() {
        let [x0, top, x1, bottom] = bar(&a).track.unwrap_or_else(|| panic!("{what} has a bar"));
        let x = (x0 + x1) * 0.5;
        assert!((x1 - x0, x1) == (BAR, W as f32), "{what}: the same width at the same edge");
        assert!(!press(&mut a, x0 - 30.0, top + 200.0) && !a.bars_drag(top), "{what}: beside it nothing is held");

        assert!(press(&mut a, x, top), "{what}");
        draw(&mut a);
        assert_eq!(bar(&a).place.above, 0.0, "{what}: a press at the top is the beginning");
        a.bars_release();

        let thumb = bar(&a).thumb;
        let before = bar(&a).place;
        assert!(press(&mut a, x, thumb[1] + 5.0));
        draw(&mut a);
        assert_eq!(bar(&a).place, before, "{what}: taking the thumb moves nothing");
        let far = (bottom - top) * 0.5;
        assert!(a.bars_drag(thumb[1] + 5.0 + far));
        draw(&mut a);
        assert!((bar(&a).thumb[1] - thumb[1] - far).abs() < 8.0, "{what}: the thumb goes as far as the pointer: {:?}", bar(&a).thumb);
        assert!(a.bars_drag(thumb[1] + 5.0));
        draw(&mut a);
        assert_eq!(bar(&a).place, before, "{what}: and back with it to where it was");
        assert!(a.bars_drag(bottom + 500.0));
        draw(&mut a);
        assert_eq!((bar(&a).place.below, bar(&a).held.is_some()), (0.0, true), "{what}: past the end is the end");
        assert!(a.bars_release() && !a.bars_release() && !a.bars_drag(top), "{what}: let go, it stays");
        draw(&mut a);
        assert_eq!(bar(&a).place.below, 0.0, "{what}");

        let middle = (top + bottom) * 0.5;
        assert!(press(&mut a, x, middle));
        draw(&mut a);
        let [_, y0, _, y1] = bar(&a).thumb;
        assert!(((y0 + y1) * 0.5 - middle).abs() < 8.0, "{what}: a press beside the thumb brings its middle there");
    }
}

#[test]
fn the_thumb_under_the_pointer_says_that_it_can_be_taken() {
    for (what, mut a) in windows() {
        let [x0, y0, _, y1] = bar(&a).thumb;
        let over = Some((x0 + 2.0, (y0 + y1) * 0.5));
        assert!(a.bars_hover(over) && !a.bars_hover(over), "{what}: once, not at every move");
        assert!(a.bars_hover(None) && !a.bars_hover(None), "{what}");
    }
}

#[test]
fn the_bar_goes_with_the_text_it_belongs_to() {
    let (_, mut a) = windows().pop().unwrap();
    a.ui.panel.as_mut().unwrap().files.as_mut().unwrap().entries.truncate(3);
    a.ui.panel.as_mut().unwrap().files.as_mut().unwrap().preview = None;
    draw(&mut a);
    assert!(a.ui.files_bar.track.is_none(), "three files fit");
    a.panel_close();
    draw(&mut a);
    assert!(a.ui.files_bar.track.is_none() && !a.files_bar_press(W as f32 - 2.0, 300.0));
}

#[test]
fn the_shortest_thumb_can_be_taken_and_a_low_track_still_has_a_way_to_go() {
    let far = Place::lines(0, 20, 100_000);
    assert_eq!(far.thumb(0.0, 400.0, 32.0), Some((0.0, 32.0)));
    assert_eq!(far.thumb(0.0, 50.0, 32.0), Some((0.0, 20.0)));
    assert_eq!(Place::lines(80, 20, 100).thumb(0.0, 400.0, 32.0), Some((320.0, 400.0)));
    assert_eq!(Place::lines(0, 20, 20).thumb(0.0, 400.0, 32.0), None, "all of it is on the screen");
}

#[test]
fn a_notch_is_three_lines_and_a_slow_finger_moves_the_text_too() {
    let mut a = app(1.0, false);
    let turn = |y: f32| MouseScrollDelta::LineDelta(0.0, y);
    assert_eq!((a.wheel_lines(&turn(1.0)), a.wheel_lines(&turn(-2.0))), (3, -6));
    let slow: isize = (0..15).map(|_| a.wheel_lines(&turn(-0.0625))).sum();
    assert_eq!(slow, -2, "fifteen small steps of less than a line each");
    assert_eq!(a.wheel_lines(&turn(0.25)), 0, "the other way begins anew");
}

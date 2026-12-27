use super::super::scroll_oracle::app;
use super::*;
use lico_gui_terminal::TermJob;
use serde_json::json;
use winit::dpi::PhysicalPosition;
use winit::event::DeviceId;

/// How long the next frame waits when the window has drawn many frames, the last of which cost `cost`.
fn waits(a: &mut App, cost: u64) -> Duration {
    let now = Instant::now();
    a.pace.drawn = (0..MANY).map(|_| now).collect();
    a.pace.took(Duration::from_millis(cost));
    a.frame_turn(now).map_or(Duration::ZERO, |turn| turn - now)
}

#[test]
fn a_burst_is_drawn_at_once_and_what_nobody_asked_for_ten_times_a_second() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    let now = Instant::now();
    assert_eq!(a.frame_turn(now), None, "nothing was drawn yet");
    for _ in 0..MANY - 1 {
        a.pace.begun(now);
    }
    assert_eq!(a.frame_turn(now), None, "a burst");
    a.pace.begun(now);
    assert_eq!(a.frame_turn(now), Some(now + QUIET));
    assert_eq!(a.frame_turn(now + QUIET), None, "its turn has come");
    a.pace.begun(now + Duration::from_millis(1001));
    assert_eq!(a.pace.drawn.len(), 1, "a frame is forgotten after a second");
}

#[test]
fn what_the_person_does_is_answered_as_fast_as_the_window_can_draw_for_a_moment() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    assert_eq!(waits(&mut a, 2), QUIET);
    let now = Instant::now();
    a.pace.event(&WindowEvent::Focused(true), now);
    assert_eq!(waits(&mut a, 2), QUIET, "not something the person did in the window");
    a.pace.event(&WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position: PhysicalPosition::new(1.0, 1.0) }, now);
    assert_eq!(waits(&mut a, 2), QUICK);
    assert_eq!(waits(&mut a, 20), Duration::from_millis(40), "a costly frame leaves the processor twice its time");
    assert_eq!(waits(&mut a, 500), QUIET, "never slower than the quiet pace");
    assert!(a.pace.answers(now + ANSWERS - Duration::from_millis(1)) && !a.pace.answers(now + ANSWERS));
}

#[test]
fn a_page_moves_faster_than_a_conversation_and_a_terminal_answers_through_its_own_output() {
    let mut a = app(1.0, false);
    a.session.clear(); // a page and a terminal are in front when no conversation is
    a.ui.browser.active = Some("b1".into());
    assert_eq!(waits(&mut a, 2), PAGE);
    a.ui.browser.active = None;
    assert_eq!(waits(&mut a, 2), QUIET, "no page is in front");
    a.on_terminal_async(TermJob::Open, json!({"ok": 1, "tab": "t1", "cwd": "/w", "cols": 80, "rows": 24}));
    assert!(a.terminal_active());
    assert_eq!(waits(&mut a, 2), QUICK, "nobody typed: the program draws");
}

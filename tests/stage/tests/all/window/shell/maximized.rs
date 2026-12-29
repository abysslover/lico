//! The first window begins maximized, as the X server has it and not only as it was asked for (M14-P02). There is no window manager on the machine of the tests, so a model of one stands in:
//! it follows the standard, and can drop the message (as the mutter of the owner was seen to) or take its time. What mutter does on a real screen these tests cannot show.

use lico_stage::{claude_args, wait_until, Desk, Manages, Window, WindowManager};
use std::time::Duration;

fn maximized(window: &Window) -> bool {
    let states = window.display.atoms_of(window.id(), "_NET_WM_STATE");
    ["_NET_WM_STATE_MAXIMIZED_VERT", "_NET_WM_STATE_MAXIMIZED_HORZ"].iter().all(|one| states.iter().any(|s| s == one))
}

/// A window beside a window manager.
fn opened(manages: Manages, windowed: bool) -> (Window, WindowManager) {
    let desk = Desk::new();
    if windowed {
        desk.set("LICO_WINDOWED", "1");
    }
    desk.host(0, &claude_args(&desk.folder));
    let manager = WindowManager::on(&desk.display, manages);
    let window = desk.open();
    window.send("load");
    (window, manager)
}

fn begins_maximized(manages: Manages) {
    let (window, _manager) = opened(manages, false);
    wait_until(|| maximized(&window));
    window.until(|u| u["layout"]["maximized"] == true); // what the window thinks of itself agrees
}

#[test]
fn one_that_is_taken_at_once_begins_maximized() {
    begins_maximized(Manages::default());
}

#[test]
fn one_that_is_taken_late_begins_maximized() {
    begins_maximized(Manages { after: Duration::from_millis(300), ..Manages::default() });
}

#[test]
fn one_whose_message_is_dropped_begins_maximized_by_the_state_it_was_made_with() {
    begins_maximized(Manages { ignores_messages: true, ..Manages::default() });
}

#[test]
fn one_that_is_to_be_windowed_is() {
    let (window, _manager) = opened(Manages::default(), true);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!maximized(&window));
    assert_eq!(window.ui()["layout"]["maximized"], false);
}

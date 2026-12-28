//! The first window begins maximized, as the X server has it and not only as it was asked for (M14-P02). There is no window manager on the machine of the tests, so a model of one stands in:
//! it follows the standard, and can drop the message (as the mutter of the owner was seen to) or take its time. What mutter does on a real screen these tests cannot show.

use lico_stage::{centre, claude_args, wait_until, Desk, Manages, Window, WindowManager};
use serde_json::Value;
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
}

fn icon(window: &Window, maximized: bool) -> Value {
    window.when(|u| Some(u["window_btn"].clone()).filter(|b| b["maximized"] == maximized && b["rect"].is_array()))
}

#[test]
fn the_icon_switches_between_maximized_and_windowed_both_ways() {
    let (window, _manager) = opened(Manages::default(), false);
    wait_until(|| maximized(&window));
    let restores = icon(&window, true);
    let width = window.ui()["layout"]["window_size"][0].as_f64().unwrap();
    let [_, top, right, bottom] = [0, 1, 2, 3].map(|n| restores["rect"][n].as_f64().unwrap());
    assert!(restores["label"] == "Restore window" && right <= width && width - right <= 12.0 && top >= 0.0 && bottom <= 24.0, "{restores} of {width}");
    window.click(centre(&restores["rect"]));
    wait_until(|| !maximized(&window));
    let maximizes = icon(&window, false);
    assert_eq!(maximizes["label"], "Maximize window");
    window.click(centre(&maximizes["rect"]));
    wait_until(|| maximized(&window));
    assert_eq!(icon(&window, true)["label"], "Restore window");
}

#[test]
fn a_windowed_one_offers_to_maximize_and_the_icon_does_it() {
    let (window, _manager) = opened(Manages::default(), true);
    let maximizes = icon(&window, false);
    assert!(maximizes["label"] == "Maximize window" && !maximized(&window), "{maximizes}");
    window.click(centre(&maximizes["rect"]));
    wait_until(|| maximized(&window));
    assert_eq!(icon(&window, true)["label"], "Restore window");
}

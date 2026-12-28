//! The first screens and the one field of a form: what is typed is on the screen, not only in what the window says of itself.

use lico_stage::{Desk, Window, LIGHT, TEXT_X};
use std::time::Duration;

#[test]
fn the_text_of_a_panel_is_on_the_screen() {
    let window = Desk::new().open();
    let start = window.text_rows();
    assert!(window.ui()["panel"].is_null() && start >= 3, "the first screen says what to do: {start} rows");
    window.key("ctrl+n");
    let title = window.ui()["panel"]["title"].clone();
    assert!(title.as_str().unwrap().starts_with("New session"), "{title}");
    assert!(window.text_rows() >= 4, "{}", window.text_rows());
    assert!(window.shot().bright((TEXT_X, 0, TEXT_X + 400, 120), LIGHT) > 300);
    window.key("Escape");
    window.key("ctrl+a");
    assert_eq!(window.ui()["panel"]["title"], "Accounts");
    assert!(window.text_rows() >= 3, "{}", window.text_rows());
}

/// The squares by which a measured window shows what it draws are no part of the product: a square is one solid colour that is not the ground of the window.
#[test]
fn the_window_draws_no_measuring_square_at_its_corner() {
    let window = Desk::new().open();
    let shot = window.shot();
    let ground = shot.at(shot.width - 8, shot.height / 2);
    for left in [0, 16] {
        let colours = shot.colours((left, 0, left + 16, 16));
        assert!(colours.len() > 1 || colours[0].0 == ground, "a square at {left}: {:06x}", colours[0].0);
    }
}

#[test]
fn closing_its_standard_input_does_not_close_the_window() {
    let window = Desk::new().open_deaf(); // as a launcher or `nohup` starts it
    std::thread::sleep(Duration::from_millis(1200));
    assert!(window.alive());
}

/// The folder of the one-page form of a new session: it has the focus when the form opens.
fn in_the_field(window: &Window) {
    window.open_form();
    assert_eq!(window.ui()["panel"]["text_entry"], true);
}

fn field(window: &Window) -> String {
    window.ui()["panel"]["input"].as_str().unwrap().to_string()
}

#[test]
fn backspace_takes_the_last_character_and_the_row_shows_it() {
    let window = Desk::new().open();
    in_the_field(&window);
    let empty = window.prompt_ink();
    window.type_text("a");
    let one = window.prompt_ink();
    window.type_text("b");
    let two = window.prompt_ink();
    assert!(two > one && one > empty, "{empty} {one} {two}");
    window.key("BackSpace");
    assert_eq!((field(&window).as_str(), window.prompt_ink()), ("a", one));
}

#[test]
fn ctrl_u_clears_the_line_and_a_held_backspace_takes_several() {
    let window = Desk::new().open();
    in_the_field(&window);
    let empty = window.prompt_ink();
    window.type_text("abc");
    window.key("ctrl+u");
    assert_eq!((field(&window).as_str(), window.prompt_ink()), ("", empty));
    window.type_text("abcdefgh");
    window.hold("BackSpace", Duration::from_millis(1100)); // the key repeats
    assert!(field(&window).len() <= 5, "{:?}", field(&window));
    let left = field(&window).len();
    window.display.key_down("a");
    std::thread::sleep(Duration::from_millis(1100));
    window.key("Right"); // (the letter is written before this one is read)
    window.display.key_up("a");
    assert_eq!(field(&window).len(), left + 1, "a key of these tests that comes up late writes its letter once");
}

#[test]
fn backspace_belongs_to_the_input_method_while_a_syllable_is_composed() {
    let desk = Desk::new();
    desk.with_input_method();
    let window = desk.open();
    in_the_field(&window);
    window.key("shift+space");
    window.keys(&["d", "k", "space"]);
    assert_eq!(field(&window), "아 ");
    window.key("BackSpace");
    assert_eq!(field(&window), "아", "a committed syllable is one press");
    window.keys(&["r", "k"]); // 가 is being composed
    window.key("BackSpace");
    assert_eq!(field(&window), "아", "what is committed is not touched");
}

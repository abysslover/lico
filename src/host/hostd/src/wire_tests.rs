use super::*;
use serde_json::json;

#[test]
fn a_field_of_a_request_is_read_as_the_kind_it_is_and_never_as_another() {
    let map = json!({"a": 5, "b": "word", "c": -2}).as_object().cloned().unwrap();
    assert_eq!((int(&map, "a"), int(&map, "c"), int(&map, "b"), int(&map, "none")), (Some(5), Some(-2), None, None));
    assert_eq!((text(&map, "b"), text(&map, "a"), text(&map, "none")), ("word", "", ""));
}

#[test]
fn a_request_id_is_short_and_has_no_character_that_could_make_a_line() {
    assert!(valid_request_id(&json!("r-1_A")));
    assert!(valid_request_id(&json!("x".repeat(64))));
    for bad in [json!(""), json!("x".repeat(65)), json!("a b"), json!("a\nb"), json!("a/b"), json!(7)] {
        assert!(!valid_request_id(&bad), "{bad}");
    }
}

#[test]
fn a_text_for_an_agent_is_not_empty_is_bounded_and_has_no_control_character_but_a_newline_and_a_tab() {
    assert!(valid_text(&json!("two\nlines\tand a tab")));
    assert!(valid_text(&json!("x".repeat(MAX_INPUT_TEXT))));
    for bad in [json!(""), json!("x".repeat(MAX_INPUT_TEXT + 1)), json!("a\u{7}b"), json!("a\u{1b}[0m"), json!(3)] {
        assert!(!valid_text(&bad), "{}", bad.to_string().chars().take(30).collect::<String>());
    }
}

#[test]
fn an_account_label_is_one_to_forty_characters_that_show_something() {
    assert!(valid_label(&json!("Work account")));
    assert!(valid_label(&json!("가".repeat(40))));
    for bad in [json!(""), json!("가".repeat(41)), json!("a\u{7}"), json!("   "), json!("\u{200b}"), json!(1)] {
        assert!(!valid_label(&bad), "{bad}");
    }
}

#[test]
fn a_text_shows_nothing_when_it_has_only_white_space_and_characters_that_draw_nothing() {
    assert!(shows_nothing(" \t "));
    assert!(shows_nothing("\u{200b}\u{2800}"));
    assert!(!shows_nothing(""), "no text is not a text that shows nothing: the caller says empty first");
    assert!(!shows_nothing(" a "));
}

#[test]
fn the_peer_of_a_socket_that_this_user_opened_is_the_owner() {
    let (a, b) = UnixStream::pair().unwrap();
    assert!(peer_is_owner(&a) && peer_is_owner(&b));
}

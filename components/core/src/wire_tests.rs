use super::*;
use serde_json::json;

#[test]
fn a_field_of_a_request_is_read_as_the_kind_it_is_and_never_as_another() {
    let map = json!({"a": 5, "b": "word", "c": -2}).as_object().cloned().unwrap();
    assert_eq!((int(&map, "a"), int(&map, "c"), int(&map, "b"), int(&map, "none")), (Some(5), Some(-2), None, None));
    assert_eq!((text(&map, "b"), text(&map, "a"), text(&map, "none")), ("word", "", ""));
}

#[test]
fn a_session_id_is_the_letter_s_and_sixteen_lower_case_hexadecimal_digits_and_nothing_else() {
    assert!(valid_session_id("s0123456789abcdef"));
    assert!(valid_session_id("sffffffffffffffff"));
    let cases = [
        ("", "empty"),
        ("s0123456789abcde", "one digit short"),
        ("s0123456789abcdef0", "one digit long"),
        ("t0123456789abcdef", "another first letter"),
        ("S0123456789abcdef", "a capital first letter"),
        ("s0123456789ABCDEF", "capital digits"),
        ("s0123456789abcdeg", "a letter after f"),
        ("s012345/789abcdef", "a separator of a path"),
        ("s..............ab", "dots"),
        ("s0123456789abcde\n", "a line break"),
        ("s0123456789abcd\u{e9}", "a letter of two bytes that makes the length right"),
        ("\u{e9}0123456789abcde", "a first letter of two bytes that makes the length right"),
    ];
    for (id, why) in cases {
        assert!(!valid_session_id(id), "{why}");
    }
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

#[test]
fn slash_commands_never_become_auto_titles_while_multiline_prompts_keep_first_real_line() {
    for slash in ["/exit", "  /exit  ", "/quit", "/model sonnet", "/compact"] {
        assert_eq!(derive_auto_title(slash), None, "{slash}");
    }
    assert_eq!(derive_auto_title("/model sonnet\n너는 세션이 유지되고 있니?"), Some("너는 세션이 유지되고 있니?".into()));
}

/// A reader of `left` bytes that are made as they are read: the test never holds them.
struct Made(usize);
impl std::io::Read for Made {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min(self.0).min(7919);
        for (i, b) in buf[..n].iter_mut().enumerate() {
            *b = ((self.0 - i) % 251) as u8;
        }
        self.0 -= n;
        Ok(n)
    }
}

#[test]
fn the_build_id_hash_is_fnv_1a_and_reads_the_program_file_in_small_pieces_never_whole() {
    for (text, want) in [("", 0xcbf2_9ce4_8422_2325_u64), ("a", 0xaf63_dc4c_8601_ec8c), ("foobar", 0x8594_4171_f739_67e8)] {
        assert_eq!(fnv1a(text.as_bytes()).0, want, "{text:?}");
    }
    let mut whole = Vec::new();
    std::io::Read::read_to_end(&mut Made(300_000), &mut whole).unwrap();
    assert_eq!(whole.len(), 300_000);
    let by_hand = whole.iter().fold(FNV_BASIS, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    assert_eq!(fnv1a(Made(300_000)).0, by_hand, "the same hash as over the whole text");
    let (_, held) = fnv1a(Made(8 << 20));
    assert!(held <= 64 << 10, "a program file of 8 MiB held {held} bytes at once: it must be read in pieces");
}

/// A title is at most 44 characters: 44 stay as they are, a longer one is cut to 43 and an ellipsis.
#[test]
fn an_auto_title_is_cut_after_forty_four_characters_with_an_ellipsis() {
    let exact = "a".repeat(44);
    assert_eq!(derive_auto_title(&exact), Some(exact.clone()));
    let cut = derive_auto_title(&"a".repeat(45)).unwrap();
    assert_eq!(cut.chars().count(), 44);
    assert_eq!(cut, format!("{}…", "a".repeat(43)));
}

#[test]
fn the_peer_is_the_owner_only_when_the_system_answered_and_named_this_user() {
    assert!(same_owner(0, 1000, 1000));
    assert!(!same_owner(0, 1001, 1000), "another user of this computer is not the owner");
    assert!(!same_owner(-1, 1000, 1000), "no answer is not a yes, whatever the field holds");
    assert!(!same_owner(-1, u32::MAX, 1000));
}

#[test]
fn a_long_line_that_shows_nothing_is_passed_over_and_the_line_after_it_gives_the_title() {
    let blank = "\u{2800}".repeat(50);
    assert!(shows_nothing(&blank) && name_shape(&blank[..3 * 44]), "the line is one a name may be made of, and it shows nothing");
    assert_eq!(derive_auto_title(&format!("{blank}\nwhat the person asked")), Some("what the person asked".into()));
    assert_eq!(derive_auto_title(&blank), None, "cut to 43 blanks and an ellipsis it would show three dots and nothing of the prompt");
}

/// A reader that says what it is told to, one step a call, and then that it has ended.
struct Told(std::collections::VecDeque<Result<&'static [u8], std::io::ErrorKind>>);
impl std::io::Read for Told {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.0.pop_front() {
            None => Ok(0),
            Some(Ok(bytes)) => {
                buf[..bytes.len()].copy_from_slice(bytes);
                Ok(bytes.len())
            }
            Some(Err(kind)) => Err(kind.into()),
        }
    }
}

#[test]
fn a_read_that_was_interrupted_is_asked_again_and_any_other_failure_gives_the_hash_of_nothing() {
    use std::io::ErrorKind::{Interrupted, PermissionDenied};
    let whole = fnv1a("foobar".as_bytes()).0;
    assert_eq!(fnv1a(Told([Ok(&b"foo"[..]), Err(Interrupted), Ok(&b"bar"[..])].into())).0, whole, "an interrupted read lost nothing and ended nothing");
    assert_eq!(fnv1a(Told([Ok(&b"foo"[..]), Err(PermissionDenied), Ok(&b"bar"[..])].into())).0, FNV_BASIS, "a file that could not be read whole has no hash of a part of it");
}

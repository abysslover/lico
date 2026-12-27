use std::os::unix::fs::PermissionsExt;

use super::super::panel::Step;
use super::super::scroll_oracle::app;
use super::*;
use lico_host::handoff::Scratch;

fn window(path: &Path) -> App {
    let mut a = app(1.0, false);
    a.drafts_read(path.to_path_buf());
    a
}

/// What the tab shows when it is opened: the text of its box and the cursor.
fn opened(a: &mut App, tab: &str) -> (String, usize) {
    a.ed.resume(tab);
    let found = (a.ed.text().to_string(), a.ed.cursor());
    a.ed.park(tab, "");
    found
}

#[test]
fn what_stands_in_the_boxes_is_there_again_in_the_next_window_with_its_cursor() {
    let dir = Scratch::new("drafts");
    let path = dir.0.join(NAME);
    let mut one = window(&path);
    one.session = "s-b".into();
    one.ed.set("위쪽 글\n둘째 줄".into());
    one.ed.park("s-b", "");
    one.ed.set("an address".into());
    one.ed.park("browser:new", "");
    one.session = "s-a".into();
    one.ed.restore(lico_gui_editor::Parked::typed("안녕"));
    one.preedit = "하".into(); // the syllable that is still being composed
    one.drafts_keep();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600, "the person's alone");
    let mut two = window(&path);
    assert_eq!(opened(&mut two, "s-a"), ("안녕하".into(), "안녕하".len()));
    let (text, cursor) = opened(&mut two, "s-b");
    assert_eq!(text, "위쪽 글\n둘째 줄");
    assert!(cursor <= text.len());
    assert_eq!(opened(&mut two, "browser:new"), (String::new(), 0), "an address is no draft of a conversation");
}

#[test]
fn a_cursor_in_the_middle_comes_back_there_and_one_that_is_no_place_goes_to_the_end() {
    let dir = Scratch::new("drafts");
    let path = dir.0.join(NAME);
    std::fs::write(&path, r#"{"s-a": ["가나다", 3], "s-b": ["가나다", 4], "s-c": ["가나다", 900]}"#).unwrap();
    let mut a = window(&path);
    assert_eq!((opened(&mut a, "s-a").1, opened(&mut a, "s-b").1, opened(&mut a, "s-c").1), (3, 9, 9));
}

#[test]
fn a_draft_that_was_sent_or_whose_session_is_gone_leaves_the_file_and_the_last_one_takes_it_along() {
    let dir = Scratch::new("drafts");
    let path = dir.0.join(NAME);
    let mut a = window(&path);
    a.ed.lay_aside("s-b", "other", 0);
    a.session = "s-a".into();
    a.ed.set("one".into());
    a.drafts_keep();
    assert_eq!(read(&path).len(), 2);
    a.ed.set(String::new());
    a.drafts_keep();
    assert_eq!(read(&path).into_keys().collect::<Vec<_>>(), ["s-b"]);
    a.ed.forget("s-b");
    a.drafts_keep();
    assert!(!path.exists());
    a.drafts_keep();
}

#[test]
fn what_a_panel_is_typing_is_never_written_and_the_draft_under_it_is() {
    let dir = Scratch::new("drafts");
    let path = dir.0.join(NAME);
    let mut a = window(&path);
    a.session = "s-a".into();
    a.ed.set("the draft".into());
    a.panel_open(Step::Login);
    a.ed.set("4/0Ab-a-sign-in-code".into());
    a.drafts_keep();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("the draft") && !text.contains("sign-in-code"), "{text}");
}

#[test]
fn two_windows_leave_each_others_drafts_alone() {
    let dir = Scratch::new("drafts");
    let path = dir.0.join(NAME);
    let (mut one, mut two) = (window(&path), window(&path));
    (one.session, two.session) = ("s-a".into(), "s-b".into());
    one.ed.set("of the first".into());
    two.ed.set("of the second".into());
    one.drafts_keep();
    two.drafts_keep();
    one.ed.set("of the first, longer".into());
    one.drafts_keep();
    assert_eq!(read(&path).into_values().map(|(text, _)| text).collect::<Vec<_>>(), ["of the first, longer", "of the second"]);
}

#[test]
fn a_file_that_is_no_file_of_drafts_is_as_none_and_a_window_without_a_place_keeps_nothing() {
    let dir = Scratch::new("drafts");
    let path = dir.0.join(NAME);
    std::fs::write(&path, "not JSON").unwrap();
    let mut a = window(&path);
    assert_eq!(opened(&mut a, "s-a"), (String::new(), 0));
    let mut none = app(1.0, false);
    none.session = "s-a".into();
    none.ed.set("text".into());
    none.drafts_keep();
    assert!(none.ui.drafts.known.is_empty());
}

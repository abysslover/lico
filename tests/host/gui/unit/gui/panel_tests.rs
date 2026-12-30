//! What a panel takes from the input line it gives back, and a half-typed sign-in code is nowhere else: not in a draft, not in the dump.

use serde_json::json;

use super::super::menu::Cmd;
use super::super::scroll_oracle::app;
use super::*;

const CODE: &str = "CANARYCODE9";

/// A session is shown with `my draft` typed in its box; the sign-in panel is open and a code is half typed.
fn typing_a_code() -> App {
    let mut app = app(1.0, false);
    app.ed.put("my draft");
    app.panel_open(Step::Login);
    app.ui.panel.as_mut().unwrap().login = json!({"needs_code": true});
    assert!(app.code_entry() && app.ed.text() == "" && app.ed.put(CODE));
    app
}

fn nowhere(app: &App) {
    for shown in [app.editor_json().to_string(), app.panel_json().to_string(), app.shown_input()] {
        assert!(!shown.contains(CODE), "{shown}");
    }
}

#[test]
fn leaving_the_sign_in_for_another_panel_gives_the_draft_back_and_drops_the_code() {
    let mut app = typing_a_code();
    app.run_cmd(Cmd::NewSession); // File > New session while the code is being typed
    assert!(app.ui.panel.is_some() && app.ed.text() == "");
    nowhere(&app);
    app.panel_close();
    assert_eq!(app.ed.text(), "my draft");
    nowhere(&app);
}

#[test]
fn a_panel_opened_from_a_panel_does_not_lose_the_draft_either() {
    let mut app = app(1.0, false);
    app.ed.put("my draft");
    app.panel_open(Step::Accounts);
    app.panel_open(Step::Actions); // as when an account is chosen in the list, and again when backing out of it
    app.panel_open(Step::Accounts);
    app.panel_close();
    assert_eq!(app.ed.text(), "my draft");
}

#[test]
fn leaving_the_session_view_with_the_panel_open_parks_the_draft_and_not_the_code() {
    let mut app = typing_a_code();
    app.hide(); // the window's own `show` and `hide` commands, and a view that is shown again after the host was replaced, come here
    assert!(app.ui.panel.is_none() && app.session.is_empty() && app.ed.text() == "");
    nowhere(&app);
    app.ed.resume("session-s0");
    assert_eq!(app.ed.text(), "my draft");
    nowhere(&app);
}

#[test]
fn the_empty_account_screens_say_where_the_first_account_is_made() {
    // M22-P04b: the Claude and Codex icons of the new-session wizard are grey until an account exists, so Ctrl+N is not where the first one is made
    let mut app = app(1.0, false);
    app.panel_open(Step::Accounts);
    let (_, body) = app.panel_view().expect("the accounts screen");
    let hint = body.iter().find(|l| l.starts_with("No account yet")).expect("the empty line");
    assert!(hint.contains("press A") && hint.contains("Local LLM does not") && !hint.contains("Ctrl+N"), "{hint}");
    app.panel_open(Step::Rebind);
    app.ui.panel.as_mut().unwrap().provider = "claude".into();
    let (_, body) = app.panel_view().expect("the rebind screen");
    let hint = body.iter().find(|l| l.starts_with("No claude account")).expect("the empty line");
    assert!(hint.contains("person icon") && hint.contains("Ctrl+A") && !hint.contains("Ctrl+N"), "{hint}");
}

fn press(app: &mut App, key: winit::keyboard::NamedKey) -> bool {
    app.edit_press(&Key::Named(key), None, false)
}

#[test]
fn the_text_entry_of_a_panel_is_edited_in_the_middle_as_the_box_of_a_session_is() {
    use winit::keyboard::NamedKey::{ArrowLeft, ArrowRight, ArrowUp, Backspace, Delete, End, Home};
    let mut app = app(1.0, false);
    app.ed.put("my draft");
    app.panel_open(Step::Rename);
    assert!(app.ed.put("가나라마"));
    assert!(press(&mut app, ArrowLeft) && press(&mut app, ArrowLeft) && app.ed.put("다"));
    assert_eq!(app.ed.text(), "가나다라마");
    let shown = app.prompt_view(40, 30);
    assert_eq!((shown.rows, shown.caret), (vec!["> 가나다라마".to_string()], Some((0, 2 + "가나다".len()))), "the caret is seen where the next letter goes");
    assert!(press(&mut app, Home) && press(&mut app, Delete) && press(&mut app, ArrowRight) && app.ed.put("-"));
    assert_eq!(app.ed.text(), "나-다라마");
    assert!(press(&mut app, End) && app.ed.backspace());
    assert_eq!(app.ed.text(), "나-다라");
    app.preedit = "하".into();
    assert!(!press(&mut app, ArrowLeft) && !press(&mut app, Backspace), "the input method has the keys while it composes");
    app.preedit.clear();
    assert!(press(&mut app, ArrowUp));
    assert_eq!(app.ed.text(), "나-다라", "what was sent to the session is not called up into a panel");
    app.panel_close();
    assert_eq!(app.ed.text(), "my draft");
}

#[test]
fn the_code_of_a_sign_in_and_a_panel_without_a_text_entry_take_no_editing_key() {
    use winit::keyboard::NamedKey::ArrowLeft;
    let mut app = typing_a_code();
    assert!(!press(&mut app, ArrowLeft) && !app.can_copy() && !app.can_cut());
    app.panel_open(Step::Accounts);
    assert!(!press(&mut app, ArrowLeft));
}

//! A conversation that another process drives is read-only in the window (`M25-P30`): the status says so, the box takes nothing, and nothing is sent.

use serde_json::json;

use crate::gui::scroll_oracle::app;
use crate::gui::ui::Row;

fn row(held: Option<&str>) -> Row {
    let mut entry = json!({"session": "s1", "provider": "agy", "state": "running", "generation": 1, "activity": "idle", "model": "m", "mode": "auto"});
    if let Some(name) = held {
        entry["held_by"] = json!({"name": name, "pid": 4242});
    }
    Row::of_status(&entry).expect("a row")
}

fn open(held: Option<&str>) -> crate::gui::App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![row(held)];
    a.session = "s1".into();
    a
}

#[test]
fn the_row_of_a_held_conversation_carries_the_holders_name_and_the_status_says_read_only() {
    assert_eq!(row(Some("agy")).held_by, "agy");
    assert_eq!(row(None).held_by, "");
    assert_eq!(row(Some("a\u{202e}b")).held_by, "ab", "a name from the host is cleaned like any other");
    let held = open(Some("agy"));
    assert!(held.header_text().contains("읽기 전용 (agy)"), "{}", held.header_text());
    assert!(!open(None).header_text().contains("읽기 전용"), "a conversation that no other process drives says nothing");
}

#[test]
fn the_box_of_a_held_conversation_has_no_caret_takes_no_paste_and_no_composition() {
    let mut a = open(Some("agy"));
    assert_eq!(a.read_only_by(), Some("agy"));
    assert!(!a.paste_allowed());
    let prompt = a.prompt_view(60, 20);
    assert_eq!((prompt.rows, prompt.caret), (vec!["읽기 전용 (agy)".to_string()], None), "one line that says so, and no caret");
    assert!(prompt.note.as_deref().is_some_and(|note| note.contains("거기서 닫으면")), "and what brings the box back: {:?}", prompt.note);
    a.ime_commit_text("가나");
    assert_eq!(a.ed.text(), "", "a committed text goes nowhere");
    let mut free = open(None);
    assert_eq!(free.read_only_by(), None);
    assert!(free.paste_allowed());
    free.ime_commit_text("가나");
    assert_eq!(free.ed.text(), "가나", "the same text in an ordinary session goes into the box");
}

#[test]
fn enter_on_a_draft_that_was_typed_before_the_mark_came_sends_nothing_and_keeps_the_draft() {
    let mut a = open(None);
    a.ed.set("hello".into());
    a.ui.rows = vec![row(Some("codex"))]; // the other process began to drive the conversation after the draft was typed
    a.send_draft();
    assert_eq!((a.sent_count, a.pending_inputs.len()), (0, 0), "nothing was sent");
    assert_eq!(a.ed.text(), "hello", "the draft stays where it was");
    assert_eq!(a.ed.note(), Some("읽기 전용 (codex)"));
}

#[test]
fn the_mark_goes_when_the_holder_is_gone_and_it_does_not_reach_other_sessions() {
    let mut a = open(Some("agy"));
    a.ui.rows.push(Row { session: "s2".into(), provider: "claude".into(), state: "running".into(), ..Default::default() });
    assert_eq!(a.read_only_by(), Some("agy"));
    a.session = "s2".into();
    assert_eq!(a.read_only_by(), None, "the other session is not marked");
    a.session = "s1".into();
    a.ui.rows[0] = row(None); // the next status has no `held_by`
    assert_eq!(a.read_only_by(), None, "and the box opens again by itself");
    assert!(a.paste_allowed());
}

#[test]
fn a_panel_is_never_read_only_whatever_the_session_behind_it() {
    let mut a = open(Some("agy"));
    assert_eq!(a.read_only_by(), Some("agy"));
    a.panel_open(crate::gui::panel::Step::Keys); // the sign-in, the accounts and the keys are the person's own business, not a conversation of a program
    assert_eq!(a.read_only_by(), None, "the box of a panel takes its text");
}

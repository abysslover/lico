//! What a person types or sends is not copied to the standard output of the window, which a launcher may keep in a log (M02-P02-F2).

use lico_stage::{claude_args, new_session, said_by_the_person, wait_until, Desk, Window};
use serde_json::{json, Value};
use std::time::Duration;

const TYPED: &str = "CANARY-typed-7f3a";

/// Everything the window said, but its answers to `ui`, which hold the draft by design.
fn all_said(window: &Window, said: &mut Vec<Value>) {
    while let Some(event) = window.event(Duration::from_millis(500)) {
        said.push(event);
    }
    said.retain(|e| e["ev"] != "ui");
}

/// Types and sends the canary in a session, and returns what the window said meanwhile.
fn said_while_typing(events: bool) -> Vec<Value> {
    let desk = Desk::new();
    if events {
        desk.set("LICO_GUI_EVENTS", "1");
    }
    desk.host(0, &claude_args(&desk.folder));
    let (session, _) = new_session(&mut desk.conn(), "claude", json!({"name": "canary"}));
    let window = desk.open();
    window.click(window.tab_body(&session));
    let mut said = Vec::new();
    // from here on nothing asks the window anything, so all it says is seen
    window.display.type_text(TYPED, Duration::from_millis(5));
    all_said(&window, &mut said);
    assert!(window.ui()["input"].as_str().unwrap().contains(TYPED), "the text is in the window");
    window.display.keys(&["Return"], Duration::from_millis(12));
    wait_until(|| said_by_the_person(&desk.folder).iter().any(|t| t.contains(TYPED)));
    all_said(&window, &mut said);
    said
}

#[test]
fn the_window_prints_nothing_of_what_is_typed_or_sent() {
    let said = said_while_typing(false);
    assert!(said.iter().all(|e| e["ev"] == "ready" || e["ev"] == "state"), "{said:?}");
    assert!(!said.iter().any(|e| e.to_string().contains(TYPED)), "{said:?}");
}

#[test]
fn a_rig_that_asks_for_them_gets_the_input_events() {
    let said = said_while_typing(true);
    for kind in ["text", "sent"] {
        assert!(said.iter().any(|e| e["ev"] == "ime" && e["kind"] == kind && e["text"] == TYPED), "{kind}: {said:?}");
    }
}

//! The end of a running turn by the person (`M31-P07r`).

use serde_json::json;

use super::{place, said};
use crate::gui::scroll_oracle::app;
use crate::gui::ui::Row;

#[test]
fn the_button_stands_a_step_after_the_words_and_never_past_the_right_edge() {
    assert_eq!(place([100.0, 50.0, 900.0, 70.0], 300.0, 90.0, 1.0), [312.0, 51.0, 402.0, 69.0]);
    assert_eq!(place([100.0, 50.0, 900.0, 70.0], 850.0, 90.0, 1.0), [806.0, 51.0, 896.0, 69.0], "no room after the words: at the right edge");
    assert_eq!(place([100.0, 50.0, 150.0, 70.0], 300.0, 90.0, 1.0)[0], 100.0, "a row too narrow for it: from its left");
}

#[test]
fn only_a_turn_that_runs_in_the_open_session_is_offered_to_be_stopped() {
    let mut a = app(1.0, false);
    a.session = "s".into();
    let row = |state: &str, activity: &str, held: &str| vec![Row { session: "s".into(), provider: "claude".into(), state: state.into(), activity: activity.into(), held_by: held.into(), ..Default::default() }];
    for (state, activity, held, runs) in [("running", "working", "", true), ("running", "idle", "", false), ("disconnected", "", "", false), ("running", "working", "claude", false)] {
        a.ui.rows = row(state, activity, held);
        assert_eq!(a.turn_runs(), runs, "{state} {activity} {held}");
    }
    a.ui.rows = row("running", "working", "");
    a.session = "other".into();
    assert!(!a.turn_runs(), "another session works, not this one");
}

#[test]
fn every_answer_of_the_host_is_said_in_words() {
    assert!(said(&json!({"ok": 1, "state": "stopping"})).starts_with("Stopping."));
    assert_eq!(said(&json!({"ok": 1, "state": "idle"})), "The turn had ended already.");
    for code in ["busy", "option_unavailable", "read_only", "session_disconnected", "session_exited"] {
        assert!(!said(&json!({"ok": 0, "error": code})).contains('_'), "{code}");
    }
    assert_eq!(said(&json!({"ok": 0, "error": "host_timeout"})), "Not stopped: Lico's background program did not answer in time.");
}

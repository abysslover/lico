use super::super::scroll_oracle::app;
use super::super::ui::Row;
use super::*;

const W: usize = 1400;
const H: usize = 900;

fn frame(a: &mut App) {
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
}

fn with(goal: &str, activity: &str) -> App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row { session: a.session.clone(), provider: "codex".into(), state: "running".into(), activity: activity.into(), goal: goal.into(), busy_since: 1, ..Default::default() }];
    a
}

#[test]
fn a_goal_that_stands_still_says_why_and_one_press_on_the_button_sets_it_to_work() {
    assert_eq!((of(&json!({"goal": {"state": "usage", "objective": "o"}})), of(&json!({}))), ("usage".to_string(), String::new()));
    let mut lines = Vec::new();
    for state in ["usage", "budget", "blocked", "paused"] {
        let mut a = with(state, "idle");
        frame(&mut a);
        lines.push(a.status_line(false).expect("a line"));
        let r = a.ui.goal.expect("the button on the line");
        let (x, y) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
        assert!(!a.goal_press(r[0] - 4.0, y) && a.sent_count == 0);
        assert!(a.goal_press(x, y) && !a.goal_press(x, y), "one press is one line");
        assert_eq!(a.pending_inputs.values().map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["/goal resume"]);
    }
    lines.dedup();
    assert_eq!(lines.len(), 4, "each has its own words: {lines:?}");
}

#[test]
fn a_goal_at_work_is_named_beside_the_turn_and_has_no_button_and_a_session_without_one_says_nothing() {
    let mut a = with("active", "working");
    frame(&mut a);
    assert!(a.status_line(false).unwrap().ends_with(", on its goal"));
    assert_eq!(a.ui.goal, None);
    for (goal, activity) in [("active", "idle"), ("", "idle")] {
        let mut a = with(goal, activity);
        frame(&mut a);
        assert_eq!((a.status_line(false), a.ui.goal), (None, None), "{goal} {activity}");
    }
    let mut a = with("usage", "idle");
    a.ui.rows[0].held_by = "codex".into();
    frame(&mut a);
    assert_eq!((a.status_line(false), a.ui.goal), (None, None), "another program has the conversation");
}

#[test]
fn the_window_is_drawn_again_when_only_the_goal_or_the_holder_of_a_resting_conversation_changes() {
    let mut a = app(1.0, false);
    let status = |goal: &str, holder: &str| {
        json!({"sessions": [{"session": "s1", "provider": "codex", "state": "running", "activity": "idle", "goal": {"state": goal}, "held_by": {"name": holder, "pid": 9}}]}).to_string()
    };
    a.session = "s1".into();
    a.ui_status(&status("active", ""));
    for (goal, holder) in [("usage", ""), ("usage", "codex"), ("usage", "")] {
        a.dirty = false;
        a.ui_status(&status(goal, holder));
        assert!(a.dirty, "{goal} {holder}");
        a.dirty = false;
        a.ui_status(&status(goal, holder));
        assert!(!a.dirty, "the same again draws nothing: {goal} {holder}");
    }
}

#[test]
fn the_window_is_drawn_again_when_only_the_helpers_or_the_tasks_of_the_conversation_in_front_change() {
    let mut a = app(1.0, false);
    let status = |more: Value| {
        let mut row = json!({"session": "s1", "provider": "agy", "state": "running", "activity": "idle"});
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({"sessions": [row]}).to_string()
    };
    a.session = "s1".into();
    a.ui_status(&status(json!({})));
    let helper = |state: &str| json!({"helpers": [{"name": "busy", "what": "swarm", "state": state, "at": 7, "text": "paint"}]});
    let task = |more: Value| json!({"background_tasks": [{"what": "build", "kind": "shell", "since": 7, "ended": more}]});
    for more in [helper("works"), helper("waits"), json!({}), task(Value::Null), task(json!(9)), json!({})] {
        a.dirty = false;
        a.ui_status(&status(more.clone()));
        assert!(a.dirty, "{more}");
        a.dirty = false;
        a.ui_status(&status(more.clone()));
        assert!(!a.dirty, "the same again draws nothing: {more}");
    }
}

use super::super::scroll_oracle::app;
use super::*;

const W: usize = 1400;
const H: usize = 900;

fn frame(a: &mut App) {
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
}

fn middle(r: Rect) -> (f32, f32) {
    ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
}

/// An idle session of Claude with these tasks, `background` of them at work.
fn with(tasks: Value, background: u32) -> App {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(1_000);
    let tasks = of(&json!({"background_tasks": tasks}));
    a.ui.rows = vec![super::super::ui::Row { session: a.session.clone(), provider: "claude".into(), state: "running".into(), activity: "idle".into(), background, tasks, ..Default::default() }];
    a
}

#[test]
fn a_task_says_its_kind_how_long_it_runs_and_its_command() {
    let says = |task: Value| { let l = list_line(&of(&json!({"background_tasks": [task]}))[0], 1_000); (l.name, l.state, l.text) };
    assert_eq!(says(json!({"what": "make all", "kind": "command", "since": 995})), ("command".into(), format!("runs {}", clock_text(5)), "make all".into()));
    assert_eq!(says(json!({"what": "", "kind": "tool", "since": 0})), ("tool".into(), "runs".into(), "(the program does not say what it is)".into()));
    assert_eq!(says(json!({"what": "ls", "kind": "command", "since": 1, "ended": 990})).1, format!("ended {} ago", clock_text(10)));
    assert!(of(&json!({})).is_empty());
    assert_eq!(around_mark("claude | idle | BG: 12 | mode auto"), Some(("claude | idle | ", "BG: 12", " | mode auto")));
    assert_eq!((around_mark("idle | BG: 1"), around_mark("idle")), (Some(("idle | ", "BG: 1", "")), None));
}

#[test]
fn a_click_on_the_number_opens_the_list_over_the_strip_and_the_next_click_hides_it() {
    let mut a = with(json!([{"what": "sleep 60", "kind": "command", "since": 900}, {"what": "make", "kind": "command", "since": 800, "ended": 950}]), 1);
    frame(&mut a);
    assert_eq!(a.ui.telemetry_geom.status_text, "idle | BG: 1", "the words are the ones of the strip");
    let button = a.ui.tasks.button.expect("the words are a button");
    assert!(!a.tasks_press(button[0] - 2.0, button[1] + 1.0) && !a.tasks_open());
    let (x, y) = middle(button);
    assert!(a.tasks_press(x, y));
    frame(&mut a);
    let rect = a.ui.tasks.rect.expect("the list");
    assert!(rect[3] <= button[1] && rect[1] > 0.0, "it stands over the strip and hides nothing of it");
    assert_eq!(a.ui.tasks.rows, [format!("command | runs {} | sleep 60", clock_text(100)), format!("command | ended {} ago | make", clock_text(50))]);
    let (px, py) = middle(rect);
    assert!(a.tasks_press(px, py) && a.tasks_open(), "a press in the list is not one on the conversation");
    assert!(a.tasks_press(x, y));
    frame(&mut a);
    assert_eq!((a.ui.tasks.rect, a.tasks_open()), (None, false));
}

#[test]
fn a_long_list_is_read_with_the_wheel_and_a_number_nothing_is_known_of_opens_nothing() {
    let mut a = with((0..20).map(|n| json!({"what": format!("t{n:02}"), "kind": "command", "since": 1})).collect(), 20);
    a.tasks_toggle();
    frame(&mut a);
    let (x, y) = middle(a.ui.tasks.rect.unwrap());
    assert!(!a.tasks_wheel(-3), "the pointer is not on it");
    a.ui.mouse = (x as f64, y as f64);
    assert!(a.tasks_wheel(-100));
    frame(&mut a);
    assert!(a.ui.tasks.rows.last().unwrap().ends_with("t19") && a.ui.tasks.rows.len() < 20);
    let mut b = with(json!([]), 2);
    frame(&mut b);
    assert!(b.ui.telemetry_geom.status_text.ends_with("BG: 2") && b.ui.tasks.button.is_none(), "the number is said, and it is no button");
}

#[test]
fn a_conversation_that_waits_for_its_task_says_so_over_the_input_also_when_its_turn_has_ended() {
    let line = |a: &App| a.status_line(false);
    let mut a = with(json!([{"what": "make", "kind": "command", "since": 280}, {"what": "ls", "kind": "command", "since": 10, "ended": 20}]), 1);
    assert_eq!(line(&a), None, "nothing is waited for");
    a.ui.rows[0].waits = true;
    for activity in ["idle", "working"] {
        a.ui.rows[0].activity = activity.into();
        assert_eq!(line(&a).as_deref(), Some("… waiting for the task that it started (12 m)"), "{activity}");
    }
    a.ui.rows[0].activity = "idle".into();
    frame(&mut a);
    assert!(!a.turn_runs(), "no turn runs, so nothing is there to stop");
    a.ui.rows[0].background = 2;
    a.ui.fixed_now = Some(300);
    assert_eq!(line(&a).as_deref(), Some("… waiting for 2 tasks that it started"));
    a.ui.fixed_now = Some(280 + 3720);
    assert_eq!(line(&a), Some(format!("… waiting for 2 tasks that it started ({})", clock_text(3720))));
    a.ui.rows[0].goal = "paused".into();
    assert_eq!(line(&a).as_deref(), Some("The goal is paused"), "the line with the button of the goal stays");
    a.ui.rows[0].goal = String::new();
    a.ui.rows[0].held_by = "claude".into();
    assert_eq!(line(&a), None, "another program has the conversation");
}

#[test]
fn the_window_is_drawn_again_when_the_waiting_begins_ends_or_is_a_minute_older_and_not_every_second() {
    let mut a = app(1.0, false);
    a.session = "s1".into();
    let status = |waits: bool| json!({"sessions": [{"session": "s1", "provider": "claude", "state": "running", "activity": "idle", "background": 1, "waiting": waits, "background_tasks": [{"what": "make", "kind": "command", "since": 990}]}]}).to_string(); // one minute of the clock, 1_020 to 1_079: the line of the limits is drawn again with each
    for (now, waits, draws) in [(1_020, false, true), (1_021, true, true), (1_049, true, false), (1_050, true, true), (1_078, true, false), (1_079, false, true)] {
        a.ui.fixed_now = Some(now);
        a.dirty = false;
        a.ui_status(&status(waits));
        assert_eq!(a.dirty, draws, "{now} {waits}");
    }
}

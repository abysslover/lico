use super::super::scroll_oracle::app;
use super::*;

const W: usize = 1400;
const H: usize = 900;

fn frame(a: &mut App) {
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
}

fn helper(name: &str, doing: Doing, at: u64) -> Helper {
    Helper { name: name.into(), what: "swarm".into(), model: String::new(), doing, at, text: format!("words of {name}") }
}

fn helper_model(name: &str, model: &str, doing: Doing, at: u64) -> Helper {
    Helper { name: name.into(), what: "swarm".into(), model: model.into(), doing, at, text: format!("words of {name}") }
}

fn middle(r: Rect) -> (f32, f32) {
    ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
}

/// A session that is idle, with these helpers.
fn with(list: Vec<Helper>) -> App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![super::super::ui::Row { session: a.session.clone(), provider: "agy".into(), state: "running".into(), activity: "idle".into(), helpers: list, ..Default::default() }];
    a
}

#[test]
fn the_words_say_how_many_work_and_wait() {
    let (w, q, d) = (helper("a", Doing::Works, 0), helper("b", Doing::Waits, 0), helper("c", Doing::Done, 0));
    let says = |list: &[&Helper]| summary(&list.iter().map(|h| (*h).clone()).collect::<Vec<_>>());
    assert_eq!(says(&[]), None);
    assert_eq!(says(&[&w]).unwrap(), "1 swarm at work");
    assert_eq!(says(&[&w, &w, &q, &d]).unwrap(), "2 swarm at work, 1 waits");
    assert_eq!(says(&[&w, &q, &q]).unwrap(), "1 swarm at work, 2 wait");
    assert_eq!((says(&[&q, &d]).unwrap(), says(&[&q, &q]).unwrap()), ("1 swarm waits".into(), "2 swarm wait".into()));
    assert_eq!(says(&[&d, &d]).unwrap(), "2 swarm done");
    assert_eq!((state_words(&helper("a", Doing::Works, 100), 130), state_words(&helper("a", Doing::Works, 100), 220)), ("at work".into(), format!("at work, quiet {}", clock_text(120))));
    assert_eq!(state_words(&helper("a", Doing::Done, 100), 105), format!("done {} ago", clock_text(5)));
}

#[test]
fn the_status_of_the_host_is_read_and_what_is_not_there_is_no_helper() {
    let read = of(&json!({"helpers": [{"name": "busy", "what": "swarm", "model": "claude-opus-5-5-high", "state": "works", "at": 7, "text": "paint"}, {"name": "x", "state": "other"}]}));
    assert_eq!(read[0], Helper { name: "busy".into(), what: "swarm".into(), model: "claude-opus-5-5-high".into(), doing: Doing::Works, at: 7, text: "paint".into() });
    assert_eq!((read[1].model.as_str(), read[1].doing, of(&json!({})).len()), ("", Doing::Done, 0));
}

#[test]
fn the_button_opens_the_list_a_press_in_it_goes_no_further_and_the_button_hides_it() {
    let mut a = with(vec![helper("busy", Doing::Works, 0), helper("waiter", Doing::Waits, 0)]);
    frame(&mut a);
    assert_eq!(a.status_line(false).as_deref(), Some("1 swarm at work, 1 waits"), "an idle session says it too");
    let button = a.ui.helpers.button.expect("the button on the line");
    assert!(!a.helpers_press(button[0] - 4.0, button[1] + 1.0));
    let (x, y) = middle(button);
    assert!(a.helpers_press(x, y));
    frame(&mut a);
    let rect = a.ui.helpers.rect.expect("the list");
    assert!(rect[3] <= button[1], "it stands over the line and hides nothing of it");
    assert_eq!(a.ui.helpers.rows.len(), 2);
    assert!(a.ui.helpers.rows[0].starts_with("busy | at work") && a.ui.helpers.rows[0].ends_with("words of busy"), "{:?}", a.ui.helpers.rows);
    let (px, py) = middle(rect);
    assert!(a.helpers_press(px, py) && a.helpers_open(), "a press in the list is not one on the conversation");
    let (x, y) = middle(a.ui.helpers.button.unwrap());
    assert!(a.helpers_press(x, y));
    frame(&mut a);
    assert_eq!((a.ui.helpers.rect, a.helpers_open()), (None, false));
}

#[test]
fn a_long_list_is_read_with_the_wheel_and_stops_at_its_end() {
    let mut a = with((0..30).map(|i| helper(&format!("w{i:02}"), Doing::Works, 0)).collect());
    a.helpers_toggle();
    frame(&mut a);
    let (x, y) = middle(a.ui.helpers.rect.unwrap());
    assert!(!a.helpers_wheel(-3), "the pointer is not on it");
    a.ui.mouse = (x as f64, y as f64);
    assert_eq!((a.ui.helpers.rows.len(), a.ui.helpers.rows[0].starts_with("w00")), (MOST, true));
    assert!(a.helpers_wheel(-3));
    frame(&mut a);
    assert!(a.ui.helpers.rows[0].starts_with("w03"));
    a.helpers_wheel(-100);
    frame(&mut a);
    assert!(a.ui.helpers.rows[MOST - 1].starts_with("w29") && a.ui.helpers.rows.len() == MOST);
}

#[test]
fn helpers_that_are_all_done_leave_the_line_of_an_idle_session_and_a_working_turn_names_them_beside_it() {
    let mut a = with(vec![helper("c", Doing::Done, 0)]);
    assert_eq!(a.status_line(false), None);
    a.helpers_toggle();
    assert_eq!(a.status_line(false).as_deref(), Some("1 swarm done"), "an open list keeps its line");
    assert_eq!(a.helpers_line(Some("… working (3 s)".into())).as_deref(), Some("… working (3 s), 1 swarm done"));
    a.ui.rows.iter_mut().for_each(|r| r.helpers.clear());
    assert_eq!((a.status_line(false), a.helpers_line(Some("… working (3 s)".into())).unwrap()), (None, "… working (3 s)".into()));
    let mut b = with(vec![helper("a", Doing::Works, 0)]);
    b.ui.rows.iter_mut().for_each(|r| r.state = "exited".into());
    assert_eq!(b.status_line(false), None, "a program that ended has no helpers");
}

#[test]
fn models_are_formatted_with_thinking_and_tinted_by_provider() {
    assert_eq!(format_model_thinking(""), (String::new(), MODEL_GEMINI));
    assert_eq!(format_model_thinking("claude-opus-5-5-high"), ("Claude Opus 5.5 (High)".into(), MODEL_THIRD_PARTY));
    assert_eq!(format_model_thinking("claude-sonnet-5-5-medium"), ("Claude Sonnet 5.5 (Medium)".into(), MODEL_THIRD_PARTY));
    assert_eq!(format_model_thinking("claude-haiku-4-5-low"), ("Claude Haiku 4.5 (Low)".into(), MODEL_THIRD_PARTY));
    assert_eq!(format_model_thinking("gpt-5.4-high"), ("gpt-5.4 (High)".into(), MODEL_THIRD_PARTY));
    assert_eq!(format_model_thinking("gemini-helium-high"), ("Gemini Helium (High)".into(), MODEL_GEMINI));
    assert_eq!(format_model_thinking("gemini-4-neon-xhigh"), ("Gemini Neon (XHigh)".into(), MODEL_GEMINI));
    assert_eq!(format_model_thinking("gemini-4-carbon-minimal"), ("Gemini Carbon (Minimal)".into(), MODEL_GEMINI));
    assert_eq!(format_model_thinking("gemini-4-hydrogen-none"), ("Gemini Hydrogen (None)".into(), MODEL_GEMINI));
    assert_eq!(format_model_thinking("gemini-pro-orchestrator"), ("Orchestrator (Carbon)".into(), MODEL_GEMINI));
    assert_eq!(format_model_thinking("gemini-pro-orchestrator-neon"), ("Orchestrator (Neon)".into(), MODEL_GEMINI));
    assert_eq!(format_model_thinking("Claude Opus 5.5 (High)"), ("Claude Opus 5.5 (High)".into(), MODEL_THIRD_PARTY));
    assert_eq!(format_model_thinking("Gemini Helium (High)"), ("Gemini Helium (High)".into(), MODEL_GEMINI));
    assert_ne!(MODEL_THIRD_PARTY, MODEL_GEMINI);
}

#[test]
fn summary_appends_unique_models_and_caps_at_two_plus_remainder() {
    let opus = helper_model("a", "claude-opus-5-5-high", Doing::Works, 0);
    let opus2 = helper_model("b", "claude-opus-5-5-high", Doing::Waits, 0);
    let gemini = helper_model("c", "gemini-helium-high", Doing::Works, 0);
    let sonnet = helper_model("d", "claude-sonnet-5-5-medium", Doing::Works, 0);
    let done = helper_model("e", "gemini-4-neon-xhigh", Doing::Done, 0);
    assert_eq!(summary(&[opus.clone(), opus2.clone(), done.clone()]).as_deref(), Some("1 swarm at work, 1 waits [Claude Opus 5.5 (High)]"));
    assert_eq!(summary(&[opus.clone(), gemini.clone(), done.clone()]).as_deref(), Some("2 swarm at work [Claude Opus 5.5 (High), Gemini Helium (High)]"));
    assert_eq!(summary(&[opus, gemini, sonnet]).as_deref(), Some("3 swarm at work [Claude Opus 5.5 (High), Gemini Helium (High), +1]"));
    assert_eq!(summary(&[done]).as_deref(), Some("1 swarm done [Gemini Neon (XHigh)]"));
    assert_eq!(summary(&[helper("plain", Doing::Works, 0)]).as_deref(), Some("1 swarm at work"));
}

#[test]
fn popup_renders_four_columns_when_any_member_has_a_model() {
    let mut a = with(vec![
        helper_model("lead-opus", "claude-opus-5-5-high", Doing::Works, 0),
        helper_model("worker-g", "gemini-helium-high", Doing::Waits, 0),
        helper("plain", Doing::Done, 0),
    ]);
    a.helpers_toggle();
    frame(&mut a);
    assert_eq!(a.ui.helpers.rows.len(), 3);
    assert!(a.ui.helpers.rows[0].starts_with("lead-opus | Claude Opus 5.5 (High) | at work") && a.ui.helpers.rows[0].ends_with(" | words of lead-opus"), "{:?}", a.ui.helpers.rows);
    assert!(a.ui.helpers.rows[1].starts_with("worker-g | Gemini Helium (High) | waits ") && a.ui.helpers.rows[1].ends_with(" | words of worker-g"), "{:?}", a.ui.helpers.rows);
    assert!(a.ui.helpers.rows[2].starts_with("plain |  | done ") && a.ui.helpers.rows[2].ends_with(" | words of plain"), "{:?}", a.ui.helpers.rows);
}

#[test]
fn korean_translations_use_swarm_without_middle_dots() {
    let _ko = lang::scoped(lang::Lang::Korean);
    for (en, ko) in [
        ("Show swarm", "스웜 보기"),
        ("Hide swarm", "스웜 숨기기"),
        ("Swarm of this conversation", "이 대화의 스웜"),
        ("1 swarm at work", "스웜 1 작업 중"),
        ("2 swarm at work, 1 waits", "스웜 2 작업 중, 1 대기"),
        ("1 swarm at work, 2 wait", "스웜 1 작업 중, 2 대기"),
        ("1 swarm waits", "스웜 1 대기"),
        ("2 swarm wait", "스웜 2 대기"),
        ("2 swarm done", "스웜 2 완료"),
        ("2 swarm at work [Claude Opus 5.5 (High), Gemini Helium (High)]", "스웜 2 작업 중 [Claude Opus 5.5 (High), Gemini Helium (High)]"),
    ] {
        let got = lang::say(en);
        assert_eq!(got.as_ref(), ko, "{en}");
        assert!(!got.chars().any(|c| c as u32 == 0xB7), "middle dot in {got}");
    }
}

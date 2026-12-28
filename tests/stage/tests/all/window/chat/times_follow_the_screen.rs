//! M25-P33: after the wheel flings far above what the first `stamps` request covered in a 400-turn agy SQLite store, the window requests the screen's times immediately via the frame fast path
//! (not waiting for the 1-second tick) and paints them into the gutter within a fraction of a second.

use lico_stage::agy::conversation;
use lico_stage::agy_store::{Step, Store};
use lico_stage::{received, sent, wait_until, Desk, Programs, Window};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

const ANSWER_LINES: usize = 16;
const FLING_NOTCHES: usize = 150;
/// One page above comes for a turn of the wheel however long it is, and every notch is a frame to draw: on the way there these are enough for a page.
const PAGE_NOTCHES: usize = 40;
const LIMIT: Duration = Duration::from_millis(800);

fn long_turns(count: usize) -> Vec<Step> {
    let mut steps = Vec::with_capacity(count * 2);
    let (mut idx, mut now) = (0i64, 1_764_000_000u64);
    for n in 0..count {
        steps.push(Step::person(idx, Some(now), &format!("question {n}")));
        idx += 1;
        let answer: String = (0..ANSWER_LINES).map(|j| format!("answer {n} line {j}")).collect::<Vec<_>>().join("\n");
        steps.push(Step::program(idx, Some(now + 1), Some(&answer), None, None));
        idx += 1;
        now += 10;
    }
    steps
}

fn settled_agy(window: &Window, mut check: impl FnMut(&Value) -> bool) -> Value {
    window.until(|u| u["lines_buffered"].as_u64() > Some(0) && u["history_pending"] == false && check(u))
}

fn fling(window: &Window, notches: usize) {
    let (wx, wy, ..) = window.display.place(window.id());
    window.display.point(600.0 + f64::from(wx), 300.0 + f64::from(wy));
    for _ in 0..notches {
        window.display.button(4, true);
        std::thread::sleep(Duration::from_millis(1));
        window.display.button(4, false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn fling_far(window: &Window) {
    let end = Instant::now() + Duration::from_secs(20); // (only the way there: how far a fling goes is the speed of the machine)
    while window.ui()["first_seq"].as_i64() >= Some(-2900) && Instant::now() < end {
        fling(window, PAGE_NOTCHES);
    }
    loop {
        fling(window, FLING_NOTCHES);
        if window.ui()["first_seq"].as_i64() < Some(-3000) || Instant::now() >= end {
            return;
        }
    }
}

#[test]
fn the_times_of_a_screen_flung_far_from_known_are_asked_at_once_and_drawn_within_a_fraction_of_a_second() {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let folder = desk.folder.join("work");
    std::fs::create_dir_all(&folder).unwrap();

    // Populate the real SQLite store where agy keeps its conversations under $HOME.
    let db_path = desk.folder.join("home/.gemini/antigravity-cli/conversations").join(format!("{}.db", conversation()));
    Store::default().make(&db_path, &long_turns(400));
    std::fs::set_permissions(&db_path, std::fs::Permissions::from_mode(0o600)).unwrap();

    let sessions_file = format!("{}.sessions", received(&desk.folder, "agy").display());
    std::fs::write(
        sessions_file,
        json!({(conversation()): [{"role": "user", "text": "earlier question"}, {"role": "agent", "text": "earlier answer"}]}).to_string(),
    )
    .unwrap();

    let args = Programs::new().with(&desk.folder, "agy", &[]).args(&desk.folder);
    desk.host(0, &args);
    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "fold_answers": true}));
    let made = conn.ok(json!({"op": "session.create", "kind": "agy", "cwd": folder, "resume_id": conversation()}));
    let sid = made["session"].as_str().unwrap().to_string();
    wait_until(|| {
        let opened: Vec<_> = sent(&desk.folder, "agy")
            .into_iter()
            .filter(|m| matches!(m["method"].as_str(), Some("session/new" | "session/resume" | "session/load")))
            .map(|m| (m["method"].as_str().unwrap().to_string(), m["params"]["sessionId"].as_str().unwrap_or("").to_string()))
            .collect();
        opened == [("session/resume".to_string(), conversation().to_string())]
    });

    let window = desk.candidate(&["--ui"]);
    window.focus();
    window.send(&format!("show {sid}"));
    window.expect("state", Some("subscribed"));

    let first = settled_agy(&window, |s| s["unfilled"] == false && s["scroll"] == 0 && s["times"]["drawn"].as_array().is_some_and(|d| !d.is_empty()));
    assert!(first["times"]["gutter"].as_u64() > Some(0), "window is wide enough for the times column");

    fling_far(&window);
    let (mut top, mut stopped, mut shown) = (None::<String>, Instant::now(), None::<Instant>);
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        let state = window.ui();
        let now = Instant::now();
        if let Some(row0) = state["screen"].as_array().and_then(|s| s.first()).and_then(Value::as_str) {
            if top.as_deref() != Some(row0) {
                (top, stopped, shown) = (Some(row0.to_string()), now, None);
            }
        }
        if top.is_some() && shown.is_none() && state["first_seq"].as_i64() < Some(-3000) && state["times"]["drawn"].as_array().is_some_and(|d| !d.is_empty()) {
            shown = Some(now);
        }
        if top.is_some() && now.duration_since(stopped) > LIMIT + Duration::from_millis(700) && (shown.is_some() || state["first_seq"].as_i64() < Some(-3000)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }

    let moved = window.ui();
    assert!(
        moved["first_seq"].as_i64() < Some(-3000) && moved["screen"][0] != first["screen"][0],
        "wheel took screen far above first request: first_seq={} screen0={}",
        moved["first_seq"],
        moved["screen"][0],
    );
    let shown_at = shown.unwrap_or_else(|| panic!("the times of the screen never came: {}", moved["times"]));
    let waited = shown_at.duration_since(stopped);
    assert!(waited < LIMIT, "the times came {:.2} s after screen stopped: {}", waited.as_secs_f64(), moved["times"]);
    assert!(moved["times"]["fast"].as_u64() >= Some(1), "request came from frame fast path, not 1s tick: {}", moved["times"]);
    let lo = moved["times"]["lo"].as_i64().unwrap();
    let hi = moved["times"]["hi"].as_i64().unwrap();
    let scr0 = moved["times"]["screen"][0].as_i64().unwrap();
    let scr1 = moved["times"]["screen"][1].as_i64().unwrap();
    assert!(lo <= scr0 && scr1 <= hi, "what was asked covers the screen: {}", moved["times"]);
}

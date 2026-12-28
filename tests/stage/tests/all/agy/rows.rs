//! The window scrolls by what it shows (M25-P26): an answer is one folded row, a step of the wheel or a page key moves by whole rows, what was in sight stays, the screen is never blank under the last line,
//! and the page above is read from the program's store before it is needed. Judged by what the window says that it shows.

use lico_stage::agy::{conversation, knows, opened, put_store};
use lico_stage::agy_store::Step;
use lico_stage::{centre, new_session, wait_until, Desk, Programs, Window};
use serde_json::{json, Value};
use std::time::Duration;

use super::store::{turns, BASE};

const FOLDED: &str = "▸";
const END: &str = "/ 16 lines";

/// So many questions, each answered with 16 lines.
pub fn long_turns(count: i64) -> Vec<Step> {
    let turn = |n: i64| {
        let answer = (0..16).map(|j| format!("answer {n} line {j}")).collect::<Vec<_>>().join("\n");
        [Step::person(2 * n, Some(BASE + 10 * n as u64), &format!("question {n}")), Step::program(2 * n + 1, Some(BASE + 10 * n as u64 + 1), Some(&answer), None, None)]
    };
    (0..count).flat_map(turn).collect()
}

/// A window that shows a conversation with these steps in the store of agy; the number of the session.
fn showing(steps: &[Step], fold: bool) -> (Window, String) {
    let desk = Desk::sized(1200, 800);
    desk.host(0, &Programs::new().with(&desk.folder, "agy", &[]).args(&desk.folder));
    put_store(&desk.folder, conversation(), steps);
    knows(&desk.folder, &[conversation()]);
    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "fold_answers": fold}));
    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": desk.folder.folder("work"), "resume_id": conversation()}));
    wait_until(|| opened(&desk.folder) == [("session/resume".to_string(), Some(conversation().to_string()))]);
    let window = desk.open();
    shows(&window, &sid);
    (window, sid)
}

fn shows(window: &Window, sid: &str) {
    window.send(&format!("show {sid}"));
    window.expect("state", Some("subscribed"));
}

/// What the window says once it has lines, waits for no page and `check` holds.
fn still(window: &Window, check: impl Fn(&Value) -> bool) -> Value {
    window.until(|u| u["lines_buffered"].as_i64() > Some(0) && u["history_pending"] == false && check(u))
}

fn screen(u: &Value) -> Vec<String> {
    serde_json::from_value(u["screen"].clone()).unwrap()
}

fn avail(u: &Value) -> usize {
    u["fill"][0].as_u64().unwrap() as usize
}

fn last(rows: &[String], count: usize) -> &[String] {
    &rows[rows.len().saturating_sub(count)..]
}

/// The steps by which `later` lies above `earlier`, judged by the rows that both hold: up to `want` of them and never fewer than 20.
fn moved_by(later: &[String], earlier: &[String], want: usize, upto: usize) -> Option<usize> {
    (1..upto).find(|by| {
        let rows = want.min(earlier.len().saturating_sub(*by));
        rows >= 20 && later.len() >= rows && last(later, rows) == &earlier[earlier.len() - by - rows..earlier.len() - by]
    })
}

fn wheel_up(window: &Window, times: u32) {
    window.clicks((600.0, 300.0), 4, times);
}

#[test]
fn the_wheel_and_the_page_keys_move_by_whole_rows_keep_what_is_in_sight_and_leave_no_blank_row() {
    let (window, sid) = showing(&long_turns(40), true);
    let u = still(&window, |u| u["unfilled"] == false && u["scroll"] == 0);
    let before = screen(&u);
    assert!(avail(&u) >= 10 && before.len() >= avail(&u), "{} {}", before.len(), avail(&u));
    assert!(before.last().unwrap().starts_with(FOLDED) && before.last().unwrap().ends_with(END), "{:?}", before.last());
    assert!(u["history_requests"].as_i64() >= Some(1) && u["first_seq"].as_i64() < Some(0), "the end is shorter than the screen, so the page above was read at once");

    wheel_up(&window, 1);
    let moved = screen(&still(&window, |u| u["scroll"].as_f64() > Some(0.0)));
    let by = moved_by(&moved, &before, 40, 13);
    assert!(by.is_some_and(|by| by % 3 == 0), "steps of three rows: {by:?} {:?} {:?}", last(&before, 7), last(&moved, 5));
    assert!(moved.iter().filter(|row| row.starts_with(FOLDED)).all(|row| row.ends_with(END)), "no folded answer is cut");

    window.key("Prior");
    let paged = still(&window, |u| last(&screen(u), 30) != last(&moved, 30));
    assert!(moved_by(&screen(&paged), &moved, 30, avail(&paged)).is_some(), "less than a screen, and what was in sight stays");

    // up to the first word, and the screen is full at every stop
    let top = (0..60).find_map(|_| {
        let u = still(&window, |_| true);
        if screen(&u)[0] == "|  question 0" && screen(&u).len() == avail(&u) {
            return Some(u);
        }
        assert_eq!(u["unfilled"], false, "{} rows of {}", screen(&u).len(), u["fill"]);
        window.key("Prior");
        still(&window, |now| last(&screen(now), 30) != last(&screen(&u), 30));
        None
    });
    let top = top.expect("the first word is reached");
    let (first, rows) = (screen(&top), avail(&top));
    assert!(top["history_requests"].as_i64() >= Some(3) && top["first_seq"].as_i64() < Some(0));
    window.key("Prior");
    std::thread::sleep(Duration::from_millis(600));
    let same = still(&window, |_| true);
    assert!(screen(&same) == first && same["history_requests"] == top["history_requests"], "above the first word there is nothing to move to or to ask for");

    window.key("Next");
    let down = screen(&still(&window, |u| screen(u).len() > rows));
    assert!(down[..rows] == first[..] && down.len() == 2 * rows - 1, "{} of {rows}", down.len());
    window.key("End");
    assert_eq!(screen(&still(&window, |u| u["scroll"] == 0)).last(), before.last());

    // shown again: what was asked for the last view is asked anew
    shows(&window, &sid);
    let again = screen(&still(&window, |u| u["first_seq"].as_i64() < Some(0) && u["first_seq"].is_number() && u["unfilled"] == false && u["scroll"] == 0));
    assert!(again.len() >= rows && again.last() == before.last(), "{}", again.len());
}

#[test]
fn the_wheel_goes_up_through_the_store_to_the_first_word_and_the_lines_there_have_their_times() {
    let (window, _) = showing(&turns(40), false);
    let u = still(&window, |_| true);
    assert_eq!(u["unfilled"], false);
    let lines = || window_lines(&window);
    let mut fronts = vec![u["first_seq"].as_i64().unwrap()];
    let reached = (0..60).any(|_| {
        wheel_up(&window, 40);
        let u = still(&window, |_| true);
        fronts.push(u["first_seq"].as_i64().unwrap());
        lines().contains(">> question 0\"")
    });
    let u = window.ui();
    assert!(reached && u["history_requests"].as_i64() >= Some(2) && fronts.last() < Some(&0), "{fronts:?}");
    assert!(u["history_lines"].as_i64() >= Some(96) && fronts.is_sorted_by(|a, b| a >= b), "{} {fronts:?}", u["history_lines"]);
    wheel_up(&window, 30);
    std::thread::sleep(Duration::from_millis(500));
    let top = window.ui();
    assert_eq!(top["history_requests"], u["history_requests"], "nothing is above the first word");
    let times = &window.until(|u| u["times"]["first"].is_number())["times"];
    assert!(times["lo"].as_i64() < Some(0) && times["first"].as_i64() >= Some(BASE as i64), "{times}");
    assert!(times["approx_below"].is_null() || times["approx_below"].as_i64() >= Some(0), "{times}");
    window.key("End");
    window.until(|u| u["scroll"] == 0);
    assert!(lines().contains(">> question 39"));
}

/// The lines the window holds.
fn window_lines(window: &Window) -> String {
    window.send("lines");
    window.expect("lines", None)["lines"].to_string()
}

/// The owner's picture of 2026-12-25 (M31-P07n): such a session was opened with nothing but the line that it works, and the box right under it.
#[test]
fn a_conversation_that_worked_for_long_opens_with_its_last_words_the_box_at_the_bottom_and_a_bar_to_press() {
    let desk = Desk::new();
    desk.host(0, &Programs::new().with(&desk.folder, "claude", &[]).args(&desk.folder));
    let work = desk.folder.folder("work");
    desk.last_in(&work, json!({}));
    let mut conn = desk.conn();
    let [short, long] = ["short", "long"].map(|name| new_session(&mut conn, "claude", json!({"cwd": work, "name": name})));
    let mut turn = 0;
    let mut tell = |of: &(String, i64), text: String, ends: bool| {
        turn += 1;
        conn.ok(json!({"op": "input", "session": of.0, "generation": of.1, "request_id": format!("r{turn}"), "text": text}));
        if ends {
            wait_until(|| conn.session(&of.0)["activity"] == "idle");
        }
    };
    tell(&short, format!("say:{}", json!(["just one answer"])), false);
    for n in 1..4 {
        tell(&long, format!("say:{}", json!((0..20).map(|k| format!("earlier answer {n}.{k}")).collect::<Vec<_>>())), true);
    }
    for _ in 0..3 {
        tell(&long, "steps:300".into(), true); // about 1,800 lines of tools, which the conversation does not show
    }
    tell(&long, "quiet:600".into(), false);

    let window = desk.open();
    window.to_front(&short.0);
    let u = window.until(|u| u["shown_lines"].as_array().is_some_and(|l| l.contains(&json!("just one answer"))));
    let bottom = u["editor"]["rect"].clone();
    assert!(bottom[1].as_f64().unwrap() > u["layout"]["window_size"][1].as_f64().unwrap() * 0.8 && u["chat_bar"]["track"].is_null(), "{bottom} {}", u["chat_bar"]);
    window.to_front(&long.0);
    let u = still(&window, |u| u["unfilled"] == false);
    assert!(screen(&u).iter().any(|row| row == "earlier answer 3.19") && screen(&u).len() + 1 >= avail(&u), "{:?}", last(&screen(&u), 5));
    assert_eq!(u["editor"]["rect"], bottom);
    let bar = &u["chat_bar"];
    assert!(bar["track"].is_array() && bar["thumb"][3].as_f64().unwrap() >= bar["track"][3].as_f64().unwrap() - 2.0, "{bar}");

    // the top of the bar: words that had not been read when it was pressed
    window.click((centre(&bar["track"]).0, bar["track"][1].as_f64().unwrap() + 2.0));
    let up = still(&window, |u| screen(u)[0].starts_with(">> say:") && !screen(u).iter().any(|row| row == "earlier answer 3.19"));
    assert_eq!(up["editor"]["rect"], bottom, "the lines moved and the box did not");
    window.type_text("hello");
    let u = window.until(|u| u["input"] == "hello");
    assert!(u["scroll"].as_f64() > Some(0.0), "a word can be written wherever the person looks");
}

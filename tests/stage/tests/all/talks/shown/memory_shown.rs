//! What a session's program holds in memory: its own, that of the programs it started and of the programs these started, in the answer of the host, the row, the hint under the mouse and the total.

use lico_stage::{claude_args, new_session, wait_for, Desk};
use serde_json::{json, Value};

use crate::talks::common::{input, text, valid};

/// KiB that the program, the one it starts and the one that one starts take and touch.
const HELD: i64 = (60 + 40 + 20) << 10;

fn figure(memory: &Value, key: &str) -> i64 {
    memory[key].as_i64().unwrap_or_else(|| panic!("no {key}: {memory}"))
}

/// The files a program maps (itself, libc) are in the whole and not in what is its own: KiB.
fn mapped(memory: &Value) -> i64 {
    figure(memory, "rss_kb") - figure(memory, "private_kb")
}

/// The number before the first M of a text that has one.
fn mib(text: &str) -> Option<i64> {
    let digits = |head: &str| head.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect::<String>();
    text.match_indices('M').find_map(|(at, _)| digits(&text[..at]).parse().ok())
}

#[test]
fn a_session_shows_what_its_program_and_everything_below_it_hold_in_the_row_the_hint_and_the_total() {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let (session, generation) = new_session(&mut conn, "claude", json!({"name": "memo"}));
    let window = desk.open();
    let mut memory = || Some(conn.session(&session)["memory"].take()).filter(|memory| !memory.is_null());
    // a look can come while the program still starts, before its files are there
    let idle = wait_for(|| memory().filter(|memory| mapped(memory) >= FILES));
    assert_eq!(idle["processes"], 1);
    assert!((0..HELD).contains(&figure(&idle, "private_kb")) && figure(&idle, "rss_kb") < HELD, "a program this small may be said to have nothing of its own (UNCOUNTED): {idle}");
    let gained = |memory: &Value| figure(memory, "private_kb") - figure(&idle, "private_kb");
    conn = desk.conn();
    valid(&mut conn, input(&session, generation, "t", "hold:60:40:20"));
    let mut memory = || Some(conn.session(&session)["memory"].take()).filter(|memory| !memory.is_null());
    // every page was touched, so nothing counts less than it holds
    let held = wait_for(|| memory().filter(|memory| memory["processes"] == 3 && gained(memory) >= HELD - UNCOUNTED));
    assert!(gained(&held) <= HELD + SLACK, "{held} after {idle}");
    assert!(mapped(&held) >= 3 * FILES, "three programs, each with its files: {held}");
    let all = valid(&mut conn, json!({"op": "status"}));
    assert!(all["host_memory"]["processes"] == 1 && figure(&all["host_memory"], "private_kb") > 0, "{all}");

    let near = |shown: &str| mib(shown).is_some_and(|shown| (shown - (figure(&held, "rss_kb") >> 10)).abs() <= 15); // the row gives the nearest ten, and two looks differ a little
    window.until(|u| text(&u["list_text"]).split('\t').any(|cell| cell.ends_with('M') && near(cell)));
    let total = window.until(|u| near(text(&u["memory"]["total"])))["memory"]["total"].take();
    let total = text(&total);
    assert!(total.starts_with("mem sessions ") && total.contains(" host ") && total.contains(" window "), "{total}");

    window.point(window.tab_body(&session));
    let hint = window.until(|u| u["memory"]["hover"] == session);
    for part in [" own (RSS ", "3 processes", "detached", "shared between processes"] {
        assert!(text(&hint["hint"]).contains(part), "{part}: {}", hint["hint"]);
    }
    window.point((hint["layout"]["list_w"].as_f64().unwrap() + 200.0, 300.0));
    let away = window.until(|u| u["memory"]["hover"].is_null());
    assert!(!text(&away["hint"]).contains(" own (RSS "), "{}", away["hint"]);

    valid(&mut conn, json!({"op": "session.close", "session": session, "generation": generation}));
    assert_eq!(conn.session(&session)["memory"], Value::Null, "a session that is closed holds nothing");
}

/// KiB of files a stand-in maps at the least, and KiB that three of them hold besides what they were told to.
const FILES: i64 = 1 << 10;
const SLACK: i64 = 6 << 10;
/// The kernel adds up the pages of a process on each processor by itself and tells the sum before the last few are in it: KiB for the three of them.
const UNCOUNTED: i64 = 1 << 10;

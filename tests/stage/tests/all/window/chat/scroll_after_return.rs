//! M31-P07h / M31-P07n / M31-P07q / M31-P07y: returning from another conversation refills the screen above a long folded answer without needing the wheel; a multi-screen paragraph without line
//! breaks is all present and scrolls smoothly through every part to its first word; `End` and the `Newest words (End)` button return directly to the bottom.

use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, lines, new_session, wait_until, Desk, Window};
use serde_json::{json, Value};
use std::time::Duration;

fn screen_rows(u: &Value) -> Vec<String> {
    u["screen"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

fn shown_lines(u: &Value) -> Vec<String> {
    u["shown_lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

fn word_number(row: &str) -> Option<i64> {
    let after = row.split("낱말").nth(1)?;
    let digits = after.split("번은").next()?;
    digits.parse::<i64>().ok()
}

#[test]
fn the_sayings_above_a_very_long_answer_are_on_the_screen_after_a_visit_to_another_conversation() {
    let desk = Desk::new();
    let log_dir = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "fold_answers": true}));
    let acc = account(&mut conn, "claude", "Work");
    let (long_sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "long"}));
    for (n, text) in [(1usize, "the very first question"), (2, "lines:900")] {
        conn.ok(json!({"op": "input", "session": long_sid, "generation": generation, "request_id": format!("q{n}"), "text": text}));
        wait_until(|| conn.session(&long_sid)["activity"] == "idle" && lines(&log_dir, &long_sid).iter().filter(|r| *r == "[turn completed]").count() >= n);
    }
    let (other_sid, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "other"}));

    let window = desk.open();
    window.send("load");
    for sid in [&long_sid, &other_sid, &long_sid] {
        window.click(window.tab_body(sid));
        window.until(|u| u["selected"] == *sid);
    }
    window.until(|u| u["lines_buffered"].as_u64() > Some(0));
    window.until(|u| screen_rows(u).iter().any(|row| row.contains("the very first question")));
}

/// Turns the wheel under the pointer without the pause between two clicks of a button: there are some twenty-five screens to the top. Only at the top, where nothing is drawn, the wait is a whole second.
fn roll_up(window: &Window, notches: usize) {
    let since = window.frames();
    for _ in 0..notches {
        window.display.button(4, true);
        std::thread::sleep(Duration::from_millis(2));
        window.display.button(4, false);
        std::thread::sleep(Duration::from_millis(2));
    }
    window.settle(since, 1000);
}

#[test]
fn a_long_text_a_person_wrote_is_all_there_from_its_first_word_to_its_last() {
    let desk = Desk::new();
    let log_dir = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.host(0, &args);

    let paragraph: String = (0..700).map(|n| format!("낱말{n}번은 여기에 있습니다.")).collect::<Vec<_>>().join(" ");
    let listed: String = (0..30).map(|n| format!("{n}번째 줄입니다")).collect::<Vec<_>>().join("\n");

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "long"}));

    let window = desk.open();
    window.click(window.tab_body(&sid));
    window.until(|u| u["selected"] == sid);
    for (n, text) in [(1usize, paragraph.as_str()), (2, listed.as_str())] {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": format!("q{n}"), "text": text}));
        wait_until(|| lines(&log_dir, &sid).iter().filter(|r| *r == "[turn completed]").count() >= n);
    }

    let u = window.until(|u| shown_lines(u).iter().any(|row| row.contains("29번째 줄입니다")));
    let rows = shown_lines(&u);
    let check_whole = |lead: &str| {
        let said = rows.join(" ");
        assert!(said.contains(&format!("{lead}{paragraph}")), "all of the paragraph in order ({lead})");
        for n in 0..30 {
            let needle = format!("{n}번째 줄입니다");
            assert!(rows.iter().any(|row| row.contains(&needle)), "missing {needle}");
        }
    };
    check_whole(">> ");
    check_whole("echo: ");

    let mut seen = Vec::new();
    window.point((700.0, 300.0));
    for _ in 0..80 {
        let last = screen_rows(&window.ui()).pop().unwrap();
        seen.push(last.clone());
        roll_up(&window, 4);
        window.settled();
        if screen_rows(&window.ui()).last().map(String::as_str) == Some(last.as_str()) {
            break;
        }
    }
    let at: Vec<i64> = seen.iter().filter_map(|row| word_number(row)).collect();
    let steps: Vec<i64> = at.windows(2).filter(|p| p[0] > p[1]).map(|p| (p[0] - p[1]).abs()).collect();
    assert!(at.len() > 8 && steps.iter().max().is_some_and(|most| *most < 100), "no step jumps over unseen words: at={at:?} steps={steps:?}");
    assert!(screen_rows(&window.ui()).iter().any(|row| row.contains("낱말0번은")), "the first word is on the screen at the top");

    window.key("End");
    window.until(|u| screen_rows(u).last().is_some_and(|row| row.contains("29번째 줄입니다")));

    // M31-P07y: while older words are shown, a button returns to the newest ones at once.
    window.until(|u| u["newest"]["button"].is_null());
    window.clicks((700.0, 300.0), 4, 6);
    let button = window.when(|u| u["newest"]["button"].is_array().then(|| u["newest"]["button"].clone()));
    assert!(!screen_rows(&window.ui()).last().unwrap().contains("29번째 줄입니다"));
    window.click(centre(&button));
    window.until(|u| u["newest"]["button"].is_null() && screen_rows(u).last().is_some_and(|row| row.contains("29번째 줄입니다")));
}

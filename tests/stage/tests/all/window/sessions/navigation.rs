//! Navigation shortcuts (`Ctrl+N`, `Ctrl+A`, `Ctrl+Tab`, `Alt+1..9`, `Esc`), permanent hint bar, and `< Back` panel button.

use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, new_session, Conn, Desk, LIGHT};
use serde_json::json;
use std::time::Duration;

fn three_sessions() -> (Desk, Conn, Vec<String>) {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let a = account(&mut conn, "claude", "Work");
    let ids = (0..3)
        .map(|_| new_session(&mut conn, "claude", json!({"account": a})).0)
        .collect();
    (desk, conn, ids)
}

#[test]
fn ctrl_n_and_ctrl_a_work_inside_a_session_view_and_a_permanent_hint_line_says_so() {
    let (desk, _conn, ids) = three_sessions();
    let window = desk.candidate(&["--ui"]);
    window.focus();
    window.send(&format!("show {}", ids[0]));
    window.expect("state", Some("subscribed"));
    let state = window.until(|u| {
        u["selected"] == ids[0].as_str() && u["rows"].as_array().is_some_and(|r| r.len() == 3)
    });

    // Permanent hint line in every view, and drawn on the screen (not only in the model).
    let hint = state["hint"].as_str().unwrap_or("");
    assert!(
        hint.contains("Ctrl+N new session")
            && hint.contains("Ctrl+Q quit")
            && !hint.contains("Ctrl+A")
            && !hint.contains("send to session")
            && hint.contains("Ctrl+Tab next session"),
        "unexpected hint: {hint:?}"
    );
    let place = &state["path_bar"]["hint_rect"]; // the last line, under the row of the path
    let at = |i: usize| place[i].as_f64().unwrap_or_else(|| panic!("no place of the hint: {place}")).round() as usize;
    assert!(at(3) > at(1) + 10, "the hint has a line of its own: {place}");
    let light = window.shot().bright((at(0), at(1), at(2), at(3)), LIGHT);
    assert!(light > 150, "the hint line is drawn in its own rows {place}: {light} light pixels");

    window.key("ctrl+n");
    let opened = window.until(|u| !u["panel"].is_null());
    assert!(
        opened["panel"]["title"].as_str().unwrap_or("").starts_with("New session"),
        "{}",
        opened["panel"]
    );
    window.key("Escape");
    window.until(|u| u["panel"].is_null());

    window.key("ctrl+a");
    let opened = window.until(|u| !u["panel"].is_null());
    assert_eq!(opened["panel"]["title"], "Accounts");
    // M33-P31: a button before the title is the way back, not a line that names a key.
    let state = window.until(|u| u["panel"]["back"].is_array());
    let hint = state["hint"].as_str().unwrap_or("");
    let body = state["panel"]["body"].as_array().unwrap();
    assert!(
        !hint.contains("Esc") && !body.iter().any(|line| line.as_str().unwrap_or("").contains("Esc")),
        "{}",
        state["panel"]
    );
    window.click(centre(&state["panel"]["back"]));
    window.until(|u| u["panel"].is_null());
}

#[test]
fn ctrl_tab_alt_digits_and_escape_move_between_sessions_and_back_to_the_start_screen() {
    let (desk, mut conn, ids) = three_sessions();
    let window = desk.candidate(&["--ui"]);
    window.focus();
    let state = window.until(|u| {
        u["rows"].as_array().is_some_and(|r| r.len() == 3)
            && u["layout"]["rows"].as_array().is_some_and(|r| r.len() == 3)
    });
    let order: Vec<String> = state["layout"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[2].as_str().unwrap().to_string())
        .collect();
    let mut sorted_order = order.clone();
    sorted_order.sort();
    let mut sorted_ids = ids.clone();
    sorted_ids.sort();
    assert_eq!(sorted_order, sorted_ids);
    assert!(
        state["list_text"].as_str().unwrap_or("").lines().nth(1).unwrap_or("").starts_with(" 1 "),
        "{}",
        state["list_text"]
    );
    assert_eq!(state["selected"], "");
    assert!(state["start_screen"].as_str().unwrap_or("").contains("Ctrl+N  new session"));

    window.key("alt+2");
    assert_eq!(window.until(|u| u["selected"] == order[1].as_str())["selected"], order[1].as_str());
    window.key("ctrl+Tab");
    assert_eq!(window.until(|u| u["selected"] == order[2].as_str())["selected"], order[2].as_str());
    window.key("ctrl+Tab");
    assert_eq!(window.until(|u| u["selected"] == order[0].as_str())["selected"], order[0].as_str());
    window.key("ctrl+shift+Tab");
    assert_eq!(window.until(|u| u["selected"] == order[2].as_str())["selected"], order[2].as_str());

    // A draft stays with its session and Esc with text in the line does not leave the session.
    window.type_text("draft");
    window.until(|u| u["input"] == "draft");
    window.key("Escape");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(window.ui()["selected"], order[2].as_str());
    window.key("ctrl+Tab");
    window.until(|u| u["selected"] == order[0].as_str());
    window.key("ctrl+shift+Tab");
    assert_eq!(
        window.until(|u| u["selected"] == order[2].as_str() && u["input"] == "draft")["input"],
        "draft"
    );
    window.key("ctrl+u");
    window.until(|u| u["input"] == "");
    window.key("Escape");
    let state = window.until(|u| u["selected"] == "");
    assert!(state["start_screen"].as_str().unwrap_or("").contains("Ctrl+N  new session"));
    let status = conn.ok(json!({"op": "status"}));
    let states: Vec<&str> = status["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, vec!["running", "running", "running"]);
}

//! Status of a conversation at the bottom only (M24-P11f): the first line of the conversation starts directly under a border below the tab bar, the bottom telemetry strip leads with
//! the state while omitting provider/account and keeping the folder room (a Bot session says its place once in the path bar), and the dump's `header` still carries the status text.

use lico_stage::accounts::account;
use lico_stage::{claude_args, lines, new_session, wait_until, Desk};
use serde_json::{json, Value};

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("expected rect, got {value}")))
}

#[test]
fn the_conversation_has_no_line_of_status_at_its_top_and_the_strip_at_the_bottom_says_it() {
    let desk = Desk::new();
    let log = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log.clone().into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "edge"}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "q1", "text": "First question"}));
    wait_until(|| conn.session(&sid)["activity"] == "idle" && lines(&log, &sid).iter().any(|l| l == "[turn completed]"));

    let window = desk.open();
    window.send("load");
    window.until(|u| u["tabs"]["items"].as_array().is_some_and(|items| items.len() == 1));
    window.click(window.tab_body(&sid));
    let u = window.until(|u| {
        u["selected"] == sid
            && u["shown_lines"].as_array().is_some_and(|l| l.len() >= 2)
            && u["telemetry"]["status_text"].as_str().is_some_and(|s| !s.is_empty())
            && u["layout"]["lines"].as_array().is_some_and(|l| !l.is_empty())
    });

    // the first line of the conversation is the first row under the border: no status line stands above it
    let chat_top = u["layout"]["chat_top"].as_f64().unwrap();
    let first_line_y = u["layout"]["lines"][0][0].as_f64().unwrap();
    assert!((first_line_y - chat_top).abs() < 0.5, "first line {first_line_y} vs chat_top {chat_top}");

    let font = u["settings"]["font_px"].as_f64().unwrap();
    let menu_rect = rect(&u["menu"]["titles"][0]["rect"]);
    let menu_h = menu_rect[3] - menu_rect[1];
    let scale = menu_h / (font + 10.0);
    let tabs_bottom = chat_top - 6.0 * scale;
    let tab_rect = rect(&u["tabs"]["items"][0]["rect"]);
    assert!((tab_rect[3] - tabs_bottom).abs() <= 2.0 * scale, "tabs end where border begins: {tab_rect:?} vs {tabs_bottom}");

    // the border rule is drawn across the main area, distinct from chat ground and bar above
    let shot = window.shot();
    let (wx, wy, ..) = window.display.place(window.id());
    let (wx, wy) = (wx.max(0) as usize, wy.max(0) as usize);
    let x_a = wx + u["layout"]["list_w"].as_u64().unwrap() as usize + 100;
    let x_b = shot.width - 100;
    for y in [tabs_bottom as usize, (tabs_bottom + 2.0 * scale) as usize - 1] {
        let py = wy + y;
        assert_eq!(shot.gray(x_a, py), shot.gray(x_b, py), "rule at row {y} differs across width");
        assert_ne!(shot.gray(x_a, py), shot.gray(x_a, wy + chat_top as usize), "rule at row {y} matches chat ground");
        assert_ne!(shot.gray(x_a, py), shot.gray(x_a, wy + (tabs_bottom + 3.0 * scale) as usize), "rule at row {y} matches margin ground");
    }
    assert!(shot.gray(x_a, wy + tabs_bottom as usize) > shot.gray(x_a, wy + tabs_bottom as usize - 3), "rule is lighter than bar above it");

    // status is at the start of the bottom strip without provider/account; dump's header still carries them
    let t = &u["telemetry"];
    let status_text = t["status_text"].as_str().unwrap();
    assert!(t["shown"] == true && status_text.starts_with("idle") && !status_text.contains("claude") && !status_text.contains("Work"), "{status_text}");
    let header = u["header"].as_str().unwrap();
    assert!(header.starts_with("claude | Work | "), "{header}");

    // Scratch session has no folder: path bar says lico://home and telemetry strip has no cwd
    assert!(u["path_bar"]["text"] == "lico://home" && t["cwd_rect"].is_null() && t["cwd_text"] == "", "{} {}", u["path_bar"], t);
    let shown: Vec<&str> = u["shown_lines"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(!shown.join("\n").contains(status_text), "status text appeared in conversation lines");
}

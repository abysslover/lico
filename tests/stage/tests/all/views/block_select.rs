//! M24-P11c / M29-P10: clicking a conversation block selects it whole (without copying), a second click folds it to one pill line whose selection is still the whole reply, a third click opens
//! it again; default view begins expanded and both the `fold_answers` toolbar button and `settings.set` toggle folded <-> expanded.

use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, lines, new_session, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};

const QUESTION: &str = ">> First line of a question\n>> second line of it\n>> third line of it";
const REPLY: &str = "echo: First line of a question\nsecond line of it\nthird line of it";
const PILL: &str = "\u{25b8} echo: First line of a question  / 3 lines";

fn shown_lines(u: &Value) -> Vec<String> {
    u["shown_lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

fn open_block_session(desk: &Desk) -> (Window, Conn, String, Value) {
    let log_dir = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "blocks"}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "q1", "text": "First line of a question\nsecond line of it\nthird line of it"}));
    wait_until(|| conn.session(&sid)["activity"] == "idle" && lines(&log_dir, &sid).iter().any(|r| r == "[turn completed]"));

    let window = desk.open();
    window.send("load");
    let u0 = window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1));
    let tab_sid = u0["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
    window.click(window.tab_body(&tab_sid));
    let u = window.until(|u| u["selected"] == sid && u["shown_lines"].as_array().is_some_and(|l| l.len() >= 6));
    (window, conn, sid, u)
}

fn click_line(window: &Window, u: &Value, n: usize, mut then: impl FnMut(&Value) -> bool) -> Value {
    let line = &u["layout"]["lines"][n];
    let y = (line[0].as_f64().unwrap() + line[1].as_f64().unwrap()) / 2.0;
    window.click((u["layout"]["list_w"].as_f64().unwrap() + 300.0, y));
    window.until(|now| then(now))
}

fn tool_btn(u: &Value, id: &str) -> Value {
    u["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == id).cloned().unwrap_or_else(|| panic!("no button {id}"))
}

fn fold_setting(conn: &mut Conn) -> bool {
    conn.call(json!({"op": "status"}))["settings"].get("fold_answers").and_then(Value::as_bool).unwrap_or(false)
}

#[test]
fn a_click_selects_a_whole_block_a_second_one_folds_it_and_a_third_opens_it() {
    let desk = Desk::new();
    let (window, _conn, _sid, u) = open_block_session(&desk);
    let q_lines: Vec<String> = QUESTION.split('\n').map(str::to_string).collect();
    let r_lines: Vec<String> = REPLY.split('\n').map(str::to_string).collect();
    let lines = shown_lines(&u);
    assert!(lines[..3] == q_lines[..] && lines[3..6] == r_lines[..], "{lines:?}");
    assert_eq!(u["layout"]["lines"].as_array().unwrap().len(), lines.len(), "every line of the short conversation is on screen");
    let copied = u["copied"].as_u64().unwrap();

    // First click on the middle line of the reply selects the whole reply without copying.
    let u = click_line(&window, &u, 4, |s| s["selection"] == REPLY);
    let first_raw = u["blocks"]["sel"][0].as_u64().unwrap();
    let last_raw = u["blocks"]["sel"][1].as_u64().unwrap();
    assert!(last_raw - first_raw == 2 && u["blocks"]["folded"] == 0, "{}", u["blocks"]);
    assert!(shown_lines(&u) == lines && u["copied"].as_u64() == Some(copied));

    // Second click folds the reply to one pill line, which remains the selection (whole reply text, still not copied).
    let u = click_line(&window, &u, 4, |s| shown_lines(s)[3..] == [PILL]);
    assert_eq!(shown_lines(&u)[..3], q_lines[..]);
    assert_eq!(u["blocks"], json!({"folded": 1, "start_open": true, "sel": [first_raw, first_raw]}));
    assert!(u["selection"] == REPLY && u["copied"].as_u64() == Some(copied));

    // Clicking the folded pill opens the block again, keeping it selected whole.
    let u = click_line(&window, &u, 3, |s| shown_lines(s) == lines);
    assert!(u["selection"] == REPLY && u["blocks"] == json!({"folded": 0, "start_open": true, "sel": [first_raw, last_raw]}));

    // Clicking the person's message selects all three lines of the question, replacing the reply selection.
    let u = click_line(&window, &u, 1, |s| s["selection"] == QUESTION);
    assert!(shown_lines(&u) == lines && u["blocks"]["folded"] == 0);
}

#[test]
fn the_conversation_begins_expanded_and_the_fold_button_and_setting_toggle_folded_and_expanded() {
    let desk = Desk::new();
    let (window, mut conn, _sid, u) = open_block_session(&desk);
    let full: Vec<String> = QUESTION.split('\n').chain(REPLY.split('\n')).map(str::to_string).collect();
    assert_eq!(shown_lines(&u), full);
    assert!(u["blocks"]["start_open"] == true && !fold_setting(&mut conn));
    assert_eq!(u["settings"].get("chat_verbosity").and_then(Value::as_str).unwrap_or("chat"), "chat");

    // Toolbar fold_answers icon sits left of chat_verbosity and starts expanded (`unfold`, unlit), then toggles folded -> expanded.
    let fbtn = tool_btn(&u, "fold_answers");
    let vbtn = tool_btn(&u, "chat_verbosity");
    assert!(fbtn["icon"] == "unfold" && fbtn["active"] == false && fbtn["rect"][2].as_f64() < vbtn["rect"][0].as_f64(), "{fbtn} {vbtn}");
    window.click(centre(&fbtn["rect"]));
    let u = window.until(|now| now["blocks"]["start_open"] == false && shown_lines(now)[3..] == [PILL]);
    let fbtn_fold = tool_btn(&u, "fold_answers");
    assert!(fbtn_fold["icon"] == "fold" && fbtn_fold["active"] == true, "{fbtn_fold}");
    assert!(fold_setting(&mut conn));

    // Clicking the folded pill selects the whole answer without copying.
    let u = click_line(&window, &u, 3, |now| now["selection"] == REPLY);
    assert!(shown_lines(&u)[3..] == [PILL] && u["copied"] == 0);

    // Clicking fold_answers again returns to default expanded view.
    let fbtn_fold = tool_btn(&u, "fold_answers");
    window.click(centre(&fbtn_fold["rect"]));
    window.until(|now| now["blocks"]["start_open"] == true && shown_lines(now) == full);
    assert!(!fold_setting(&mut conn));

    // settings.set parity in both directions.
    assert_eq!(conn.ok(json!({"op": "settings.set", "fold_answers": true}))["settings"]["fold_answers"], true);
    window.until(|now| now["blocks"]["start_open"] == false && shown_lines(now)[3..] == [PILL]);
    assert!(!conn.ok(json!({"op": "settings.set", "fold_answers": false}))["settings"].get("fold_answers").and_then(Value::as_bool).unwrap_or(false));
    window.until(|now| now["blocks"]["start_open"] == true && shown_lines(now) == full);
}

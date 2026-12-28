//! Enter in the box of a session whose program is gone: it is started again with its conversation and the text is sent once (M02-P03-H2). Every refusal the host can give, a second Enter and another session
//! opened meanwhile are unit tests of the window (`gui/reconnect_tests.rs`).

use lico_stage::flows::{idle_after, says};
use lico_stage::{argv, calls, new_session, received, said_by_the_person, wait_until, Desk, Programs, Window};
use serde_json::{json, Value};

const HINT: &str = "Disconnected: Enter reconnects and sends, Ctrl+R reconnects";

fn record(window: &Window, session: &str) -> Vec<String> {
    lico_stage::lines(&window.folder.join("log"), session)
}

/// A window with a session that had one turn and was closed; it is in front. Its id and its generation.
fn closed_after_a_turn(kind: &str) -> (Window, String, i64) {
    let desk = Desk::new();
    let args = Programs::new().with(&desk.folder, kind, &[]).args(&desk.folder);
    desk.host(0, &[args, vec!["--log-dir".into(), desk.folder.join("log").into()]].concat());
    let mut conn = desk.conn();
    let (sid, generation) = new_session(&mut conn, kind, json!({}));
    says(&mut conn, &sid, generation, "first question");
    idle_after(&mut conn, &sid, 2);
    conn.ok(json!({"op": "session.close", "session": sid, "generation": generation}));
    wait_until(|| conn.session(&sid)["state"] == "disconnected");
    let window = desk.open();
    window.to_front(&sid);
    assert!(hint(&window.ui()).starts_with(HINT), "{}", window.ui()["editor"]);
    (window, sid, generation)
}

fn hint(u: &Value) -> &str {
    u["hint"].as_str().unwrap_or("")
}

fn asks_again(window: &Window) {
    window.type_text("second question");
    window.key("Return");
}

/// Every one of `wanted` is in `all` once, in this order.
fn in_order(all: &[String], wanted: &[&str]) {
    let found: Vec<&str> = all.iter().map(String::as_str).filter(|line| wanted.contains(line)).collect();
    assert_eq!(found, wanted, "{all:?}");
}

fn sends_once(kind: &str) -> Window {
    let (window, sid, generation) = closed_after_a_turn(kind);
    asks_again(&window);
    wait_until(|| record(&window, &sid).iter().any(|line| line == "echo: second question"));
    let now = window.conn().session(&sid);
    assert!(now["state"] == "running" && now["generation"].as_i64() > Some(generation), "{now}");
    let u = window.until(|u| !hint(u).starts_with("Disconnected"));
    assert!(u["editor"]["text"] == "" && u["editor"]["note"].is_null(), "{}", u["editor"]);
    in_order(&record(&window, &sid), &[">> first question", "echo: first question", "[session closed]", "[provider reconnected]", ">> second question", "echo: second question"]);
    window
}

#[test]
fn enter_starts_claude_again_and_sends_the_text_once_after_the_turn_before() {
    let window = sends_once("claude");
    assert_eq!(said_by_the_person(&window.folder), ["first question", "second question"]);
    assert_eq!(argv(&window.folder, "claude").len(), 2, "one start and one more");
}

#[test]
fn enter_starts_codex_again_and_sends_the_text_once_after_the_turn_before() {
    let window = sends_once("codex");
    let asked: Vec<Value> = calls(&window.folder, "codex", "turn/start").iter().map(|m| m["input"][0]["text"].clone()).collect();
    assert_eq!(asked, ["first question", "second question"]);
    assert_eq!(calls(&window.folder, "codex", "thread/resume").len(), 1);
}

/// The program ends as soon as it is started again, or as soon as it has read the text.
fn dies(window: &Window, kind: &str, when: &str) {
    let mut path = received(&window.folder, kind).into_os_string();
    path.push(when);
    std::fs::write(path, "").unwrap();
}

#[test]
fn a_codex_that_cannot_start_again_gives_the_text_back_with_a_sentence() {
    let (window, sid, _) = closed_after_a_turn("codex");
    dies(&window, "codex", ".die");
    asks_again(&window);
    let u = window.until(|u| u["editor"]["text"] == "second question" && u["editor"]["note"].is_string());
    assert_eq!(u["editor"]["note"], "Not sent: the session could not be reconnected: the host could not take it just now. The text is back in the box.");
    assert!(hint(&u).starts_with(HINT), "Enter tries it again: {}", u["hint"]);
    assert_eq!(window.conn().session(&sid)["state"], "disconnected");
    assert!(!record(&window, &sid).iter().any(|line| line == ">> second question"));
    let asked = calls(&window.folder, "codex", "turn/start");
    assert!(asked.len() == 1 && asked[0]["input"][0]["text"] == "first question", "{asked:?}");
}

/// Claude's start has no handshake, so the host may take the text before it knows that the program is gone.
#[test]
fn a_claude_that_ends_at_the_text_is_started_once_and_not_again_by_itself() {
    let (window, sid, _) = closed_after_a_turn("claude");
    dies(&window, "claude", ".die_at_input");
    asks_again(&window);
    let count = |line: &str| record(&window, &sid).iter().filter(|l| *l == line).count();
    wait_until(|| count(">> second question") > 0 && count("[provider disconnected]") > 0 && window.conn().session(&sid)["state"] == "disconnected");
    window.until(|u| hint(u).starts_with(HINT));
    assert!(count(">> second question") == 1 && count("echo: second question") == 0, "{:?}", record(&window, &sid));
    assert_eq!(argv(&window.folder, "claude").len(), 2, "the window did not start it a second time");
}

#[test]
fn a_claude_that_ends_before_the_text_reaches_it_loses_nothing_the_text_is_in_the_record_or_back_in_the_box() {
    let (window, sid, _) = closed_after_a_turn("claude");
    dies(&window, "claude", ".die");
    asks_again(&window);
    let taken = || record(&window, &sid).iter().filter(|line| *line == ">> second question").count();
    let u = window.until(|u| hint(u).starts_with(HINT) && window.conn().session(&sid)["generation"].as_i64() > Some(1) && (u["editor"]["note"].is_string() || taken() > 0));
    assert_eq!(u["editor"]["text"], if taken() == 0 { "second question" } else { "" }, "{:?}", u["editor"]);
    assert!(taken() < 2 && argv(&window.folder, "claude").len() == 2, "{:?}", record(&window, &sid));
}

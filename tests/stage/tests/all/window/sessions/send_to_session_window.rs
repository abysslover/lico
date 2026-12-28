//! Sending a draft to another session via Ctrl+Shift+S (picking by number) and handing over a whole conversation from the Session menu (as a file, header without a path).

use lico_stage::{centre, claude_args, lines, menus, new_session, wait_for, wait_until, Desk, Window};
use serde_json::{json, Value};

const DRAFT: &str = "please check the login test";

fn panel(w: &Window) -> Value {
    w.ui()["panel"].take()
}

fn is_hhmm(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5 && b[2] == b':' && b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[3].is_ascii_digit() && b[4].is_ascii_digit()
}

fn is_hex6(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_draft_header(r: &str) -> bool {
    let Some(rest) = r.strip_prefix(">> [from session 'api-server' (s") else { return false };
    let Some((hex, rest)) = rest.split_once(") | ") else { return false };
    let Some(time) = rest.strip_suffix(" | message | 27 B]") else { return false };
    is_hex6(hex) && is_hhmm(time)
}

fn is_convo_header(r: &str) -> bool {
    let Some(rest) = r.strip_prefix(">> [from session 'api-server' (s") else { return false };
    let Some(rest) = rest.strip_suffix(']') else { return false };
    let Some((hex, rest)) = rest.split_once(") | ") else { return false };
    let Some((time, tail)) = rest.split_once(" | conversation | ") else { return false };
    let Some((bytes, rest_lines)) = tail.split_once(" B, ") else { return false };
    let lines_num = rest_lines.strip_suffix(" lines").or_else(|| rest_lines.strip_suffix(" line"));
    is_hex6(hex)
        && is_hhmm(time)
        && !bytes.is_empty()
        && bytes.bytes().all(|b| b.is_ascii_digit())
        && lines_num.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn provider_session_of(state_dir: &std::path::Path, sid: &str) -> Option<String> {
    let text = std::fs::read_to_string(state_dir.join("registry/sessions.json")).ok()?;
    let val: Value = serde_json::from_str(&text).ok()?;
    val["sessions"].as_array()?.iter().find(|e| e["session"] == sid)?["provider_session"].as_str().map(str::to_string)
}

#[test]
fn a_draft_goes_by_the_chord_to_the_session_picked_by_its_number_and_the_receiver_history_shows_the_hosts_header() {
    let desk = Desk::new();
    let log = desk.folder.join("log");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let (api, _) = new_session(&mut conn, "claude", json!({"name": "api-server"}));
    let (docs, _) = new_session(&mut conn, "claude", json!({"name": "docs"}));
    let (notes, _) = new_session(&mut conn, "claude", json!({"name": "notes"}));

    let w = desk.open();
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 3));
    w.click(w.tab_body(&api));
    assert_eq!(w.ui()["selected"], api);
    w.type_text(DRAFT);

    // Session menu shows the entry and its chord; Escape closes menu, then Ctrl+Shift+S opens the panel
    w.click_menu_title(menus::SESSION);
    let entry = w.menu_reveal(menus::SESSION, &|label| label.contains("Send to session")).expect("Send to session entry");
    assert!(entry["enabled"] == true && entry["key"] == "Ctrl+Shift+S", "{entry}");
    w.key("Escape");
    assert!(w.ui()["menu"]["open"].is_null() && panel(&w).is_null());

    w.key("ctrl+shift+s");
    let asked = panel(&w);
    assert_eq!(asked["title"], "Send to session", "{asked}");
    let body: Vec<String> = asked["body"].as_array().unwrap().iter().filter_map(|l| l.as_str().map(str::to_string)).collect();
    let docs_line = body.iter().find(|l| l.contains("docs")).unwrap();
    let digit = docs_line
        .split_once("[ ] ")
        .and_then(|(_, rest)| rest.chars().next())
        .filter(char::is_ascii_digit)
        .unwrap_or_else(|| panic!("no unchecked digit for docs in {body:?}"));
    assert!(body.iter().any(|l| l.contains("Draft text") && l.contains("(27 B)")), "{body:?}");

    // Return with no receiver selected stays open and prompts
    w.key("Return");
    let p = panel(&w);
    assert_eq!(p["title"], "Send to session");
    assert!(p["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("Pick the session"))), "{p}");

    let digit_str = digit.to_string();
    w.key(&digit_str);
    let docs_line = panel(&w)["body"].as_array().unwrap().iter().filter_map(Value::as_str).find(|l| l.contains("docs")).unwrap().to_string();
    assert!(docs_line.contains("[x]"), "{docs_line}");

    w.key("Return");
    let state = w.ui();
    assert!(state["panel"].is_null() && state["input"] == "" && state["header"].as_str().unwrap().contains("Sent to 'docs' (inline, 27 B)"), "{state}");
    wait_until(|| lines(&log, &docs).iter().any(|r| is_draft_header(r)));
    let shown: Vec<String> = lines(&log, &docs).into_iter().filter(|r| r.starts_with(">> ")).collect();
    assert!(shown.iter().any(|r| is_draft_header(r)) && shown.iter().any(|r| r == &format!(">> {DRAFT}")), "{shown:?}");
    assert!(!lines(&log, &api).iter().any(|r| r.starts_with(">> ")));
    assert!(!lines(&log, &notes).iter().any(|r| r.starts_with(">> ")));
}

#[test]
fn the_whole_conversation_is_handed_over_from_the_session_menu_and_the_receiver_gets_a_file_the_header_names_without_a_path() {
    let desk = Desk::new();
    let log = desk.folder.join("log");
    let provider_home = desk.folder.join("claude_home");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log.clone().into()]);
    desk.set("CLAUDE_CONFIG_DIR", &provider_home);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let (api, generation) = new_session(&mut conn, "claude", json!({"name": "api-server"}));
    let (docs, _) = new_session(&mut conn, "claude", json!({"name": "docs"}));
    conn.ok(json!({"op": "input", "session": api, "generation": generation, "request_id": "first", "text": "hi"}));
    wait_until(|| lines(&log, &api).iter().any(|r| r == "[turn completed]"));
    let provider_id = wait_for(|| provider_session_of(&desk.state(), &api));

    let record_dir = provider_home.join("projects/-work-proj");
    std::fs::create_dir_all(&record_dir).unwrap();
    let record_lines = [
        json!({"type": "user", "version": "2.1.310", "timestamp": "2026-10-27T04:12:03.000Z", "message": {"role": "user", "content": "how many files?"}}),
        json!({"type": "assistant", "version": "2.1.310", "timestamp": "2026-10-27T04:12:09.000Z", "message": {"role": "assistant", "content": [{"type": "text", "text": "Twelve."}]}}),
    ];
    let text: String = record_lines.iter().map(|m| format!("{m}\n")).collect();
    std::fs::write(record_dir.join(format!("{provider_id}.jsonl")), text).unwrap();

    let w = desk.open();
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 2));
    w.click(w.tab_body(&api));
    assert_eq!(w.ui()["selected"], api);

    w.click_menu_title(menus::SESSION);
    let entry = w.menu_reveal(menus::SESSION, &|label| label.contains("Hand over conversation")).expect("Hand over conversation entry");
    assert_eq!(entry["enabled"], true, "{entry}");
    w.click(centre(&entry["rect"]));

    let asked = panel(&w);
    assert_eq!(asked["title"], "Send to session", "{asked}");
    let body: Vec<String> = asked["body"].as_array().unwrap().iter().filter_map(|l| l.as_str().map(str::to_string)).collect();
    assert!(body.iter().any(|l| l.contains("[x] C  Whole conversation")), "{body:?}");
    assert!(body.iter().any(|l| l.contains("as a file. The host reads the program's record")) && body.iter().any(|l| l.contains("Careful")), "{body:?}");
    assert!(body.iter().any(|l| l.contains("[x]") && l.contains("docs")), "{body:?}");
    let go = body.iter().find(|l| l.starts_with("Enter  ")).unwrap();
    assert_eq!(go, "Enter  Hand over to 'docs'");

    w.key("Return");
    let state = w.ui();
    assert!(state["panel"].is_null() && state["header"].as_str().unwrap().contains("Handed over the conversation to 'docs' (as a file,"), "{state}");
    let shown = wait_for(|| {
        let found: Vec<String> = lines(&log, &docs).into_iter().filter(|r| is_convo_header(r)).collect();
        (!found.is_empty()).then_some(found)
    });
    assert!(!shown[0].contains('/') && !shown[0].contains("handoff"), "{shown:?}");
    let api_sent: Vec<String> = lines(&log, &api).into_iter().filter(|r| r.starts_with(">> ")).collect();
    assert_eq!(api_sent, [">> hi"]);
}

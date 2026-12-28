//! Approval cards in the window: V reads the full text page by page, Y/Shift+S/N answer after the 800 ms dwell (keys/clicks before the dwell are typing or ignored;
//! hiding behind a panel resets the dwell; buttons visibly brighten when awake), create cards omit Shift+S, and card text never runs under Allow/Deny buttons.

use lico_stage::http::ToolDoor;
use lico_stage::{centre, claude_args, lines, new_session, wait_for, wait_until, Desk, Window, LIGHT};
use serde_json::{json, Value};
use std::path::Path;

const PAGE: usize = 16 * 1024;

fn rect4(v: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| v[i].as_f64().unwrap_or_else(|| panic!("bad rect: {v}")))
}

fn ask(state: &Path, caller: &str, to: &str, text: &str) -> Value {
    let res = ToolDoor::of(state, caller).tool("send", json!({"to": to, "text": text}));
    serde_json::from_str(res["content"][0]["text"].as_str().unwrap()).unwrap()
}

fn ask_create(state: &Path, caller: &str, prompt: &str, name: &str) -> Value {
    let res = ToolDoor::of(state, caller).tool("create", json!({"prompt": prompt, "name": name}));
    serde_json::from_str(res["content"][0]["text"].as_str().unwrap()).unwrap()
}

fn ready(w: &Window) -> Value {
    wait_for(|| {
        let u = w.ui();
        (u["card_ready"] == true).then_some(u)
    })
}

fn panel(w: &Window) -> Value {
    w.ui()["panel"].take()
}

fn clock(w: &Window, cmd: &str) {
    w.send(&format!("clock {cmd}"));
}

fn fill_of(w: &Window, name: &str) -> u8 {
    let b = rect4(&w.ui()["layout"][name]);
    w.shot().gray(b[0] as usize + 2, ((b[1] + b[3]) / 2.0) as usize)
}

fn steady_fill(w: &Window, name: &str) -> u8 {
    let mut prev = fill_of(w, name);
    wait_for(|| {
        let cur = fill_of(w, name);
        let ok = cur == prev;
        prev = cur;
        ok.then_some(cur)
    })
}

fn lit(w: &Window) -> [usize; 2] {
    let layout = w.ui()["layout"].clone();
    let shot = w.shot();
    ["allow", "deny"].map(|name| {
        let r = rect4(&layout[name]);
        shot.bright((r[0] as usize, r[1] as usize, r[2] as usize, r[3] as usize), LIGHT)
    })
}

fn is_hhmm(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5 && b[2] == b':' && b[0].is_ascii_digit() && b[1].is_ascii_digit() && b[3].is_ascii_digit() && b[4].is_ascii_digit()
}

fn is_send_header(r: &str) -> bool {
    let Some(rest) = r.strip_prefix(">> [from session 'writer' (s") else { return false };
    let Some(rest) = rest.strip_suffix(']') else { return false };
    let Some((hex, rest)) = rest.split_once(") | ") else { return false };
    if hex.len() != 6 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return false;
    }
    let Some((time, tail)) = rest.split_once(" | message | ") else { return false };
    is_hhmm(time) && !tail.is_empty() && !tail.contains(']')
}

fn is_lico_approval(r: &str) -> bool {
    let Some(rest) = r.strip_prefix(">> [from lico | ") else { return false };
    let Some(rest) = rest.strip_suffix(']') else { return false };
    let Some((time, num)) = rest.split_once(" | approval ") else { return false };
    is_hhmm(time) && !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit())
}

#[test]
fn the_text_behind_a_card_is_read_page_by_page_in_the_window_and_y_s_and_n_answer_it_for_that_card() {
    let desk = Desk::new();
    let log = desk.folder.join("log");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "agent_talk": false}));
    let (writer, _) = new_session(&mut conn, "claude", json!({"name": "writer"}));
    let (docs, _) = new_session(&mut conn, "claude", json!({"name": "docs"}));
    let (notes, _) = new_session(&mut conn, "claude", json!({"name": "notes"}));
    let (extra, _) = new_session(&mut conn, "claude", json!({"name": "extra"}));

    let text: String = (0..1000).map(|i| format!("row {i:04} {}\n", "x".repeat(30))).collect();
    let w = desk.open();
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 4));
    w.click(w.tab_body(&writer));
    assert_eq!(w.ui()["selected"], writer);

    let pending = ask(&desk.state(), &writer, &docs, &text);
    assert_eq!(pending["status"], "pending", "{pending}");
    let number = pending["approval_id"].as_i64().unwrap();
    let state = w.until(|u| u["approval_bar"].is_string());
    assert!(state["approval_bar"].as_str().unwrap().starts_with(&format!("approval {number}: send to 'docs'")), "{state}");
    w.point((700.0, 400.0));
    let state = w.until(|u| u["hint"].as_str().is_some_and(|h| h.starts_with("Y allow")));
    assert!(state["hint"].as_str().unwrap().starts_with("Y allow  N deny  Shift+S allow for the session  V read it all"), "{state}");

    ready(&w);
    w.key("v");
    let shown = panel(&w);
    assert_eq!(shown["title"], format!("Request {number}"));
    assert_eq!(shown["body"][1], format!("bytes 0 to {PAGE} of {} (page 1 of 3)", text.len()));
    assert!(shown["body"][3].as_str().unwrap().contains("row 0000") && shown["body"][4].as_str().unwrap().contains("row 0001"), "{shown}");
    w.key("Next");
    assert!(panel(&w)["body"][3].as_str().unwrap().contains("row 0014"));
    w.key("End");
    let last = panel(&w);
    let last_body: String = last["body"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
    assert_eq!(last["body"][1], format!("bytes {} to {} of {} (page 3 of 3)", 2 * PAGE, text.len(), text.len()));
    assert!(last_body.contains("row 0999"), "{last}");
    w.key("Home");
    let first = panel(&w);
    assert!(first["body"][1].as_str().unwrap().starts_with("bytes 0 to ") && first["body"][3].as_str().unwrap().contains("row 0000"));
    w.key("Escape");
    assert!(panel(&w).is_null() && w.ui()["approval_bar"].is_string(), "leaving the view leaves the request asked");

    ready(&w);
    w.key("v");
    w.key("y");
    let state = w.ui();
    assert!(state["panel"].is_null() && state["approval_bar"].is_null() && state["header"].as_str().unwrap().contains("Allowed for the session: the text was sent"), "{state}");
    wait_until(|| lines(&log, &docs).iter().any(|r| is_send_header(r)));
    let doc_lines = lines(&log, &docs);
    let hdr = doc_lines.iter().find(|r| is_send_header(r)).unwrap();
    assert!(hdr.ends_with("| message | 39.1 KiB, 1000 lines]") && doc_lines.iter().any(|r| r == &format!(">>   row 0000 {}", "x".repeat(30))), "{doc_lines:?}");
    wait_until(|| lines(&log, &docs).iter().any(|r| r == "[turn completed]"));
    assert_eq!(ask(&desk.state(), &writer, &docs, "the second"), json!({"sent": true, "to": docs, "delivery": "inline", "size": 10, "receiver": "idle"}));
    wait_until(|| lines(&log, &docs).iter().any(|r| r == ">> the second"));
    assert!(w.ui()["approval_bar"].is_null());

    // Shift+S on a fresh receiver grants session permission; small s is typing
    ask(&desk.state(), &writer, &extra, "the third");
    w.until(|u| u["approval_bar"].is_string());
    ready(&w);
    w.key("s");
    assert!(w.ui()["input"] == "s" && w.ui()["approval_bar"].is_string(), "a small s is typing");
    w.key("BackSpace");
    w.key("shift+s");
    let state = w.ui();
    assert!(state["header"].as_str().unwrap().contains("Allowed for the session") && state["approval_bar"].is_null(), "{state}");
    wait_until(|| lines(&log, &extra).iter().any(|r| r == ">> the third"));
    wait_until(|| lines(&log, &extra).iter().any(|r| r == "[turn completed]"));
    assert_eq!(ask(&desk.state(), &writer, &extra, "the third-b"), json!({"sent": true, "to": extra, "delivery": "inline", "size": 11, "receiver": "idle"}));
    wait_until(|| lines(&log, &extra).iter().any(|r| r == ">> the third-b"));
    assert!(w.ui()["approval_bar"].is_null());

    // N declines for another receiver: nothing is sent
    ask(&desk.state(), &writer, &notes, "the fourth");
    w.until(|u| u["approval_bar"].is_string());
    ready(&w);
    w.key("n");
    let state = w.ui();
    assert!(state["header"].as_str().unwrap().contains("Declined: nothing was sent.") && state["approval_bar"].is_null(), "{state}");
    wait_until(|| {
        let all = lines(&log, &writer);
        all.iter().any(|r| is_lico_approval(r)) && all.iter().filter(|r| r.starts_with(">> [from lico | ")).count() == 3
    });
    assert!(!lines(&log, &notes).iter().any(|r| r == ">> the fourth"), "denied sends nothing");

    // Control/hidden characters are stripped by host before card
    let dirty = "\x1b[31mred\x1b[0m\u{202e}evil\u{200b}\r\nsecond\u{e0041} line";
    let number = ask(&desk.state(), &writer, &notes, dirty)["approval_id"].as_i64().unwrap();
    let state = w.until(|u| u["approval_bar"].is_string());
    let bar = state["approval_bar"].as_str().unwrap();
    assert!(bar.starts_with(&format!("approval {number}: send to 'notes'")) && bar.contains("19 B, 2 lines | 12 hidden characters removed | \"redevil\""), "{bar}");
    ready(&w);
    w.key("v");
    let shown_text: String = panel(&w)["body"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
    assert!(shown_text.contains("\nredevil\nsecond line\n") && !shown_text.contains("[31m") && !shown_text.contains('\x1b'), "{shown_text}");
    w.key("s");
    assert!(!panel(&w).is_null() && w.ui()["approval_bar"].is_string() && !lines(&log, &notes).iter().any(|r| r == ">> second line"));
    w.key("y");
    wait_until(|| lines(&log, &notes).iter().any(|r| r == ">> second line"));
    let note_lines = lines(&log, &notes);
    assert!(note_lines.iter().any(|r| r == ">> redevil"), "{note_lines:?}");
    assert!(!note_lines.iter().any(|r| r.chars().any(|c| matches!(c, '\x1b' | '\u{202e}' | '\u{200b}' | '\r'))), "{note_lines:?}");

    // create card: same keys except no S, and Y creates one session
    let number = ask_create(&desk.state(), &writer, "write the notes down", "scribe")["approval_id"].as_i64().unwrap();
    let state = w.until(|u| u["approval_bar"].is_string());
    let bar = state["approval_bar"].as_str().unwrap();
    assert!(bar.starts_with(&format!("approval {number}: create session 'scribe' ")) && bar.contains("mode: auto (bypass)"), "{bar}");
    let state = w.until(|u| u["hint"].as_str().is_some_and(|h| h.starts_with("Y allow")));
    let hint = state["hint"].as_str().unwrap();
    assert!(hint.starts_with("Y allow  N deny  V read it all") && !hint.contains("S allow"), "{hint}");
    assert_eq!(w.ui()["rows"].as_array().unwrap().len(), 4);
    ready(&w);
    w.key("y");
    assert!(w.ui()["header"].as_str().unwrap().contains("Allowed: the session was made and is working on its first prompt."));
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 5));
    let scribe = conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().find(|r| r["name"] == "scribe - made by writer").unwrap()["session"].as_str().unwrap().to_string();

    // Shift+S inside V view grants session allowance; small s does nothing
    ask(&desk.state(), &writer, &scribe, "the fifth");
    w.until(|u| u["approval_bar"].is_string());
    ready(&w);
    w.key("v");
    assert!(!panel(&w).is_null());
    w.key("s");
    assert!(!panel(&w).is_null() && w.ui()["approval_bar"].is_string() && !lines(&log, &scribe).iter().any(|r| r == ">> the fifth"));
    w.key("shift+s");
    let state = w.ui();
    assert!(state["header"].as_str().unwrap().contains("Allowed for the session") && state["approval_bar"].is_null(), "{state}");
    wait_until(|| lines(&log, &scribe).iter().any(|r| r == ">> the fifth"));
}

#[test]
fn a_key_typed_while_a_card_comes_up_is_typing_and_a_key_after_the_dwell_is_the_answer() {
    let desk = Desk::new();
    let log = desk.folder.join("log");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "agent_talk": false}));
    let (writer, _) = new_session(&mut conn, "claude", json!({"name": "writer"}));
    let (docs, _) = new_session(&mut conn, "claude", json!({"name": "docs"}));
    let (notes, _) = new_session(&mut conn, "claude", json!({"name": "notes"}));

    let w = desk.open();
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 3));
    w.click(w.tab_body(&writer));
    assert_eq!(w.ui()["selected"], writer);

    clock(&w, "freeze");
    assert_eq!(ask(&desk.state(), &writer, &docs, "the first")["status"], "pending");
    w.until(|u| u["approval_bar"].is_string() && u["card_seen"] == true);
    assert_eq!(w.ui()["card_ready"], false);
    assert_eq!(w.ui()["layout"]["dim"], true);
    let allow_pt = centre(&w.ui()["layout"]["allow"]);
    w.click(allow_pt);
    assert!(w.ui()["approval_bar"].is_string() && w.ui()["card_ready"] == false);

    w.key("y");
    let state = w.ui();
    assert!(state["input"] == "y" && state["approval_bar"].is_string() && state["card_ready"] == false, "{state}");
    w.key("BackSpace");
    clock(&w, "advance 799");
    w.key("n");
    let state = w.ui();
    assert!(state["input"] == "n" && state["approval_bar"].is_string() && state["card_ready"] == false, "{state}");
    w.key("BackSpace");
    clock(&w, "advance 1");
    w.until(|u| u["card_ready"] == true && u["input"] == "");
    w.key("y");
    let state = w.ui();
    assert!(state["approval_bar"].is_null() && state["header"].as_str().unwrap().contains("Allowed for the session: the text was sent"), "{state}");
    wait_until(|| lines(&log, &docs).iter().any(|r| r == ">> the first"));

    // panel over card hides it and resets dwell
    assert_eq!(ask(&desk.state(), &writer, &notes, "the second")["status"], "pending");
    w.until(|u| u["approval_bar"].is_string() && u["card_seen"] == true);
    clock(&w, "advance 800");
    assert_eq!(w.ui()["card_ready"], true);
    w.key("ctrl+a");
    assert!(!panel(&w).is_null());
    w.until(|u| u["card_seen"] == false);
    w.key("Escape");
    w.until(|u| u["panel"].is_null() && u["card_seen"] == true);
    assert_eq!(w.ui()["card_ready"], false);
    clock(&w, "advance 799");
    assert_eq!(w.ui()["card_ready"], false);
    clock(&w, "advance 1");
    w.until(|u| u["card_ready"] == true);
    w.key("n");
    assert!(w.ui()["header"].as_str().unwrap().contains("Declined: nothing was sent."));

    // buttons visibly brighten when dwell ends, and click answers once awake
    assert_eq!(ask(&desk.state(), &writer, &notes, "the third")["status"], "pending");
    w.until(|u| u["approval_bar"].is_string() && u["card_seen"] == true);
    clock(&w, "advance 799");
    w.until(|u| u["layout"]["dim"] == true);
    let dimmed = steady_fill(&w, "allow");
    let deny_pt = centre(&w.ui()["layout"]["deny"]);
    w.click(deny_pt);
    assert!(w.ui()["approval_bar"].is_string() && w.ui()["card_ready"] == false);
    clock(&w, "advance 1");
    w.until(|u| u["card_ready"] == true && u["layout"]["dim"] == false);
    wait_until(|| fill_of(&w, "allow") >= dimmed.saturating_add(20));
    let allow_pt = centre(&w.ui()["layout"]["allow"]);
    w.click(allow_pt);
    w.until(|u| u["approval_bar"].is_null() && u["header"].as_str().unwrap().contains("Allowed for the session: the text was sent"));
    wait_until(|| lines(&log, &notes).iter().any(|r| r == ">> the third"));
    wait_until(|| lines(&log, &notes).iter().any(|r| r == "[turn completed]"));
    assert_eq!(ask(&desk.state(), &writer, &notes, "the fourth-kept"), json!({"sent": true, "to": notes, "delivery": "inline", "size": 15, "receiver": "idle"}));
}

#[test]
fn the_text_of_a_card_never_runs_under_the_allow_and_deny_buttons_whatever_its_length() {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));

    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "agent_talk": false}));
    let (writer, generation) = new_session(&mut conn, "claude", json!({"name": "writer"}));
    let (docs, _) = new_session(&mut conn, "claude", json!({"name": "docs"}));

    let w = desk.open();
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 2));
    w.click(w.tab_body(&writer));
    assert_eq!(w.ui()["selected"], writer);
    w.point((700.0, 400.0));

    let shown = |conn: &mut lico_stage::Conn, call: Value| -> ([usize; 2], usize) {
        assert_eq!(call["status"], "pending", "{call}");
        w.until(|u| u["approval_bar"].is_string());
        let found = lit(&w);
        let length = w.ui()["approval_bar"].as_str().unwrap().chars().count();
        conn.ok(json!({"op": "approval.answer", "session": writer, "generation": generation, "approval_id": call["approval_id"], "answer": "deny"}));
        w.until(|u| u["approval_bar"].is_null());
        (found, length)
    };

    let (labels, _) = shown(&mut conn, ask(&desk.state(), &writer, &docs, "x"));
    assert!(labels[0] > 0 && labels[1] > 0 && labels[0] != labels[1], "{labels:?}");
    let mut lengths = Vec::new();
    for size in [20, 40, 60, 80, 100, 120] {
        let (found, length) = shown(&mut conn, ask(&desk.state(), &writer, &docs, &"y".repeat(size)));
        lengths.push(length);
        assert_eq!(found, labels, "size={size} length={length}");
    }
    let (found, length) = shown(&mut conn, ask_create(&desk.state(), &writer, "write the release notes", "release-notes"));
    assert!(length > 180 && found == labels, "length={length} found={found:?} labels={labels:?}");
    assert!(lengths.iter().max().unwrap() - lengths.iter().min().unwrap() > 90, "{lengths:?}");
}

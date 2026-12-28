//! `Continue in...` and `Send again` of the Session menu and `Reset session...` of the chat menu in the real window: continuing in Codex, agy, or a local LLM.

use lico_stage::model_server::{processes_at, ModelServer, Process, Socket};
use lico_stage::{calls, centre, flows, lines, menus, new_session, wait_for, wait_upto, Conn, Desk, Window};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

fn shot(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_M25_SCREENS").filter(|v| !v.is_empty()).map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        w.shot().png(&dir.join(name));
    }
}

fn says(w: &Window) -> Option<String> {
    w.ui()["continue"]["says"].as_str().map(str::to_string)
}

fn start_with_writer(reads: &str, extra: &[OsString]) -> (Desk, Window, Conn, String) {
    let desk = Desk::new();
    let folder = desk.folder.folder("work");
    let mut args = flows::three_programs(&desk.folder, reads);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    args.extend(extra.iter().cloned());
    desk.host(0, &args);

    let mut conn = desk.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"cwd": folder, "name": "writer"}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "r-first", "text": "fix the build"}));
    let w = desk.open();
    (desk, w, conn, sid)
}

fn open_continue(w: &Window, sid: &str) -> Value {
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 1));
    w.click(w.tab_body(sid));
    w.until(|u| u["screen"].as_array().is_some_and(|rows| rows.iter().any(|l| l.as_str().is_some_and(|s| s.contains("echo: fix the build")))));
    w.click_menu_title(menus::SESSION);
    let line = w.menu_reveal(menus::SESSION, &|label| label == "Continue in...").expect("Continue in... entry");
    assert!(line.get("reason") == Some(&Value::Null), "{line}");
    w.click(centre(&line["rect"]));
    wait_for(|| {
        let screen = w.ui()["continue"]["screen"].clone();
        let tiles = screen["tiles"].as_array()?;
        (!tiles.is_empty() && tiles.iter().all(|t| t["rect"].is_array())).then_some(screen)
    })
}

fn menu_reveal_line(w: &Window, label: &str) -> Value {
    w.click_menu_title(menus::SESSION);
    let line = w.menu_reveal(menus::SESSION, &|text| text == label).expect("menu entry");
    w.key("Escape");
    w.until(|u| u["menu"]["open"].is_null());
    line
}

fn chat_point(w: &Window) -> (f64, f64) {
    let u = w.ui();
    (u["layout"]["list_w"].as_f64().unwrap() + 300.0, u["layout"]["chat_top"].as_f64().unwrap() + 150.0)
}

fn open_reset(w: &Window, sid: &str) -> Value {
    w.until(|u| {
        u["selected"] == sid
            && u["panel"].is_null()
            && u["screen"].as_array().is_some_and(|rows| rows.iter().any(|l| l.as_str().is_some_and(|s| !s.trim().is_empty())))
    });
    w.clicks(chat_point(w), 3, 1);
    let menu = wait_for(|| {
        let m = w.ui()["chatmenu"].clone();
        let r = m["rect"].as_array()?;
        (m["open"] == true && r[2].as_f64().unwrap_or(0.0) > r[0].as_f64().unwrap_or(0.0)).then_some(m)
    });
    let items = menu["items"].as_array().unwrap();
    let last = items.last().unwrap();
    assert_eq!(last["label"], "Reset session...", "{menu}");
    w.click(centre(&last["rect"]));
    wait_for(|| {
        let p = w.ui()["panel"].clone();
        (p["title"] == "Reset session" && p["body"].as_array().is_some_and(|b| !b.is_empty())).then_some(p)
    })
}

#[test]
fn the_session_menu_continues_the_conversation_in_another_program_and_the_strip_goes_from_reading_to_continued() {
    let (_desk, w, _conn, sid) = start_with_writer("yes", &[]);
    let shown = open_continue(&w, &sid);
    assert!(w.ui()["panel"]["title"] == "Continue in" && shown["from"] == sid, "{shown}");
    let tiles = shown["tiles"].as_array().unwrap();
    let providers: Vec<&str> = tiles.iter().filter_map(|t| t["provider"].as_str()).collect();
    assert_eq!(providers, ["agy", "codex"], "the other two, in the order of the New session pictures");
    let sides: BTreeSet<i64> = tiles.iter().map(|t| (t["rect"][2].as_f64().unwrap() - t["rect"][0].as_f64().unwrap()).round() as i64).collect();
    assert!(sides.len() == 1 && *sides.iter().next().unwrap() >= 40, "pictures of one size: {tiles:?}");
    assert!(tiles[0]["focus"] == true && tiles[1]["focus"] == false, "{tiles:?}");
    shot(&w, "continue_1_screen.png");

    // a key with Control is not this screen's, and 3 is no picture: nothing is asked
    w.keys(&["ctrl+Return", "3"]);
    let cont = w.ui()["continue"].clone();
    assert!(cont["made"] == json!([]) && !cont["screen"].is_null(), "{cont}");

    // the arrows stop at the last picture, Codex, and Enter continues there
    w.keys(&["Right", "Right", "Return"]);
    let c = wait_for(|| {
        let c = w.ui()["continue"].clone();
        c["made"].as_array().is_some_and(|m| !m.is_empty()).then_some(c)
    });
    let made0 = &c["made"][0];
    let new = made0["new"].as_str().unwrap().to_string();
    assert!(made0["from"] == sid && made0["kind"] == "codex" && new != sid, "{c}");
    w.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|r| r.len() == 2));
    let row = w.ui()["rows"].as_array().unwrap().iter().find(|r| r["session"] == new).unwrap().clone();
    assert!(row["provider"] == "codex" && row["display_name"] == "writer", "{row}");
    assert!(matches!(says(&w).as_deref(), Some("Reading..." | "Continued")), "says={:?}", says(&w));
    wait_upto(Duration::from_secs(30), || (says(&w).as_deref() == Some("Continued")).then_some(()));
    shot(&w, "continue_2_continued.png");
    assert_eq!(w.ui()["continue"]["made"][0]["verdict"], "yes");
    let line = menu_reveal_line(&w, "Send again");
    assert_eq!(line["reason"], "only a continuation that was not read can be sent again", "{line}");
}

#[test]
fn a_program_that_did_not_open_the_file_is_not_read_and_send_again_sends_the_same_to_the_same_session() {
    let (desk, w, _conn, sid) = start_with_writer("no", &[]);
    open_continue(&w, &sid);
    w.key("Return"); // the first picture, agy
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 2));
    wait_upto(Duration::from_secs(30), || (says(&w).as_deref() == Some("Not read")).then_some(()));
    shot(&w, "continue_3_not_read.png");

    let new = w.ui()["continue"]["made"][0]["new"].as_str().unwrap().to_string();
    let told = || calls(&desk.folder, "agy", "session/prompt");
    let verdicts = || lines(&desk.folder.join("logs"), &new).iter().filter(|line| *line == "[continued no]").count();
    assert_eq!((told().len(), verdicts()), (1, 1));
    w.click_menu_title(menus::SESSION);
    let line = w.menu_reveal(menus::SESSION, &|label| label == "Send again").expect("Send again entry");
    assert!(line.get("reason") == Some(&Value::Null), "{line}");
    w.click(centre(&line["rect"]));
    wait_for(|| {
        let u = w.ui();
        let ok_len = u["continue"]["made"].as_array().is_some_and(|m| m.len() == 1);
        let ok_says = matches!(u["continue"]["says"].as_str(), Some("Reading..." | "Not read"));
        (ok_len && ok_says).then_some(())
    });
    // the words are the same as before: that it was sent again is seen in what the program was told and in what the host wrote of it
    wait_upto(Duration::from_secs(30), || (told().len() == 2 && verdicts() == 2).then_some(()));
    let told = told();
    let continues = |call: &Value| call["prompt"].as_array().unwrap().iter().any(|part| part["text"].as_str().is_some_and(|text| text.starts_with("This is a continuation of ")));
    assert!(told[0]["sessionId"] == told[1]["sessionId"] && told.iter().all(continues), "{told:?}");
    wait_upto(Duration::from_secs(30), || (says(&w).as_deref() == Some("Not read")).then_some(()));
    assert_eq!(w.ui()["rows"].as_array().unwrap().len(), 2, "no third session was made");
    assert_eq!(w.ui()["continue"]["made"][0]["new"], new);
}

#[test]
fn one_line_of_the_chats_menu_opens_one_dialog_where_the_session_goes_on_in_another_program_or_a_local_model() {
    let server = ModelServer::chats(&["tiny-llama"], "it is taken over");
    let desk = Desk::new();
    let fake_proc = desk.folder.join("fake_proc");
    processes_at(&fake_proc, &[Socket::listens("127.0.0.1", server.port, 10)], &[Process { pid: 7, name: "server-process", sockets: vec![10], readable: true }]);
    let work = desk.folder.folder("work");
    let mut args = flows::three_programs(&desk.folder, "yes");
    args.extend(["--llm-proc-root".into(), fake_proc.into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"cwd": work, "name": "writer"}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "r-first", "text": "fix the build"}));
    let w = desk.open();

    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 1));
    w.click(w.tab_body(&sid));
    w.until(|u| u["screen"].as_array().is_some_and(|rows| rows.iter().any(|l| l.as_str().is_some_and(|s| s.contains("echo: fix the build")))));

    let reset = open_reset(&w, &sid);
    let offered: Vec<&str> = reset["body"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|line| line.len() >= 5 && &line[..2] == "  " && !line[2..3].trim().is_empty() && &line[3..5] == "  ")
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert_eq!(offered, ["C", "E", "1", "2", "3", "X", "N"], "{reset}");
    shot(&w, "reset_1_dialog.png");

    // 1 -> Codex
    w.key("1");
    let moved = wait_upto(Duration::from_secs(40), || {
        let s = w.ui()["selected"].as_str()?.to_string();
        (!s.is_empty() && s != sid).then_some(s)
    });
    let state: HashMap<String, Value> = conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().map(|s| (s["session"].as_str().unwrap().to_string(), s.clone())).collect();
    assert!(state[&moved]["provider"] == "codex" && state[&moved]["name"] == "writer" && state[&sid]["state"] == "disconnected", "{state:?}");
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1 && t[0]["session"] == moved));
    wait_upto(Duration::from_secs(30), || {
        w.ui()["screen"].as_array()?.iter().any(|l| l.as_str().is_some_and(|s| s.contains("until now") || s.contains("new context"))).then_some(())
    });
    shot(&w, "reset_2_in_codex.png");

    // 3 -> a local LLM
    open_reset(&w, &moved);
    w.key("3");
    let form = wait_for(|| {
        let p = w.ui()["panel"].clone();
        let f = p.get("form")?;
        (f["scanned"] == true && f["servers"].as_array().is_some_and(|s| !s.is_empty())).then_some(p)
    });
    assert!(form["title"].as_str().unwrap_or("").starts_with("Continue in a local LLM"), "{form}");
    shot(&w, "reset_3_local.png");
    w.key("Return");
    w.until(|u| u["panel"]["form"]["focus"] == "Start");
    shot(&w, "reset_4_local_model.png");
    w.key("Return");
    let local = wait_upto(Duration::from_secs(40), || {
        let s = w.ui()["selected"].as_str()?.to_string();
        (!s.is_empty() && s != moved && s != sid).then_some(s)
    });
    let state: HashMap<String, Value> = conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().map(|s| (s["session"].as_str().unwrap().to_string(), s.clone())).collect();
    assert!(state[&local]["provider"] == "local" && state[&local]["name"] == "writer" && state[&moved]["state"] == "disconnected", "{state:?}");
    wait_upto(Duration::from_secs(30), || {
        w.ui()["screen"].as_array()?.iter().any(|l| l.as_str().is_some_and(|s| s.contains("it is taken over"))).then_some(())
    });
}

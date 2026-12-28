//! The permission mode of a session: `auto` skips what the program would ask, `default` puts it to the person, and what always needs a person does so in both.

use lico_stage::accounts::{account, accounts};
use lico_stage::flows::says;
use lico_stage::{argv, calls, centre, claude_args, decided, host, http, lines, new_session, sent, texts_of, wait_for, wait_until, Conn, Desk, Folder, Host, Programs, Start, Window};
use serde_json::{json, Value};
use std::time::Duration;

fn claude_host(folder: &Folder) -> Host {
    host(folder, Start::default().args(claude_args(folder)))
}

fn codex_host(folder: &Folder) -> Host {
    host(folder, Start::default().args(Programs::new().with(folder, "codex", &[]).args(folder)))
}

fn waiting(conn: &mut Conn, session: &str) -> Vec<Value> {
    conn.session(session)["approvals"].as_array().cloned().unwrap_or_default()
}

fn after<'a>(argv: &'a [String], name: &str) -> &'a str {
    &argv[argv.iter().position(|a| a == name).unwrap_or_else(|| panic!("no {name} in {argv:?}")) + 1]
}

/// The turns of a session that have ended.
fn ended(host: &Host, session: &str) -> usize {
    lines(&host.log, session).iter().filter(|line| *line == "[turn completed]").count()
}

#[test]
fn a_new_session_skips_permissions_and_one_in_default_asks_and_each_program_is_told_so_at_its_start() {
    let folder = Folder::new();
    let host = claude_host(&folder);
    let mut conn = host.conn();
    let (auto, _) = new_session(&mut conn, "claude", json!({}));
    let (asks, _) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    wait_until(|| argv(&folder, "claude").len() == 2);
    let started = argv(&folder, "claude"); // the two start in no fixed order
    let mut modes: Vec<&str> = started.iter().map(|argv| after(argv, "--permission-mode")).collect();
    modes.sort();
    assert_eq!(modes, ["bypassPermissions", "default"]);
    assert!(started.iter().all(|argv| after(argv, "--permission-prompt-tool") == "stdio"), "what still needs a person reaches the host in both: {started:?}");
    assert_eq!([conn.session(&auto)["mode"].take(), conn.session(&asks)["mode"].take()], ["auto", "default"]);
}

#[test]
fn a_thread_of_codex_is_never_writable_as_a_whole_and_what_an_auto_session_is_asked_is_allowed_and_said() {
    let folder = Folder::new();
    let host = codex_host(&folder);
    let mut conn = host.conn();
    let (auto, generation) = new_session(&mut conn, "codex", json!({}));
    new_session(&mut conn, "codex", json!({"mode": "default"}));
    wait_until(|| calls(&folder, "codex", "thread/start").len() == 2);
    let mut policies: Vec<_> = calls(&folder, "codex", "thread/start").iter().map(|m| (m["approvalPolicy"].as_str().unwrap().to_string(), m["sandbox"].clone())).collect();
    policies.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(policies, [("never".into(), json!("read-only")), ("untrusted".into(), json!("read-only"))]);
    says(&mut conn, &auto, generation, "fixture"); // the recorded turn asks twice, whatever it was told
    wait_until(|| ended(&host, &auto) == 1 || !waiting(&mut conn, &auto).is_empty());
    assert!(waiting(&mut conn, &auto).is_empty(), "nothing is put to the person");
    let said = lines(&host.log, &auto).into_iter().find(|line| line.starts_with("[auto-allowed]"));
    assert_eq!(said.as_deref(), Some("[auto-allowed] run: ls -la"));
    let given: Vec<Value> = sent(&folder, "codex").into_iter().filter(|m| (m["id"] == 7 || m["id"] == 11) && m["result"].is_object()).map(|mut m| m["result"].take()).collect();
    assert_eq!(given, [json!({"decision": "accept"}), json!({"decision": "accept"})]);
}

#[test]
fn in_default_the_answer_of_the_person_reaches_claude_as_it_was_given() {
    let folder = Folder::new();
    let host = claude_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    says(&mut conn, &sid, generation, "fixture");
    let first = wait_for(|| waiting(&mut conn, &sid).pop())["approval_id"].clone();
    let answer = |conn: &mut Conn, id: &Value, what: &str| conn.ok(json!({"op": "approval.answer", "session": sid, "generation": generation, "approval_id": id, "answer": what}));
    answer(&mut conn, &first, "allow");
    let allowed = wait_for(|| decided(&folder).pop());
    assert!(allowed["behavior"] == "allow" && allowed["updatedInput"] == json!({"command": "ls -la"}), "with the input it asked for: {allowed}");
    let second = wait_for(|| waiting(&mut conn, &sid).pop().filter(|a| a["approval_id"] != first))["approval_id"].clone();
    assert_eq!(waiting(&mut conn, &sid).len(), 1);
    answer(&mut conn, &second, "deny");
    texts_of(&host.log, &sid, "[turn completed]");
    let denied = decided(&folder).pop().unwrap();
    assert!(denied["behavior"] == "deny" && denied["message"].as_str().is_some_and(|m| !m.is_empty()), "{denied}");
}

/// M33-P13.
#[test]
fn in_auto_a_tool_runs_a_question_is_sent_to_the_dashboard_and_a_removal_that_cannot_be_told_is_not_run() {
    let folder = Folder::new();
    let host = claude_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({}));
    let mut turn = |text: &str, count: usize| {
        says(&mut conn, &sid, generation, text);
        wait_until(|| ended(&host, &sid) == count || !waiting(&mut conn, &sid).is_empty());
        assert!(waiting(&mut conn, &sid).is_empty(), "{text}: nothing is put to the person");
        lines(&host.log, &sid)
    };
    assert!(turn("fixture", 1).iter().any(|line| line.contains("tool ran without approval")));
    for (text, count, line, word) in [("askuser", 2, "[tool error] not run: AskUserQuestion:", "`decision`"), ("askrm", 3, "[tool error] not run: run: rm -rf", "nothing was removed")] {
        let all = turn(text, count);
        assert!(all.iter().any(|l| l.starts_with(line)), "{all:?}");
        let said = decided(&folder).pop().unwrap();
        assert!(said["behavior"] == "deny" && said["message"].as_str().unwrap().contains(word), "{said}");
    }
}

#[test]
fn the_window_says_what_is_asked_and_y_and_n_answer_it_and_are_not_typed() {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    says(&mut conn, &sid, generation, "fixture");
    wait_until(|| !waiting(&mut conn, &sid).is_empty());
    let window = desk.open();
    window.to_front(&sid);
    let asks = |word: &str| window.until(|u| u["approval_bar"].as_str().is_some_and(|bar| bar.contains(word)));
    assert!(asks("run: ls -la")["header"].as_str().unwrap().contains("mode: asks for approval"));
    window.key("y");
    wait_until(|| decided(&desk.folder).len() == 1);
    assert_eq!(decided(&desk.folder)[0]["behavior"], "allow");
    asks("Write");
    window.key("n");
    wait_until(|| decided(&desk.folder).len() == 2);
    assert_eq!(decided(&desk.folder)[1]["behavior"], "deny");
    let after = window.until(|u| u["approval_bar"].as_str().is_none_or(str::is_empty));
    assert_eq!(after["input"], "");
}

/// Of a session of Claude: refused while a turn is open, else a start with the same conversation and the new mode. Of Codex: the next turn is told, and the program goes on.
#[test]
fn the_mode_of_a_session_changes_when_it_rests_over_the_socket_the_command_and_http() {
    let folder = Folder::new();
    let key = folder.join("http.token");
    let host = host(&folder, Start::default().args(claude_args(&folder)).args(["--http-port", "auto", "--http-token-file"]).arg(&key));
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    says(&mut conn, &sid, generation, "fixture");
    wait_until(|| !waiting(&mut conn, &sid).is_empty());
    assert_eq!(conn.refused(json!({"op": "session.mode", "session": sid, "generation": generation, "mode": "auto"})), "busy");
    for _ in 0..2 {
        let next = wait_for(|| waiting(&mut conn, &sid).pop());
        conn.ok(json!({"op": "approval.answer", "session": sid, "generation": generation, "approval_id": next["approval_id"], "answer": "allow"}));
    }
    wait_until(|| ended(&host, &sid) == 1 && conn.session(&sid)["activity"] == "idle");

    let done = host.cli(&["session", "mode", &sid, "auto"]);
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let said: Value = serde_json::from_slice(&done.stdout).unwrap();
    assert!(said["generation"] == generation + 1 && said["mode"] == "auto", "{said}");
    assert_eq!(lico_stage::protocol::reply("session.mode", &said), [""; 0]);
    let again = wait_for(|| argv(&folder, "claude").into_iter().nth(1));
    assert!(after(&again, "--permission-mode") == "bypassPermissions" && again.contains(&"--resume".to_string()), "{again:?}");
    texts_of(&host.log, &sid, "[permission mode: auto]");

    let token = std::fs::read_to_string(&key).unwrap();
    let (status, by_http) = http::api(host.http_port.unwrap(), token.trim(), "POST", &format!("/v1/sessions/{sid}/mode"), Some(json!({"generation": generation + 1, "mode": "default"})));
    assert!(status == 200 && by_http["mode"] == "default" && by_http["generation"] == generation + 2, "{status} {by_http}");
    let again = wait_for(|| argv(&folder, "claude").into_iter().nth(2));
    assert_eq!(after(&again, "--permission-mode"), "default");

    let folder = Folder::new();
    let host = codex_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "codex", json!({"mode": "auto"}));
    wait_until(|| !calls(&folder, "codex", "thread/start").is_empty());
    let said = conn.ok(json!({"op": "session.mode", "session": sid, "generation": generation, "mode": "default"}));
    assert!(said["generation"] == generation && said["mode"] == "default", "the program goes on: {said}");
    says(&mut conn, &sid, generation, "hello");
    assert_eq!(wait_for(|| calls(&folder, "codex", "turn/start").pop())["approvalPolicy"], "untrusted");
}

/// M03-P01.
#[test]
fn an_account_is_renamed_and_a_closed_session_moved_to_another_over_the_socket_the_command_and_http() {
    let folder = Folder::new();
    let key = folder.join("http.token");
    let host = host(&folder, Start::default().args(claude_args(&folder)).args(["--http-port", "auto", "--http-token-file"]).arg(&key));
    let mut conn = host.conn();
    let [a, b] = ["Alpha", "Beta"].map(|label| account(&mut conn, "claude", label));
    let token = std::fs::read_to_string(&key).unwrap();
    let post = |path: String, body: Value| http::api(host.http_port.unwrap(), token.trim(), "POST", &path, Some(body));
    assert_eq!(conn.ok(json!({"op": "account.rename", "account": a, "label": "Alpha Team"}))["label"], "Alpha Team");
    let done = host.cli(&["account", "rename", &a, "Alpha Ops"]);
    assert!(done.status.success() && serde_json::from_slice::<Value>(&done.stdout).unwrap()["label"] == "Alpha Ops");
    let (status, said) = post(format!("/v1/accounts/{b}/rename"), json!({"label": "Beta Backup"}));
    assert!(status == 200 && said["label"] == "Beta Backup", "{status} {said}");
    assert_eq!(post("/v1/accounts/a000000/rename".into(), json!({"label": "Nope"})).0, 404);
    assert_eq!(post(format!("/v1/accounts/{b}/rename"), json!({"label": ""})).0, 400);
    let labels: Vec<Value> = [&a, &b].map(|who| accounts(&mut conn)[who]["label"].clone()).into();
    assert_eq!(labels, ["Alpha Ops", "Beta Backup"]);

    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": a}));
    says(&mut conn, &sid, generation, "hello");
    wait_until(|| ended(&host, &sid) == 1 && conn.session(&sid)["activity"] == "idle");
    assert_eq!(conn.refused(json!({"op": "session.rebind", "session": sid, "generation": generation, "account": b})), "busy", "it still runs");
    conn.ok(json!({"op": "session.close", "session": sid, "generation": generation}));
    let (status, said) = post(format!("/v1/sessions/{sid}/rebind"), json!({"generation": generation, "account": b}));
    assert!(status == 200 && said["generation"] == generation + 1, "{status} {said}");
    let now = conn.session(&sid);
    assert!(now["account"] == b.as_str() && now["state"] == "running", "{now}");
}

fn header(window: &Window, words: &str) -> String {
    window.when(|u| u["header"].as_str().filter(|h| h.contains(words)).map(str::to_string))
}

#[test]
fn in_the_window_an_account_is_renamed_the_mode_changed_by_key_and_menu_and_a_closed_session_moved_to_another_account() {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let [first, second] = ["Primary", "Backup"].map(|label| account(&mut conn, "claude", label));
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": first}));
    says(&mut conn, &sid, generation, "hello"); // with a conversation it can be moved
    wait_until(|| conn.session(&sid)["activity"] == "idle" && !lico_stage::said_by_the_person(&desk.folder).is_empty());
    let window = desk.candidate(&["--ui", "--menu"]);
    window.focus();
    window.until(|u| u["rows"].as_array().is_some_and(|rows| rows.len() == 1));

    window.key("ctrl+a");
    window.titled("Accounts");
    window.key("1");
    let page = window.titled("Account: claude / Primary");
    assert!(lico_stage::body(&page).contains("R  rename this account"), "{page}");
    window.key("r");
    window.panel(|p| p["title"].as_str().is_some_and(|t| t.starts_with("Rename account:")) && p["text_entry"] == true && p["input"] == "Primary");
    window.key("ctrl+u");
    window.type_text("AdminMain");
    window.panel(|p| p["input"] == "AdminMain");
    window.key("Return");
    let renamed = window.panel(|p| lico_stage::body(p).contains("Renamed."));
    assert_eq!(renamed["title"], "Account: claude / AdminMain");
    window.keys(&["Escape", "Escape"]);
    window.closed();

    window.key("alt+1");
    window.until(|u| u["selected"] == sid.as_str());
    assert!(header(&window, "AdminMain").contains("mode: auto (permissions skipped)"));
    window.key("ctrl+shift+m");
    header(&window, "Permission mode: asks for approval.");
    assert!(header(&window, "mode: asks for approval").contains("AdminMain"));
    let rebind = window.menu_entry(lico_stage::menus::MORE, "Rebind account...");
    assert!(rebind["enabled"] == false && rebind["reason"] == "close the session first", "{rebind}");
    window.close_menu();
    let mode = window.menu_entry(lico_stage::menus::SESSION, "Permission mode: approval");
    assert_eq!(mode["enabled"], true);
    window.click(centre(&mode["rect"]));
    header(&window, "mode: auto (permissions skipped)");

    window.key("ctrl+shift+w");
    window.until(|u| u["rows"][0]["state"] == "disconnected");
    window.key("ctrl+shift+b");
    let list = window.titled("Rebind session to account");
    assert!(lico_stage::body(&list).contains("2  claude / Backup"), "{list}");
    window.key("2");
    window.until(|u| u["panel"].is_null() && u["rows"][0]["account"] == second.as_str() && u["rows"][0]["state"] == "running");
    header(&window, "Backup");
}

/// The first and the last column of light points in a part of the window.
fn light(window: &Window, (from, to): (usize, usize), (top, bottom): (usize, usize)) -> (usize, usize) {
    let shot = window.shot();
    let (x, y, ..) = window.display.place(window.id());
    let (x, y) = (x as usize, y as usize);
    let lit: Vec<usize> = (from..to).filter(|column| shot.bright((x + column, y + top, x + column + 1, y + bottom), 140) > 0).collect();
    (*lit.first().expect("something is written there"), *lit.last().unwrap())
}

/// `scale`: how many points of the display one of the window is; the width is no multiple of a letter.
fn no_letter_is_cut(scale: usize, width: usize) {
    let desk = Desk::sized(1240 * scale as u16, 800 * scale as u16);
    desk.set("WINIT_X11_SCALE_FACTOR", scale.to_string());
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let who = account(&mut conn, "claude", "claude_initial");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": who}));
    for text in ["hangul:600".to_string(), format!("say:{}", json!(["M".repeat(500)]))] { // lines that end with a word, and a line that goes on to the edge
        let before = conn.session(&sid)["seq"].as_i64().unwrap_or(0);
        says(&mut conn, &sid, generation, &text);
        wait_until(|| conn.session(&sid)["activity"] == "idle" && conn.session(&sid)["seq"].as_i64() > Some(before + 2));
    }
    let window = desk.candidate(&["--ui"]);
    window.show(&sid, 1);
    let before = window.frames();
    window.display.resize(window.id(), width as u32, 800);
    window.until(|u| u["frame"]["frames"].as_u64() > Some(before));
    window.quiet(Duration::from_millis(150));
    let list = 330 * scale;
    let (_, right) = light(&window, (list + 4, width), (0, 800));
    assert!(right < width - 3 * scale, "a letter is cut at the right edge: {right} of {width}, scale {scale}");
    let beside = width - window.ui()["times"]["gutter"].as_u64().unwrap() as usize; // the times of the lines stand there, and nothing of a line goes under them
    let (_, right) = light(&window, (list + 4, beside), (18 * scale, 700));
    assert!(right < beside - 3 * scale, "a letter is cut at the times: {right} of {beside}, scale {scale}");
    let (left, _) = light(&window, (0, list - 2), (40 * scale, 58 * scale));
    assert!(left >= 2, "the first letter of the list is cut: {left}, scale {scale}");
}

#[test]
fn no_letter_is_cut_at_the_right_edge_of_the_conversation_or_the_left_edge_of_the_list() {
    no_letter_is_cut(1, 1203);
    no_letter_is_cut(1, 1171);
    no_letter_is_cut(2, 1203);
}

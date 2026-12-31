//! The first view: session list with hidden-session approvals, on-demand older history without full replay,
//! clipboard selection only on user action, and flood CPU/currency bounds.

use lico_stage::accounts::account;
use lico_stage::proc::tree;
use lico_stage::{centre, claude_args, host, lines, new_session, sent, wait_until, wait_upto, Desk, Folder, Start, Window};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

fn start_client(desk: &Desk) -> Window {
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let client = desk.candidate(&["--ui"]);
    client.until(|u| u["frame"]["frames"].as_u64() >= Some(1));
    client.focus();
    client.quiet(Duration::from_millis(50));
    client
}

fn responses(folder: &Folder) -> Vec<Value> {
    sent(folder, "claude")
        .into_iter()
        .filter(|m| m["type"] == "control_response")
        .map(|mut m| m["response"].take())
        .collect()
}

fn wheel_up(window: &Window, x: f64, y: f64, times: u32) {
    let (wx, wy, ..) = window.display.place(window.id());
    window.display.point(x + f64::from(wx), y + f64::from(wy));
    for step in 0..times {
        if step > 0 {
            std::thread::sleep(Duration::from_millis(25));
        }
        window.display.button(4, true);
        std::thread::sleep(Duration::from_millis(2));
        window.display.button(4, false);
    }
}

/// User plus system CPU seconds consumed by every process in `pids`; panics if any exited.
fn cpu_seconds(pids: &[i32]) -> f64 {
    let mut ticks: u64 = 0;
    for &pid in pids {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_else(|e| panic!("process {pid} exited during measurement: {e}"));
        let rest = stat.rsplit(") ").next().unwrap();
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let utime: u64 = fields[11].parse().unwrap();
        let stime: u64 = fields[12].parse().unwrap();
        ticks += utime + stime;
    }
    // SAFETY: plain POSIX sysconf query.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
    ticks as f64 / hz
}

#[test]
fn session_list_shows_state_account_and_a_pending_approval_while_the_session_is_hidden() {
    let folder = Folder::new();
    let host = host(&folder, Start::default().args(claude_args(&folder)));
    let mut conn = host.conn();
    let work = account(&mut conn, "claude", "Work");
    let personal = account(&mut conn, "claude", "Personal");
    let (s1, g1) = new_session(&mut conn, "claude", json!({"account": work, "mode": "default"}));
    let (s2, g2) = new_session(&mut conn, "claude", json!({"account": personal, "mode": "default"}));
    let (s3, g3) = new_session(&mut conn, "claude", json!({"account": work, "mode": "default"}));

    conn.ok(json!({"op": "input", "session": s1, "generation": g1, "request_id": "a", "text": "hello"}));
    wait_until(|| lines(&host.log, &s1).iter().any(|l| l == "[turn completed]"));
    conn.ok(json!({"op": "input", "session": s2, "generation": g2, "request_id": "b", "text": "slow:60"}));
    conn.ok(json!({"op": "input", "session": s3, "generation": g3, "request_id": "c", "text": "fixture"}));
    wait_until(|| conn.session(&s3)["approvals"].as_array().is_some_and(|a| !a.is_empty()));

    let desk = Desk::beside(&host);
    let client = start_client(&desk);
    client.send(&format!("show {s1}"));
    client.expect("state", Some("subscribed"));
    let state = client.until(|u| {
        u["rows"]
            .as_array()
            .is_some_and(|r| r.len() == 3 && r[0]["label"] == "Work" && r[2]["approvals"].as_array().is_some_and(|a| !a.is_empty()))
    });
    let row_list = state["rows"].as_array().unwrap();
    let order: Vec<_> = row_list.iter().map(|r| r["session"].as_str().unwrap()).collect();
    assert_eq!(order, [s1.as_str(), s2.as_str(), s3.as_str()], "host order regardless of state");
    let rows: HashMap<&str, &Value> = row_list.iter().map(|r| (r["session"].as_str().unwrap(), r)).collect();
    assert!(rows[s1.as_str()]["state_text"] == "idle" && rows[s2.as_str()]["state_text"] == "working", "{rows:?}");
    assert!(rows[s3.as_str()]["state_text"] == "waiting for approval" && rows[s3.as_str()]["approvals"][0][1] == "run: ls -la", "{}", rows[s3.as_str()]);
    assert!(
        rows[s1.as_str()]["label"] == "Work"
            && rows[s3.as_str()]["label"] == "Work"
            && rows[s2.as_str()]["label"] == "Personal"
            && rows[s1.as_str()]["model"] == "simulator"
    );
    assert!(state["header"] == "claude | Work | simulator | idle | mode: asks for approval" && state["selected"] == s1.as_str(), "{state}");
    // Hidden sessions have no view and no subscriber: the list comes from host status alone.
    assert!(conn.session(&s3)["subscribers"] == 0 && conn.session(&s2)["subscribers"] == 0);

    // Click the row of the hidden session (grouped by provider and account, so its visual order differs from the host's).
    let mut selected = None;
    for _ in 0..3 {
        let row = client.when(|u| u["layout"]["rows"].as_array()?.iter().find(|r| r[2] == s3.as_str()).cloned());
        let mid_y = (row[0].as_f64().unwrap() + row[1].as_f64().unwrap()) / 2.0;
        client.click((100.0, mid_y));
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            let u = client.ui();
            if u["selected"] == s3.as_str() && u["approval_bar"].is_string() {
                selected = Some(u);
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        if selected.is_some() {
            break;
        }
    }
    let state = selected.expect("clicking s3 selects it and offers its approval");
    assert!(
        state["approval_bar"].as_str().is_some_and(|b| b.ends_with("run: ls -la"))
            && state["header"].as_str().is_some_and(|h| h.starts_with("claude | Work | simulator | waiting for approval")),
        "{state}"
    );
    client.click(centre(&state["layout"]["deny"]));
    wait_until(|| !responses(&folder).is_empty());
    std::thread::sleep(Duration::from_millis(250)); // verify no duplicate answer is sent
    let first = responses(&folder);
    assert!(
        first.len() == 1 && first[0]["request_id"] == "req-7" && first[0]["response"]["behavior"] == "deny",
        "one answer for that request: {first:?}"
    );
    client.until(|u| u["approval_bar"].as_str().is_some_and(|b| b.contains("Write")));
}

#[test]
fn older_history_is_read_on_demand_without_replaying_the_transcript() {
    let folder = Folder::new();
    let host = host(&folder, Start::default().args(claude_args(&folder)));
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "many", "text": "lines:3000"}));
    wait_upto(Duration::from_secs(60), || lines(&host.log, &sid).iter().any(|l| l == "[turn completed]").then_some(()));
    let set = conn.ok(json!({"op": "settings.set", "fold_answers": false}));
    assert!(!set["settings"].get("fold_answers").and_then(Value::as_bool).unwrap_or(false));

    let desk = Desk::beside(&host);
    let client = start_client(&desk);
    client.send(&format!("show {sid}"));
    client.expect("state", Some("subscribed"));
    let state = client.until(|u| u["lines_buffered"].as_u64() > Some(0));
    assert!(state["history_requests"] == 0 && state["lines_buffered"].as_u64() <= Some(100), "a screen, not the transcript: {state}");

    wheel_up(&client, 600.0, 300.0, 25); // wheel up, 3 lines a notch
    client.until(|u| u["history_requests"].as_u64() >= Some(1) && u["history_lines"].as_u64() >= Some(100) && u["scroll"].as_u64() > Some(0));
    wheel_up(&client, 600.0, 300.0, 60);
    let state = client.until(|u| u["history_requests"].as_u64() >= Some(3));
    assert!(
        state["history_lines"].as_u64() <= Some(700) && state["lines_buffered"].as_u64() < Some(800),
        "what was scrolled to, never all 3000 records: {state}"
    );
    let shown = client.lines();
    let first_seq = state["first_seq"].as_u64().unwrap();
    let expected = format!("line {:05}", first_seq - 3);
    assert!(first_seq < 2900 && shown[0].as_str().unwrap().starts_with(&expected), "first_seq={first_seq} shown={:?}", &shown[..2.min(shown.len())]);

    client.key("End");
    client.until(|u| u["scroll"] == 0);
    let tail = client.lines();
    let n = tail.len();
    assert!(
        n >= 2 && tail[n - 2].as_str().is_some_and(|l| l.starts_with("line 02999")) && tail[n - 1] == "[turn completed]",
        "live end fetched again: {:?}",
        &tail[n.saturating_sub(2)..]
    );
}

#[test]
fn only_selected_text_reaches_the_clipboard_and_only_on_a_user_action() {
    let folder = Folder::new();
    let host = host(&folder, Start::default().args(claude_args(&folder)));
    let mut conn = host.conn();
    conn.ok(json!({"op": "settings.set", "fold_answers": false})); // read the text itself: no block begins folded
    let (sid, generation) = new_session(&mut conn, "claude", json!({}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "l", "text": "lines:30"}));
    wait_until(|| lines(&host.log, &sid).iter().any(|l| l == "[turn completed]"));

    let desk = Desk::beside(&host);
    let client = start_client(&desk);
    client.send(&format!("show {sid}"));
    client.expect("state", Some("subscribed"));
    let state = client.until(|u| u["layout"]["lines"].as_array().is_some_and(|l| l.len() >= 10));
    assert!(desk.display.selection_owner("CLIPBOARD") == 0 && desk.display.selection_owner("PRIMARY") == 0);

    let line_boxes = state["layout"]["lines"].as_array().unwrap();
    let chat_l = state["layout"]["list_w"].as_f64().unwrap();
    let y0 = (line_boxes[5][0].as_f64().unwrap() + line_boxes[5][1].as_f64().unwrap()) / 2.0;
    let y1 = (line_boxes[7][0].as_f64().unwrap() + line_boxes[7][1].as_f64().unwrap()) / 2.0;
    client.drag((chat_l + 4.0, y0), (chat_l + 500.0, y1), 1);
    let state = client.until(|u| u["selection"].is_string());
    let sel = state["selection"].as_str().unwrap();
    assert!(sel.matches('\n').count() == 2 && sel.split('\n').all(|part| part.starts_with("line ")), "{sel:?}");
    wait_until(|| desk.display.selection_owner("CLIPBOARD") != 0); // mouse drag-selection auto-copies to CLIPBOARD
    assert_eq!(desk.display.selection_text("CLIPBOARD").as_deref(), Some(sel));
    assert!(state["copied"] == 1 && desk.display.selection_owner("PRIMARY") == 0, "{state}");

    client.key("ctrl+shift+c"); // explicit chord also copies cleanly
    client.until(|u| u["copied"] == 2);
    assert_eq!(desk.display.selection_text("CLIPBOARD").as_deref(), Some(sel));
    assert_eq!(desk.display.selection_owner("PRIMARY"), 0);

    // With nothing selected the chord copies nothing and the clipboard keeps what it had.
    client.key("Escape");
    client.until(|u| u["selection"].is_null());
    client.key("ctrl+shift+c");
    std::thread::sleep(Duration::from_millis(150));
    assert!(client.ui()["copied"] == 2 && desk.display.selection_text("CLIPBOARD").as_deref() == Some(sel));
}

#[test]
fn a_flood_of_lines_does_not_keep_the_client_at_full_cpu_and_the_text_stays_current() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 1, producing: 1, rate: 100, history: 0, ..Start::default() }.args(["--text", "--payload", "110"]));
    let sid = &host.sessions[0];
    let desk = Desk::beside(&host);
    let client = start_client(&desk);
    client.send(&format!("show {sid}"));
    client.expect("state", Some("subscribed"));
    std::thread::sleep(Duration::from_millis(600));

    let pids = tree(client.pid());
    let before = cpu_seconds(&pids);
    let began = Instant::now();
    std::thread::sleep(Duration::from_secs(3)); // mean over three seconds of a steady 100 lines/s flood
    let percent = (cpu_seconds(&pids) - before) / began.elapsed().as_secs_f64() * 100.0;
    assert!(percent < 55.0, "{percent:.0}% of a core while 100 lines a second arrive");

    // Capped is not stale: the lines shown are within ~1.2 s of the host's newest.
    let newest = host.conn().ok(json!({"op": "status"}))["sessions"][0]["seq"].as_i64().unwrap();
    let shown = client.lines();
    let last_shown: i64 = shown.last().unwrap().as_str().unwrap()[..6].parse().unwrap();
    assert!(newest - last_shown <= 120, "newest={newest} last_shown={last_shown}");
}

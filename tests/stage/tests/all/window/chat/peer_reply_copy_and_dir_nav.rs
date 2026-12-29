//! M07-P05: approval banner & button placement, hidden unsolicited peer turns with automatic peer-reply routing,
//! mouse-selection auto-copy to CLIPBOARD across panels, and persistent Directories Back/Forward + Bookmarks.

use lico_stage::accounts::account;
use lico_stage::menus::{FILE, MORE, SESSION};
use lico_stage::{centre, lines, protocol, wait_until, Conn, Desk, Programs};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn dual_args(desk: &Desk) -> (Vec<OsString>, PathBuf) {
    let log_dir = desk.state().join("log");
    let mut args = Programs::new()
        .with(&desk.folder, "claude", &[])
        .with(&desk.folder, "codex", &[])
        .args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    (args, log_dir)
}

fn shown_lines(u: &Value) -> &[Value] {
    u["shown_lines"].as_array().map_or(&[], Vec::as_slice)
}

fn has_line(u: &Value, pred: impl Fn(&str) -> bool) -> bool {
    shown_lines(u).iter().filter_map(Value::as_str).any(pred)
}

fn approvals_of(conn: &mut Conn, sid: &str) -> Value {
    conn.session(sid)["approvals"].clone()
}

#[test]
fn approved_peer_send_hides_unsolicited_turn_in_receiver_and_auto_routes_reply_to_caller() {
    let desk = Desk::new();
    let (args, log_dir) = dual_args(&desk);
    desk.host(0, &args);
    let window = desk.open();
    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "agent_talk": false}));
    let c_acc = account(&mut conn, "claude", "ClaudeAcc");
    let x_acc = account(&mut conn, "codex", "CodexAcc");
    let c_made = conn.ok(json!({"op": "session.create", "kind": "claude", "account": c_acc, "mode": "auto", "name": "ClaudeMain"}));
    let x_made = conn.ok(json!({"op": "session.create", "kind": "codex", "account": x_acc, "mode": "auto", "name": "CodexWorker"}));
    let (s_claude, g_claude) = (c_made["session"].as_str().unwrap().to_string(), c_made["generation"].as_i64().unwrap());
    let (s_codex, g_codex) = (x_made["session"].as_str().unwrap().to_string(), x_made["generation"].as_i64().unwrap());

    // 1. Direct human question in CodexWorker stays visible.
    conn.ok(json!({"op": "input", "session": s_codex, "generation": g_codex, "request_id": "human-1", "text": "사용자가 직접 질문한 항목"}));
    wait_until(|| lines(&log_dir, &s_codex).iter().any(|r| r == "[turn completed]"));

    // 2. Switch GUI to ClaudeMain and send a Korean/ASCII `mcp__lico__send` to CodexWorker.
    window.send("load");
    window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 2));
    window.click(window.tab_body(&s_claude));
    window.until(|u| u["selected"] == s_claude.as_str());

    let greeting = "안녕하세요 Codex! 저는 ClaudeMain 세션입니다. 사용자의 요청으로 상태 확인 인사를 보냅니다.";
    let payload = json!({"to": s_codex, "text": greeting}).to_string();
    conn.ok(json!({"op": "input", "session": s_claude, "generation": g_claude, "request_id": "c-send-1", "text": format!("tool:send {payload}")}));

    // 3. Verify centered modal & Allow/Deny geometry, then click Allow.
    let u_card = window.until(|u| {
        u["approval_bar"].as_str().is_some_and(|s| !s.is_empty())
            && u["layout"]["allow"].is_array()
            && u["layout"]["deny"].is_array()
            && u["card_ready"] == true
    });
    let allow_r = &u_card["layout"]["allow"];
    let deny_r = &u_card["layout"]["deny"];
    let list_w = u_card["layout"]["list_w"].as_f64().unwrap();
    let win_w = u_card["layout"]["window_size"][0].as_f64().unwrap();
    let win_h = u_card["layout"]["window_size"][1].as_f64().unwrap();
    assert!(
        list_w < allow_r[0].as_f64().unwrap()
            && allow_r[0].as_f64().unwrap() < allow_r[2].as_f64().unwrap()
            && allow_r[2].as_f64().unwrap() < deny_r[0].as_f64().unwrap()
            && deny_r[0].as_f64().unwrap() < deny_r[2].as_f64().unwrap()
            && deny_r[2].as_f64().unwrap() <= win_w
    );
    assert!(win_h * 0.25 <= allow_r[1].as_f64().unwrap() && allow_r[1].as_f64().unwrap() < allow_r[3].as_f64().unwrap() && allow_r[3].as_f64().unwrap() <= win_h * 0.80);
    window.click(centre(allow_r));

    // 4. CodexWorker runs peer turn and reply is auto-delivered back to ClaudeMain without looping.
    wait_until(|| {
        let recs = lines(&log_dir, &s_claude);
        recs.iter().any(|r| r.contains("[peer reply from 'CodexWorker'"))
            && recs.iter().filter(|r| r.as_str() == "[turn completed]").count() >= 3
    });
    assert!(approvals_of(&mut conn, &s_codex).is_null());
    assert!(approvals_of(&mut conn, &s_claude).is_null());

    let u_claude_chat = window.until(|u| {
        has_line(u, |ln| ln.starts_with(">> [peer reply from 'CodexWorker'"))
            && has_line(u, |ln| ln.starts_with(">> echo: [from session 'ClaudeMain'"))
            && has_line(u, |ln| ln.contains("echo: [peer reply from 'CodexWorker'"))
    });
    assert!(!has_line(&u_claude_chat, |ln| ln.contains("[tool]")), "{}", u_claude_chat["shown_lines"]);
    window.click(window.tool_button("chat_verbosity"));
    let u_claude_after = window.until(|u| {
        u["settings"]["chat_verbosity"] == "detail"
            && has_line(u, |ln| ln.starts_with("\u{25b8} [tool] mcp__lico__send"))
    });
    let expected_out = format!("> [to {}] {greeting}", &s_codex[..7]);
    assert!(!has_line(&u_claude_after, |ln| ln.contains(&expected_out)));
    assert!(!has_line(&u_claude_after, |ln| ln.starts_with(">> [from lico |")));

    // Expand and collapse the `▸ [tool] mcp__lico__send` pill.
    let pill_idx = shown_lines(&u_claude_after).iter().position(|ln| ln.as_str().unwrap_or("").starts_with("\u{25b8} [tool] mcp__lico__send")).unwrap();
    let pill_box = &u_claude_after["layout"]["lines"][pill_idx];
    window.click((440.0, (pill_box[0].as_f64().unwrap() + pill_box[1].as_f64().unwrap()) / 2.0));
    let u_claude_exp = window.until(|u| has_line(u, |ln| ln.contains(&expected_out)));
    assert!(has_line(&u_claude_exp, |ln| ln.starts_with("\u{25be} [tool] mcp__lico__send")));
    let head_idx = shown_lines(&u_claude_exp).iter().position(|ln| ln.as_str().unwrap_or("").starts_with("\u{25be} [tool] mcp__lico__send")).unwrap();
    let head_box = &u_claude_exp["layout"]["lines"][head_idx];
    window.click((440.0, (head_box[0].as_f64().unwrap() + head_box[1].as_f64().unwrap()) / 2.0));
    window.until(|u| has_line(u, |ln| ln.starts_with("\u{25b8} [tool] mcp__lico__send")));
    assert_eq!(lines(&log_dir, &s_codex).iter().filter(|r| r.as_str() == "[turn completed]").count(), 2);

    // 5. Session-persistent Allow: second send goes through immediately with no second approval modal.
    let second_msg = "두 번째 확인 인사입니다!";
    let payload2 = json!({"to": s_codex, "text": second_msg}).to_string();
    conn.ok(json!({"op": "input", "session": s_claude, "generation": g_claude, "request_id": "c-send-2", "text": format!("tool:send {payload2}")}));
    wait_until(|| {
        let recs = lines(&log_dir, &s_codex);
        recs.iter().any(|r| r.contains(&format!(">> {second_msg}")))
            && recs.iter().filter(|r| r.as_str() == "[turn completed]").count() == 3
    });
    assert!(approvals_of(&mut conn, &s_claude).is_null());
    assert!(window.ui()["approval_bar"].as_str().unwrap_or("").is_empty());
    window.until(|u| {
        shown_lines(u).iter().filter_map(Value::as_str).filter(|ln| ln.starts_with(">> [peer reply from 'CodexWorker'")).count() >= 2
    });

    // 6. Switch to CodexWorker: unsolicited peer turns are hidden except one header line each; `Internal events` of the menu reveals them.
    window.click(window.tab_body(&s_codex));
    let u_codex = window.until(|u| u["selected"] == s_codex.as_str() && has_line(u, |ln| ln.contains("사용자가 직접 질문한 항목")));
    assert!(!has_line(&u_codex, |ln| ln.contains("안녕하세요 Codex!")));
    assert!(!has_line(&u_codex, |ln| ln.contains(second_msg)));
    let named: Vec<&str> = shown_lines(&u_codex).iter().filter_map(Value::as_str).filter(|ln| ln.contains("[from session 'ClaudeMain'")).collect();
    assert!(named.len() == 2 && named.iter().all(|ln| ln.starts_with(">> [from session")), "{named:?}");
    assert!(lines(&log_dir, &s_codex).iter().any(|r| r.contains("안녕하세요 Codex!")));
    window.menu_click(MORE, "Internal events: hidden");
    let u_ev = window.until(|u| u["settings"]["show_events"] == true);
    assert!(has_line(&u_ev, |ln| ln.contains("안녕하세요 Codex!")) && has_line(&u_ev, |ln| ln.contains("[peer turn started]")));
    window.click(window.tool_button("chat_verbosity"));
    window.until(|u| u["settings"]["show_events"] == false);

    // Background-tab modal: create CodexExtra, stay on CodexWorker, trigger ClaudeMain -> CodexExtra.
    let s_extra = conn.ok(json!({"op": "session.create", "kind": "codex", "account": x_acc, "mode": "auto", "name": "CodexExtra"}))["session"].as_str().unwrap().to_string();
    window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 3));
    window.click(window.tab_body(&s_codex));
    window.until(|u| u["selected"] == s_codex.as_str());
    let bg_payload = json!({"to": s_extra, "text": "백그라운드 탭 승인 테스트"}).to_string();
    conn.ok(json!({"op": "input", "session": s_claude, "generation": g_claude, "request_id": "c-send-bg", "text": format!("tool:send {bg_payload}")}));
    let u_bg = window.until(|u| {
        u["selected"] == s_codex.as_str()
            && u["approval_bar"].as_str().is_some_and(|s| s.contains("CodexExtra"))
            && u["card_ready"] == true
    });
    window.click(centre(&u_bg["layout"]["deny"]));
    window.until(|u| u["approval_bar"].as_str().unwrap_or("").is_empty());
}

#[test]
fn mouse_drag_auto_copies_and_all_right_pane_panels_are_copyable_while_keeping_click_activation() {
    let desk = Desk::new();
    let work = desk.folder.join("proj");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("guide.md"), "Alpha preview line 1\nBeta preview line 2\nGamma preview line 3\n").unwrap();
    let (args, _) = dual_args(&desk);
    desk.host(0, &args);
    desk.last_in(&work, json!({}));

    let window = desk.open();
    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "CopyAcc");
    let x_acc = account(&mut conn, "codex", "CopyCodex");
    let s1 = conn.ok(json!({"op": "session.create", "kind": "claude", "account": acc, "mode": "auto", "cwd": work, "name": "One"}))["session"].as_str().unwrap().to_string();
    let _s2 = conn.ok(json!({"op": "session.create", "kind": "codex", "account": x_acc, "mode": "auto", "cwd": work, "name": "Two"}))["session"].as_str().unwrap().to_string();

    window.send("load");
    window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 2));
    window.click(window.tab_body(&s1));
    let u1 = window.until(|u| {
        u["selected"] == s1.as_str()
            && u["sidebar"]["entries"].as_array().is_some_and(|es| es.iter().any(|e| e["name"] == "guide.md"))
    });
    assert_eq!(window.display.selection_owner("CLIPBOARD"), 0);
    assert_eq!(window.display.selection_owner("PRIMARY"), 0);

    // 1. Sidebar file preview: mouse drag selects & auto-copies, toolbar Copy keeps preview open.
    let entry = u1["sidebar"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == "guide.md").unwrap();
    window.click(centre(&entry["rect"]));
    let u_prev = window.until(|u| {
        u["panel"]["files"]["mode"] == "preview" && u["layout"]["lines"].as_array().is_some_and(|ls| ls.len() >= 4)
    });
    let plines = u_prev["layout"]["lines"].as_array().unwrap();
    let py0 = (plines[1][0].as_f64().unwrap() + plines[1][1].as_f64().unwrap()) / 2.0;
    let py1 = (plines[2][0].as_f64().unwrap() + plines[2][1].as_f64().unwrap()) / 2.0;
    window.drag((560.0, py0), (560.0, py1), 1);
    let u_prev_sel = window.until(|u| {
        u["selection"].as_str().is_some_and(|s| s.contains("Alpha preview line 1"))
            && u["toolbar"]["buttons"].as_array().is_some_and(|bs| bs.iter().any(|b| b["id"] == "copy" && b["rect"].is_array()))
    });
    wait_until(|| window.display.selection_owner("CLIPBOARD") != 0);
    assert_eq!(window.display.selection_text("CLIPBOARD").as_deref(), u_prev_sel["selection"].as_str());
    assert_eq!(window.display.selection_owner("PRIMARY"), 0);
    let copy_btn = u_prev_sel["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == "copy").unwrap();
    let copied_before = u_prev_sel["copied"].as_u64().unwrap();
    window.click(centre(&copy_btn["rect"]));
    let u_after_btn = window.until(|u| u["copied"].as_u64().unwrap_or(0) > copied_before);
    assert_eq!(u_after_btn["panel"]["files"]["mode"], "preview");
    window.key("Escape");
    let u_after_esc = window.until(|u| {
        u["panel"].is_null() && u["editor"]["rect"][2].as_f64().unwrap_or(0.0) > u["editor"]["rect"][0].as_f64().unwrap_or(0.0)
    });

    // 2. Prompt editor drag auto-copy.
    window.click(centre(&u_after_esc["editor"]["rect"]));
    window.type_text("prompt_auto_copy_ok");
    let u_typed = window.until(|u| {
        u["input"].as_str().is_some_and(|s| s.contains("prompt_auto_copy_ok"))
            && u["editor"]["caret"][0].as_f64().unwrap_or(0.0) > u["editor"]["rect"][0].as_f64().unwrap() + 60.0
    });
    let ed_r = &u_typed["editor"]["rect"];
    let ed_y = (ed_r[1].as_f64().unwrap() + ed_r[3].as_f64().unwrap()) / 2.0;
    window.drag((ed_r[0].as_f64().unwrap() + 4.0, ed_y), (u_typed["editor"]["caret"][0].as_f64().unwrap() + 24.0, ed_y), 1);
    let u_ed_sel = window.until(|u| u["editor"]["selection"].as_str().is_some_and(|s| s.len() >= 8));
    let ed_copied = u_ed_sel["editor"]["selection"].as_str().unwrap().to_string();
    wait_until(|| window.display.selection_text("CLIPBOARD").as_deref() == Some(ed_copied.as_str()));
    assert_eq!(window.display.selection_owner("PRIMARY"), 0);

    // 3. `Send to session` panel: single click toggles without overwriting CLIPBOARD, drag selects & auto-copies.
    window.menu_click(SESSION, "Send to session");
    let u_send = window.until(|u| {
        u["panel"]["title"].as_str().is_some_and(|t| t.starts_with("Send to session"))
            && u["layout"]["lines"].as_array().is_some_and(|ls| ls.len() >= 6)
    });
    let target_row_i = u_send["panel"]["body"].as_array().unwrap().iter().position(|t| t.as_str().unwrap_or("").trim_start().starts_with("[ ] C ")).unwrap();
    let t_line = u_send["layout"]["lines"].as_array().unwrap().iter().find(|l| l[2].as_u64() == Some(target_row_i as u64)).unwrap();
    window.click((540.0, (t_line[0].as_f64().unwrap() + t_line[1].as_f64().unwrap()) / 2.0));
    let u_toggled = window.until(|u| u["panel"]["body"].as_array().is_some_and(|bs| bs.iter().any(|t| t.as_str().unwrap_or("").trim_start().starts_with("[x] C "))));
    assert_eq!(window.display.selection_text("CLIPBOARD").as_deref(), Some(ed_copied.as_str()));

    let slines = u_toggled["layout"]["lines"].as_array().unwrap();
    let sy0 = (slines[0][0].as_f64().unwrap() + slines[0][1].as_f64().unwrap()) / 2.0;
    let sy1 = (slines[3][0].as_f64().unwrap() + slines[3][1].as_f64().unwrap()) / 2.0;
    window.drag((560.0, sy0), (560.0, sy1), 1);
    let u_send_sel = window.until(|u| u["selection"].as_str().is_some_and(|s| s.contains("What to send")));
    wait_until(|| window.display.selection_text("CLIPBOARD").as_deref() == u_send_sel["selection"].as_str());
    assert_eq!(window.display.selection_owner("PRIMARY"), 0);
    window.key("Escape");
    window.until(|u| u["panel"].is_null());

    // 4. `Accounts` panel drag auto-copy.
    window.menu_click(FILE, "Accounts");
    let u_acc = window.until(|u| {
        u["panel"]["title"].as_str().is_some_and(|t| t.starts_with("Accounts"))
            && u["layout"]["lines"].as_array().is_some_and(|ls| ls.len() >= 2)
    });
    let alines = u_acc["layout"]["lines"].as_array().unwrap();
    let ay0 = (alines[0][0].as_f64().unwrap() + alines[0][1].as_f64().unwrap()) / 2.0;
    let ay1 = (alines[1][0].as_f64().unwrap() + alines[1][1].as_f64().unwrap()) / 2.0;
    window.drag((560.0, ay0), (560.0, ay1), 1);
    let u_acc_sel = window.until(|u| u["selection"].as_str().is_some_and(|s| s.contains("CopyAcc")));
    wait_until(|| window.display.selection_text("CLIPBOARD").as_deref() == u_acc_sel["selection"].as_str());
    window.key("Escape");
    window.until(|u| u["panel"].is_null());
}

#[test]
fn directory_sidebar_history_back_forward_and_bookmarks_persist_across_gui_and_host_restart() {
    let desk = Desk::new();
    let ws_dir = desk.folder.join("ws");
    let (dir_alpha, dir_beta, dir_gamma) = (ws_dir.join("alpha"), ws_dir.join("beta"), ws_dir.join("gamma"));
    for d in [&dir_alpha, &dir_beta, &dir_gamma] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(dir_alpha.join("a.txt"), "alpha\n").unwrap();
    for idx in 0..36 {
        std::fs::write(dir_beta.join(format!("file_{idx:02}.txt")), format!("beta {idx}\n")).unwrap();
    }
    std::fs::write(dir_gamma.join("g.txt"), "gamma\n").unwrap();
    let ws_s = ws_dir.canonicalize().unwrap().to_string_lossy().into_owned();
    let alpha_s = dir_alpha.canonicalize().unwrap().to_string_lossy().into_owned();
    let beta_s = dir_beta.canonicalize().unwrap().to_string_lossy().into_owned();
    let gamma_s = dir_gamma.canonicalize().unwrap().to_string_lossy().into_owned();

    let (args, _) = dual_args(&desk);
    desk.host(0, &args);
    desk.last_in(&ws_dir, json!({}));

    {
        let window = desk.open();
        let mut conn = desk.conn();
        let acc = account(&mut conn, "claude", "NavAcc");
        let s_ws = conn.ok(json!({"op": "session.create", "kind": "claude", "account": acc, "mode": "auto", "cwd": ws_dir, "name": "NavChat"}))["session"].as_str().unwrap().to_string();

        window.send("load");
        let u0 = window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1));
        let only = u0["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
        window.click(window.tab_body(&only));
        let u_ws = window.until(|u| u["selected"] == s_ws.as_str() && u["sidebar"]["cwd"] == ws_s.as_str() && u["sidebar"]["loading"].is_null());

        let click_entry = |u: &Value, name: &str| {
            let e = u["sidebar"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap();
            window.click(centre(&e["rect"]));
        };
        click_entry(&u_ws, "alpha");
        let u_a = window.until(|u| u["sidebar"]["cwd"] == alpha_s.as_str() && u["sidebar"]["loading"].is_null());
        assert_eq!((u_a["sidebar"]["can_back"].as_bool(), u_a["sidebar"]["can_forward"].as_bool()), (Some(true), Some(false)));

        window.click(centre(&u_a["sidebar"]["parent_rect"]));
        let u_ws2 = window.until(|u| u["sidebar"]["cwd"] == ws_s.as_str() && u["sidebar"]["loading"].is_null());
        click_entry(&u_ws2, "beta");
        let u_b1 = window.until(|u| u["sidebar"]["cwd"] == beta_s.as_str() && u["sidebar"]["loading"].is_null());
        assert!(u_b1["sidebar"]["total_pages"].as_u64().unwrap_or(0) >= 2 && u_b1["sidebar"]["page"] == 1);

        window.click(centre(&u_b1["sidebar"]["next_rect"]));
        let u_b2 = window.until(|u| u["sidebar"]["page"] == 2);
        assert_eq!(u_b2["sidebar"]["bookmarked"], false);
        window.click(centre(&u_b2["sidebar"]["bookmark_toggle_rect"]));
        let u_b2_bm = window.until(|u| u["sidebar"]["bookmarked"] == true && u["sidebar"]["bookmarks"].as_array().is_some_and(|b| b.len() == 1));
        assert_eq!(u_b2_bm["sidebar"]["bookmarks"][0]["label"], "beta (p.2)");
        assert_eq!(u_b2_bm["sidebar"]["bookmarks"][0]["page"], 2);

        window.click(centre(&u_b2_bm["sidebar"]["parent_rect"]));
        let u_ws3 = window.until(|u| u["sidebar"]["cwd"] == ws_s.as_str() && u["sidebar"]["loading"].is_null());
        click_entry(&u_ws3, "gamma");
        let u_g = window.until(|u| u["sidebar"]["cwd"] == gamma_s.as_str() && u["sidebar"]["loading"].is_null());
        window.click(centre(&u_g["sidebar"]["bookmark_toggle_rect"]));
        let u_g_bm = window.until(|u| u["sidebar"]["bookmarks"].as_array().is_some_and(|b| b.len() == 2));

        window.click(centre(&u_g_bm["sidebar"]["back_rect"]));
        window.until(|u| u["sidebar"]["cwd"] == ws_s.as_str() && u["sidebar"]["loading"].is_null());
        window.click(centre(&window.ui()["sidebar"]["back_rect"]));
        let u_back_b2 = window.until(|u| u["sidebar"]["cwd"] == beta_s.as_str() && u["sidebar"]["loading"].is_null() && u["sidebar"]["page"] == 2);
        assert_eq!((u_back_b2["sidebar"]["can_back"].as_bool(), u_back_b2["sidebar"]["can_forward"].as_bool()), (Some(true), Some(true)));

        window.key("alt+Left");
        window.until(|u| u["sidebar"]["page"] == 1);
        window.key("alt+Right");
        window.until(|u| u["sidebar"]["page"] == 2);

        let end = Instant::now() + Duration::from_secs(10);
        let st = loop {
            let s = conn.ok(json!({"op": "status"}));
            let set = &s["settings"];
            let place = &set["dir_history"][set["dir_history_idx"].as_u64().unwrap_or(0) as usize];
            if place["cwd"] == beta_s.as_str() && place["page"] == 1 && set["dir_bookmarks"].as_array().is_some_and(|b| b.len() == 2) {
                break s; // (the last step, page 2, and not one before it)
            }
            assert!(Instant::now() < end, "the host keeps another place than the window shows: {set}");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(protocol::reply("status", &st), Vec::<String>::new());
    }

    // Restart BOTH host and GUI against the same state dir.
    desk.stop_host();
    desk.host(0, &args);
    let w2 = desk.open();
    w2.send("load");
    let u_restored = w2.until(|u| u["sidebar"]["cwd"] == beta_s.as_str() && u["sidebar"]["loading"].is_null() && u["sidebar"]["page"] == 2);
    assert_eq!(u_restored["sidebar"]["can_back"], true);
    assert_eq!(u_restored["sidebar"]["can_forward"], true);
    assert_eq!(u_restored["sidebar"]["bookmarked"], true);
    assert_eq!(u_restored["sidebar"]["bookmarks"].as_array().unwrap().len(), 2);

    w2.click(centre(&u_restored["sidebar"]["forward_rect"]));
    w2.until(|u| u["sidebar"]["cwd"] == ws_s.as_str() && u["sidebar"]["loading"].is_null());
    w2.click(centre(&w2.ui()["sidebar"]["forward_rect"]));
    let u_fwd_g = w2.until(|u| u["sidebar"]["cwd"] == gamma_s.as_str() && u["sidebar"]["loading"].is_null());
    assert_eq!(u_fwd_g["sidebar"]["can_forward"], false);

    w2.click(centre(&u_fwd_g["sidebar"]["bookmarks_btn_rect"]));
    let u_pop = w2.until(|u| u["sidebar"]["bookmarks_popup_open"] == true);
    let bm_beta = u_pop["sidebar"]["bookmarks"].as_array().unwrap().iter().find(|b| b["label"] == "beta (p.2)").unwrap();
    w2.click(centre(&bm_beta["rect"]));
    let u_jumped = w2.until(|u| {
        u["sidebar"]["bookmarks_popup_open"] == false
            && u["sidebar"]["cwd"] == beta_s.as_str()
            && u["sidebar"]["loading"].is_null()
            && u["sidebar"]["page"] == 2
    });

    w2.click(centre(&u_jumped["sidebar"]["bookmarks_btn_rect"]));
    let u_pop2 = w2.until(|u| u["sidebar"]["bookmarks_popup_open"] == true);
    let bm_gamma = u_pop2["sidebar"]["bookmarks"].as_array().unwrap().iter().find(|b| b["label"] == "gamma").unwrap();
    w2.click(centre(&bm_gamma["remove_rect"]));
    w2.until(|u| u["sidebar"]["bookmarks"].as_array().is_some_and(|b| b.len() == 1));
}

//! M07-P04: bidirectional Claude <-> Codex MCP session communication, local `/exit` (`/quit`) tab dismissal without LLM echo or `/exit` auto-title pollution, slash-title recovery on restart,
//! Codex `mcpToolCall` record parity, and toolbar `Send -> Session` + `Copy` UX (`0.2.3`).

use lico_stage::accounts::account;
use lico_stage::menus::SESSION;
use lico_stage::protocol;
use lico_stage::{argv, calls, centre, host, lines, new_session, sent, wait_until, Desk, Folder, Programs, Start};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::os::unix::fs::symlink;
use std::path::Path;

fn dual_provider_args(folder: &Folder, codex_mcp: bool, claude_extra: &[&str]) -> Vec<OsString> {
    let codex_extra: &[&str] = if codex_mcp { &["--lico-mcp"] } else { &[] };
    Programs::new().with(folder, "claude", claude_extra).with(folder, "codex", codex_extra).args(folder)
}

fn canonical(path: &Path) -> String {
    path.canonicalize().unwrap().to_string_lossy().into_owned()
}

#[test]
fn bidirectional_claude_and_codex_mcp_session_comms_and_mcp_tool_records() {
    let folder = Folder::new();
    let extra = dual_provider_args(&folder, true, &[]);
    let h = host(&folder, Start { sessions: 0, producing: 0, history: 0, retain: 10_000, ..Start::default() }.args(extra));
    let mut conn = h.conn();
    conn.ok(json!({"op": "settings.set", "agent_talk": false})); // the test is about the question
    let (claude_sid, claude_gen) = new_session(&mut conn, "claude", json!({"name": "claude_peer"}));
    let (codex_sid, codex_gen) = new_session(&mut conn, "codex", json!({"name": "codex_peer"}));

    // Wait until Codex stand-in logs its ARGV and verify MCP config flags (no raw secret in ARGV)
    wait_until(|| !argv(&folder, "codex").is_empty());
    let codex_argv = argv(&folder, "codex").remove(0);
    assert!(codex_argv.iter().any(|a| a.starts_with("mcp_servers.lico.url=\"http://127.0.0.1:")), "{codex_argv:?}");
    assert!(codex_argv.iter().any(|a| a == "mcp_servers.lico.bearer_token_env_var=\"LICO_MCP_TOKEN\""));
    assert!(codex_argv.iter().any(|a| a == "shell_environment_policy.exclude=[\"LICO_MCP_TOKEN\"]"));
    assert!(!codex_argv.iter().any(|a| a == "--lico-mcp"));

    // 1) Codex calls `sessions` over loopback MCP and emits `[tool] mcp__lico__sessions`
    conn.ok(json!({"op": "input", "session": &codex_sid, "generation": codex_gen, "request_id": "x-1", "text": "tools"}));
    wait_until(|| lines(&h.log, &codex_sid).iter().any(|r| r == "[turn completed]"));
    let codex_recs = lines(&h.log, &codex_sid);
    assert!(codex_recs.iter().any(|r| r == "[tool] mcp__lico__sessions"), "{codex_recs:?}");
    assert!(codex_recs.iter().any(|r| r.starts_with("> ") && r.contains(&claude_sid) && r.contains("\"kind\":\"claude\"")), "{codex_recs:?}");

    // 2) Claude calls `mcp__lico__send` targeting Codex
    let msg_c2x = "안녕 Codex! Claude 세션에서 인사 보냅니다.";
    let payload_c2x = format!("tool:send {}", json!({"to": &codex_sid, "text": msg_c2x}));
    conn.ok(json!({"op": "input", "session": &claude_sid, "generation": claude_gen, "request_id": "c-1", "text": payload_c2x}));
    let aid_c = lico_stage::wait_for(|| conn.session(&claude_sid)["approvals"].as_array()?.first()?["approval_id"].as_i64());
    let ans_c = conn.ok(json!({"op": "approval.answer", "session": &claude_sid, "generation": claude_gen, "approval_id": aid_c, "answer": "allow"}));
    assert_eq!(ans_c["outcome"], "done", "{ans_c}");
    wait_until(|| lines(&h.log, &codex_sid).iter().any(|r| r == &format!(">> {msg_c2x}")));
    assert!(lines(&h.log, &codex_sid).iter().any(|r| r.starts_with(">> [from session 'claude_peer'")));

    // 3) Codex calls `mcp__lico__send` targeting Claude back
    let msg_x2c = "반가워요 Claude! Codex 세션에서 답장합니다.";
    let payload_x2c = format!("tool:send {}", json!({"to": &claude_sid, "text": msg_x2c}));
    conn.ok(json!({"op": "input", "session": &codex_sid, "generation": codex_gen, "request_id": "x-2", "text": payload_x2c}));
    let aid_x = lico_stage::wait_for(|| conn.session(&codex_sid)["approvals"].as_array()?.first()?["approval_id"].as_i64());
    assert!(lines(&h.log, &codex_sid).iter().any(|r| r == "[tool] mcp__lico__send"));
    let ans_x = conn.ok(json!({"op": "approval.answer", "session": &codex_sid, "generation": codex_gen, "approval_id": aid_x, "answer": "allow"}));
    assert_eq!(ans_x["outcome"], "done", "{ans_x}");
    wait_until(|| lines(&h.log, &claude_sid).iter().any(|r| r == &format!(">> {msg_x2c}")));
    assert!(lines(&h.log, &claude_sid).iter().any(|r| r.starts_with(">> [from session 'codex_peer'")));

    // 4) Codex `mcpToolCall` error parity: denied/unknown target records `[tool] mcp__lico__send`, `[tool error]`, and `> ...`
    wait_until(|| conn.session(&codex_sid)["activity"] == "idle");
    let before_err = lines(&h.log, &codex_sid).len();
    conn.ok(json!({"op": "input", "session": &codex_sid, "generation": codex_gen, "request_id": "x-err", "text": "tool:send {\"to\":\"s0000000000000000\",\"text\":\"denied\"}"}));
    wait_until(|| lines(&h.log, &codex_sid)[before_err..].iter().any(|r| r == "[turn completed]"));
    let all = lines(&h.log, &codex_sid);
    let of_the_call: Vec<&str> = all[before_err..].iter().map(String::as_str).skip_while(|r| !r.starts_with("[tool]")).take(4).collect();
    let refused = "> unknown_session: there is no session with that id or name; the sessions tool lists them, and `@Name`, the id, or the part of it that a header shows will do";
    assert_eq!(of_the_call, ["[tool] mcp__lico__send", "> [to s000000] denied", "[tool error]", refused], "{all:?}");
}

#[test]
fn local_exit_and_quit_dismiss_tabs_preserve_chats_purge_blank_tabs_and_recover_slash_titles() {
    let desk = Desk::new();
    let state_dir = desk.folder.folder("state_custom");
    let log_dir = state_dir.join("log");
    let mut host_args = dual_provider_args(&desk.folder, true, &[]);
    host_args.extend([
        "--log-dir".into(),
        log_dir.clone().into(),
        "--registry-dir".into(),
        state_dir.join("registry").into(),
        "--accounts-dir".into(),
        state_dir.join("accounts").into(),
        "--workspace-root".into(),
        state_dir.join("workspaces").into(),
        "--handoff-dir".into(),
        state_dir.join("handoff").into(),
    ]);
    desk.host(0, &host_args);

    let (s1, s2, s3);
    {
        let w = desk.open();
        let mut conn = desk.conn();
        let (id1, g1) = new_session(&mut conn, "claude", json!({}));
        let (id2, g2) = new_session(&mut conn, "codex", json!({}));
        let (id3, _) = new_session(&mut conn, "codex", json!({}));
        (s1, s2, s3) = (id1, id2, id3);

        // Real conversation on s1; slash command then real prompt on s2; s3 left blank (0 turns)
        conn.ok(json!({"op": "input", "session": &s1, "generation": g1, "request_id": "p1", "text": "리코 세션 유지 확인"}));
        wait_until(|| lines(&log_dir, &s1).iter().any(|r| r == "[turn completed]"));

        conn.ok(json!({"op": "input", "session": &s2, "generation": g2, "request_id": "p2-slash", "text": "/model"}));
        wait_until(|| lines(&log_dir, &s2).iter().any(|r| r == "echo: /model"));
        assert!(conn.session(&s2).get("auto_title").is_none(), "slash command must never become auto_title");

        conn.ok(json!({"op": "input", "session": &s2, "generation": g2, "request_id": "p2-real", "text": "지금은 다른 메신저와 대화 가능?"}));
        wait_until(|| conn.session(&s2)["auto_title"] == "지금은 다른 메신저와 대화 가능?");
        wait_until(|| calls(&desk.folder, "codex", "thread/start").len() >= 2);

        // Focus blank s3 and type `/quit`: purges s3 cleanly without sending `/quit` to Codex
        w.send(&format!("show {s3}"));
        w.until(|u| u["selected"] == s3 && u["rows"].as_array().is_some_and(|rs| rs.iter().any(|r| r["session"] == s3)));
        w.type_text("/quit");
        w.key("Return");
        wait_until(|| conn.call(json!({"op": "status"}))["sessions"].as_array().is_some_and(|ss| ss.iter().all(|r| r["session"] != s3)));
        assert!(!sent(&desk.folder, "codex").iter().any(|m| m.to_string().contains("/quit")));

        // Focus conversation-bearing s2 and type `/exit`: hides tab, switches to s1, never sends `/exit`
        w.send(&format!("show {s2}"));
        let ui_open = w.until(|u| u["selected"] == s2 && u["rows"].as_array().is_some_and(|rs| rs.iter().any(|r| r["session"] == s2)));
        w.click(centre(&ui_open["sidebar"]["chats_tab_rect"]));
        w.until(|u| u["sidebar"]["chats_entries"].as_array().is_some_and(|es| es.iter().any(|e| e["open_session"] == s2 && e["open_state"] == "running")));
        w.type_text("/exit");
        w.key("Return");
        wait_until(|| {
            let st = conn.session(&s2);
            st["state"] == "disconnected" && st["tab_closed"] == true
        });
        let st_full = conn.call(json!({"op": "status"}));
        assert!(protocol::reply("status", &st_full).is_empty());
        assert_eq!(conn.session(&s2)["auto_title"], "지금은 다른 메신저와 대화 가능?");
        assert!(!sent(&desk.folder, "codex").iter().any(|m| m.to_string().contains("/exit")));

        let ui_after = w.until(|u| u["selected"] == s1 && u["tabs"]["items"].as_array().is_some_and(|ts| ts.iter().all(|t| t["session"] != s2)));
        let tab_ids: Vec<&str> = ui_after["tabs"]["items"].as_array().unwrap().iter().map(|t| t["session"].as_str().unwrap()).collect();
        assert_eq!(tab_ids, [s1.as_str()]);

        // The open Chats list keeps s2 as disconnected, and clicking it reopens its tab
        let ui_chats = w.until(|u| {
            u["sidebar"]["tab"] == "chats"
                && u["sidebar"]["chats_entries"].as_array().is_some_and(|es| es.iter().any(|it| it["open_session"] == s2 && it["open_state"] == "disconnected"))
        });
        let s2_item = ui_chats["sidebar"]["chats_entries"].as_array().unwrap().iter().find(|it| it["open_session"] == s2).unwrap();
        assert!(s2_item["title"].as_str().unwrap_or("").contains("지금은 다른 메신저와 대화 가능?"));
        w.click(centre(&s2_item["rect"]));
        w.until(|u| u["selected"] == s2 && u["tabs"]["items"].as_array().is_some_and(|ts| ts.iter().any(|t| t["session"] == s2)));
        wait_until(|| conn.session(&s2)["tab_closed"] != true);
    }

    // Verify legacy `/exit` auto_title in `sessions.json` is automatically healed from `.seg` on host load
    desk.stop_host();
    let reg_file = state_dir.join("registry/sessions.json");
    let mut reg_data: Value = serde_json::from_str(&std::fs::read_to_string(&reg_file).unwrap()).unwrap();
    for entry in reg_data["sessions"].as_array_mut().unwrap() {
        if entry["session"] == s2 {
            entry["auto_title"] = json!("/exit");
        }
    }
    std::fs::write(&reg_file, reg_data.to_string()).unwrap();

    desk.host(0, &host_args);
    let healed = desk.conn().session(&s2);
    assert_eq!(healed["auto_title"], "지금은 다른 메신저와 대화 가능?", "{healed}");
}

#[test]
fn toolbar_send_to_session_copy_button_and_selection_invariants() {
    let desk = Desk::new();
    let extra = dual_provider_args(&desk.folder, true, &[]);
    desk.host(0, &extra);
    let w = desk.open();
    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (s1, g1) = new_session(&mut conn, "claude", json!({"account": acc, "name": "sender_tab"}));
    let (s2, _) = new_session(&mut conn, "codex", json!({"name": "receiver_tab"}));

    let payload = json!([
        "# 8단계 검수 결과 2026-11-12T07:15",
        "결정3:SLM-EMR\t승인\t단순 대치 파일",
        "$ /bin/bash -lc 'lico session list'",
        "[exit 1]",
    ]);
    conn.ok(json!({"op": "input", "session": &s1, "generation": g1, "request_id": "turn-1", "text": format!("say:{payload}")}));

    w.send(&format!("show {s1}"));
    let ui0 = w.until(|u| {
        u["selected"] == s1
            && u["rows"].as_array().is_some_and(|rs| rs.len() == 2)
            && u["layout"]["lines"].as_array().is_some_and(|ls| ls.len() >= 2)
    });
    let send0 = w.menu_entry(SESSION, "Send to session");
    assert!(send0["enabled"] == false && send0["reason"] == "nothing to send: type in the input box or select lines", "{send0}");
    w.close_menu();
    let ids: Vec<&str> = ui0["toolbar"]["buttons"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["accounts", "new_session", "new_browser", "new_terminal", "dashboard", "ncue", "dcue", "words", "call_tab", "voice", "fold_answers", "chat_verbosity", "theme"]);
    assert!(desk.display.selection_owner("CLIPBOARD") == 0 && desk.display.selection_owner("PRIMARY") == 0);

    // Toggle `chat_verbosity` to `detail` so `payload` shows the command pill too (>= 5 lines for multi-line drag selection)
    let vbtn = ui0["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == "chat_verbosity").unwrap();
    w.click(centre(&vbtn["rect"]));
    let ui0 = w.until(|u| u["settings"]["chat_verbosity"] == "detail" && u["layout"]["lines"].as_array().is_some_and(|ls| ls.len() >= 5));

    // Drag mouse across transcript lines: mouse release auto-copies to CLIPBOARD, enables `Send to session...`
    let ls = &ui0["layout"]["lines"];
    let y0 = (ls[1][0].as_f64().unwrap() + ls[1][1].as_f64().unwrap()) / 2.0;
    let y1 = (ls[2][0].as_f64().unwrap() + ls[2][1].as_f64().unwrap()) / 2.0;
    w.drag((520.0, y0), (520.0, y1), 1);
    let ui_sel = w.until(|u| u["selection"].as_str().is_some_and(|s| !s.is_empty()));
    let sel_text = ui_sel["selection"].as_str().unwrap().to_string();
    wait_until(|| desk.display.selection_owner("CLIPBOARD") != 0);
    assert_eq!(desk.display.selection_text("CLIPBOARD").as_deref(), Some(sel_text.as_str()));
    assert_eq!(desk.display.selection_owner("PRIMARY"), 0);
    let copied_after_drag = ui_sel["copied"].as_u64().unwrap_or(0);
    assert_eq!(w.menu_entry(SESSION, "Send to session")["enabled"], true);
    w.close_menu();

    // Ctrl+C owns CLIPBOARD with exact UTF-8 selection, leaves PRIMARY untouched
    w.key("ctrl+c");
    w.until(|u| u["copied"].as_u64().unwrap_or(0) > copied_after_drag);
    assert_eq!(desk.display.selection_text("CLIPBOARD").as_deref(), Some(sel_text.as_str()));
    assert_eq!(desk.display.selection_owner("PRIMARY"), 0);

    // Click `Send to session...`: opens Send panel with s2 pre-selected and sends on Return
    w.menu_click(SESSION, "Send to session");
    w.until(|u| u["panel"]["title"] == "Send to session");
    w.key("Return");
    w.until(|u| u["panel"].is_null() && u["header"].as_str().is_some_and(|h| h.contains("Sent to")));
    wait_until(|| conn.session(&s2)["seq"].as_i64().unwrap_or(-1) >= 1);
    assert_eq!(conn.session(&s2)["state"], "running");
}

#[test]
fn claude_get_usage_quota_and_symlink_dir_and_file_navigation() {
    let desk = Desk::new();
    let root = desk.folder.path();
    let work = root.join("home_view");
    let target_dir = root.join("external_storage/Pictures");
    std::fs::create_dir_all(&target_dir).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(target_dir.join("album_note.txt"), "Inside symlinked Pictures folder!\n").unwrap();
    let real_script = root.join("external_storage/view_cascade.sh");
    std::fs::write(&real_script, "#!/bin/sh\necho symlink-file-preview-ok\n").unwrap();
    symlink(&target_dir, work.join("Pictures")).unwrap();
    symlink(&real_script, work.join("view_cascade.sh")).unwrap();

    let extra = dual_provider_args(&desk.folder, true, &["--usage", "18.0:4.0"]);
    desk.host(0, &extra);
    desk.last_in(&work, json!({}));

    let w = desk.open();
    let mut conn = desk.conn();
    let c_acc = account(&mut conn, "claude", "ClaudePlan");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": c_acc, "cwd": &work, "name": "claude_main"}));

    // 1) Without sending any user message or `rate_limit_event`, `get_usage` immediately populates Claude 5h & Wk quota
    wait_until(|| {
        let u = &conn.session(&sid)["account_usage"];
        u["weekly_remaining_pct"] == 82 && u["short_remaining_pct"] == 96
    });
    let st_ready = conn.session(&sid);
    assert_eq!(st_ready["account_usage"]["weekly_resets_at"], 1_794_902_400);
    assert_eq!(st_ready["account_usage"]["short_resets_at"], 1_794_492_000);

    w.send("load");
    w.until(|u| {
        u["tabs"]["items"].as_array().is_some_and(|ts| ts.iter().any(|t| t["session"] == sid))
            && u["rows"].as_array().is_some_and(|rs| rs.iter().any(|r| r["session"] == sid && r["weekly_remaining_pct"] == 82 && r["short_remaining_pct"] == 96))
    });
    w.click(w.tab_body(&sid));
    let ui0 = w.until(|u| {
        u["selected"] == sid
            && u["sidebar"]["cwd"] == canonical(&work)
            && u["sidebar"]["entries"].as_array().is_some_and(|es| es.iter().any(|e| e["name"] == "Pictures"))
            && u["limits"]["text"] == "Claude 5h:reset Wk:reset"
    });
    assert!(ui0["header"].as_str().unwrap_or("").contains("7d 82% left"), "{}", ui0["header"]);

    // 2) Update simulated `get_usage` state in a turn and verify post-turn `result` refreshes Claude quota automatically
    conn.ok(json!({"op": "input", "session": &sid, "generation": generation, "request_id": "u-upd", "text": "usage:35.0:11.0"}));
    wait_until(|| {
        let u = &conn.session(&sid)["account_usage"];
        u["weekly_remaining_pct"] == 65 && u["short_remaining_pct"] == 89
    });

    // 3) Symlink file `view_cascade.sh` is classified as "file"; clicking it offers to run or show as text
    let entry_of = |u: &Value, name: &str| u["sidebar"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).cloned().unwrap();
    assert_eq!(entry_of(&ui0, "Pictures")["kind"], "dir");
    let script_entry = entry_of(&ui0, "view_cascade.sh");
    assert_eq!(script_entry["kind"], "file");
    w.click(centre(&script_entry["rect"]));
    let menu = w.when(|u| {
        let m = &u["chatmenu"];
        (m["open"] == true && m["items"][0]["rect"].is_array()).then(|| m.clone())
    });
    assert_eq!(menu["items"][0]["label"], "Run in a terminal", "{}", menu["items"]);
    let show_item = menu["items"].as_array().unwrap().iter().find(|i| i["label"] == "Show as text").unwrap();
    w.click(centre(&show_item["rect"]));
    let ui_prev = w.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l.as_str().is_some_and(|s| s.contains("symlink-file-preview-ok")))));
    assert!(ui_prev["panel"]["title"].as_str().unwrap_or("").contains("view_cascade.sh"));
    w.key("Escape");
    w.until(|u| u["panel"].is_null());

    // 4) Clicking symlink directory `Pictures` enters `target_dir` and lists `album_note.txt`
    let ui1 = w.until(|u| u["sidebar"]["entries"].as_array().is_some_and(|es| es.iter().any(|e| e["name"] == "Pictures")));
    w.click(centre(&entry_of(&ui1, "Pictures")["rect"]));
    let ui_in_sym = w.until(|u| {
        u["sidebar"]["cwd"] == canonical(&target_dir) && u["sidebar"]["entries"].as_array().is_some_and(|es| es.iter().any(|e| e["name"] == "album_note.txt"))
    });
    w.click(centre(&entry_of(&ui_in_sym, "album_note.txt")["rect"]));
    w.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l.as_str().is_some_and(|s| s.contains("Inside symlinked Pictures folder!")))));
}

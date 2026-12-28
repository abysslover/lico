//! M09: clean `[call done]` / clipped `[call done` stripping, default-collapsed click-to-expand
//! tool & command cards with distinct indigo-violet palette, and cross-provider `mcp__lico__create`
//! (`Claude` <-> `Codex`, optional `prompt`, optional `scope`) opening visible tabs in `lico gui`.

use lico_stage::accounts::account;
use lico_stage::{centre, wait_until, Desk, Programs};
use serde_json::{json, Value};

fn distinct_bands(u: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for band in u["layout"]["lines"].as_array().into_iter().flatten() {
        if out.last().is_none_or(|prev| prev[2] != band[2]) {
            out.push(band.clone());
        }
    }
    out
}

/// Lines that show the `[call done` marker, excluding user echo lines (`>> `).
fn marked(lines: &[Value]) -> Vec<&str> {
    lines
        .iter()
        .filter_map(Value::as_str)
        .filter(|ln| ln.to_lowercase().contains("[call done") && !ln.starts_with(">> "))
        .collect()
}

fn shown_lines(u: &Value) -> &[Value] {
    u["shown_lines"].as_array().map_or(&[], Vec::as_slice)
}

fn has_line(u: &Value, pred: impl Fn(&str) -> bool) -> bool {
    shown_lines(u).iter().filter_map(Value::as_str).any(pred)
}

fn button(u: &Value, id: &str) -> Value {
    u["toolbar"]["buttons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == id)
        .unwrap_or_else(|| panic!("no toolbar button {id:?}"))
        .clone()
}

#[test]
fn clean_call_done_collapsible_indigo_tool_cards_and_cross_provider_create_tabs() {
    let desk = Desk::new();
    let work = desk.folder.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let args = Programs::new()
        .with(&desk.folder, "claude", &[])
        .with(&desk.folder, "codex", &["--lico-mcp"])
        .args(&desk.folder);
    desk.host(0, &args);
    desk.last_in(&work, json!({}));

    let window = desk.open();
    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "agent_talk": false, "call_tab": false}));
    let acc_claude = account(&mut conn, "claude", "Claude-Main");
    let acc_codex = account(&mut conn, "codex", "Codex-Main");

    let c_made = conn.ok(json!({
        "op": "session.create", "kind": "claude", "account": acc_claude,
        "mode": "auto", "cwd": work, "name": "Claude-L",
    }));
    let (s_claude, g_claude) = (c_made["session"].as_str().unwrap().to_string(), c_made["generation"].as_i64().unwrap());

    let x_made = conn.ok(json!({
        "op": "session.create", "kind": "codex", "account": acc_codex,
        "mode": "auto", "cwd": work, "name": "Codex-L",
    }));
    let (s_codex, g_codex) = (x_made["session"].as_str().unwrap().to_string(), x_made["generation"].as_i64().unwrap());

    window.send("load");
    window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 2));
    window.click(window.tab_body(&s_claude));
    window.until(|u| u["selected"] == s_claude.as_str());

    // 1. Clean `[call done]` and 201-char clipped `[call done` stripping.
    let started = conn.ok(json!({"op": "call.start", "from": s_claude, "to": s_codex}));
    let call_id = started["call"]["call_id"].as_str().unwrap().to_string();

    let weather_201 = concat!(
        "오늘 서울 날씨(2026년 11월 13일, 한국시간): 조회 시점 현재 서울 흐림, 약 12°C입니다. ",
        "오늘 낮 예보는 약 14~17°C, 밤에는 약 10~11°C이며 대체로 흐리겠습니다. ",
        "출처: 날씨 조회 도구(web weather)의 서울 실시간/시간별 예보. ",
        "조회 결과에 원문 URL이 제공되지 않아 출처 링크는 첨부할 수 없습니다. [call done]"
    );
    assert_eq!(weather_201.chars().count(), 201);
    let send_arg_json = json!({"to": "AT_PLACEHOLDER", "text": weather_201})
        .to_string()
        .replace("AT_PLACEHOLDER", r"\u0040Claude-L");
    conn.ok(json!({
        "op": "input", "session": s_codex, "generation": g_codex,
        "request_id": "x-weather", "text": format!("tool:send {send_arg_json}"),
    }));
    wait_until(|| conn.ok(json!({"op": "call.get", "call": call_id}))["call"]["active"] == false);
    let cshow = conn.ok(json!({"op": "call.get", "call": call_id}))["call"].clone();
    assert!(
        !cshow["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["text"].as_str().unwrap_or("").to_lowercase().contains("[call done")),
        "{}",
        cshow["entries"]
    );

    // Switch to Codex-L: default `chat` mode hides `[tool]`, clicking `chat_verbosity` reveals `▸ [tool] mcp__lico__send`.
    window.click(window.tab_body(&s_codex));
    let u_codex_chat = window.until(|u| {
        u["selected"] == s_codex.as_str()
            && u["settings"]["chat_verbosity"].as_str().unwrap_or("chat") == "chat"
            && has_line(u, |ln| ln.contains("오늘 서울 날씨"))
    });
    assert!(!has_line(&u_codex_chat, |ln| ln.contains("[tool]")), "{}", u_codex_chat["shown_lines"]);
    assert!(marked(shown_lines(&u_codex_chat)).is_empty(), "{}", u_codex_chat["shown_lines"]);
    let vbtn = button(&u_codex_chat, "chat_verbosity");
    let tbtn = button(&u_codex_chat, "theme");
    assert!(vbtn["rect"][2].as_f64().unwrap() < tbtn["rect"][0].as_f64().unwrap() && vbtn["icon"] == "chat_only");
    window.click(centre(&vbtn["rect"]));
    let u_codex = window.until(|u| {
        u["settings"]["chat_verbosity"] == "detail"
            && has_line(u, |ln| ln.starts_with("\u{25b8} [tool] mcp__lico__send"))
    });
    assert!(marked(shown_lines(&u_codex)).is_empty(), "{}", u_codex["shown_lines"]);

    // (b) Switch back to Claude-L and emit the 201-char line directly; GUI hides `[call done]` cleanly.
    window.click(window.tab_body(&s_claude));
    window.until(|u| u["selected"] == s_claude.as_str());
    conn.ok(json!({
        "op": "input", "session": s_claude, "generation": g_claude,
        "request_id": "c-weather-201", "text": format!("say:{}", json!([weather_201])),
    }));
    let u_clean = window.until(|u| has_line(u, |ln| ln.contains("오늘 서울 날씨") && !ln.starts_with(">> ")));
    assert!(marked(shown_lines(&u_clean)).is_empty(), "{}", u_clean["shown_lines"]);

    // 2. Default-collapsed (`▸ ...`) tool/command cards + indigo-violet palette + click expand/collapse.
    conn.ok(json!({"op": "input", "session": s_claude, "generation": g_claude, "request_id": "c-fix", "text": "fixture"}));
    let u_folded = window.until(|u| {
        has_line(u, |ln| ln.starts_with("\u{25b8} $ ls -la"))
            && has_line(u, |ln| ln.contains("Done"))
            && distinct_bands(u).len() == shown_lines(u).len()
    });
    assert!(!has_line(&u_folded, |ln| ln.contains("total 8")), "command output hidden while folded");

    let folded_bands = distinct_bands(&u_folded);
    let pill_idx = shown_lines(&u_folded).iter().position(|ln| ln.as_str().unwrap_or("").starts_with("\u{25b8} $ ls -la")).unwrap();
    let prose_idx = shown_lines(&u_folded).iter().position(|ln| ln.as_str().unwrap_or("").contains("I will list the files.")).unwrap();
    let pill_band = &folded_bands[pill_idx];
    let prose_band = &folded_bands[prose_idx];
    let sample_x = (u_folded["layout"]["list_w"].as_f64().unwrap() + 460.0) as i16;
    let pill_rgb = window.display.pixel(sample_x, (pill_band[0].as_f64().unwrap() + 2.0) as i16);
    let prose_rgb = window.display.pixel(sample_x, (prose_band[0].as_f64().unwrap() + 2.0) as i16);
    assert_eq!(pill_rgb, 0x161426, "pill={pill_rgb:#x} prose={prose_rgb:#x}");
    assert_ne!(pill_rgb, prose_rgb);

    // Click the `▸ $ ls -la` pill to expand -> `▾ $ ls -la` + distinct indigo-violet head & body rows.
    let click_x = u_folded["layout"]["list_w"].as_f64().unwrap() + 90.0;
    let click_y = (pill_band[0].as_f64().unwrap() + pill_band[1].as_f64().unwrap()) / 2.0;
    window.click((click_x, click_y));
    let folded_len = shown_lines(&u_folded).len();
    let u_expanded = window.until(|u| {
        has_line(u, |ln| ln.starts_with("\u{25be} $ ls -la"))
            && shown_lines(u).len() > folded_len
            && distinct_bands(u).len() == shown_lines(u).len()
    });
    let exp_bands = distinct_bands(&u_expanded);
    let head_idx = shown_lines(&u_expanded).iter().position(|ln| ln.as_str().unwrap_or("").starts_with("\u{25be} $ ls -la")).unwrap();
    let head_band = &exp_bands[head_idx];
    let body_band = &exp_bands[head_idx + 1];
    assert_eq!(window.display.pixel(sample_x, (head_band[0].as_f64().unwrap() + 2.0) as i16), 0x1D1934);
    assert_eq!(window.display.pixel(sample_x, (body_band[0].as_f64().unwrap() + 2.0) as i16), 0x121020);

    // Click the `▾ $ ls -la` header again -> collapses back to `▸ $ ls -la`.
    window.click((click_x, (head_band[0].as_f64().unwrap() + head_band[1].as_f64().unwrap()) / 2.0));
    window.until(|u| {
        has_line(u, |ln| ln.starts_with("\u{25b8} $ ls -la")) && shown_lines(u).len() == folded_len
    });

    // Toggle `chat_verbosity` back to `chat` -> `$ ls -la` card hides cleanly while prose stays visible.
    let vbtn_detail = button(&window.ui(), "chat_verbosity");
    assert_eq!(vbtn_detail["icon"], "chat_detail");
    assert_eq!(vbtn_detail["active"], true);
    window.click(centre(&vbtn_detail["rect"]));
    window.until(|u| {
        u["settings"]["chat_verbosity"] == "chat"
            && !has_line(u, |ln| ln.contains("$ ls -la"))
            && has_line(u, |ln| ln.contains("Done"))
    });

    // 3. Cross-provider `mcp__lico__create`:
    // (a) Claude-L opens a new empty Codex tab (`kind="codex"`, no `prompt`) -> modal -> Allow -> new tab.
    window.send("clock freeze");
    conn.ok(json!({
        "op": "input", "session": s_claude, "generation": g_claude,
        "request_id": "c-create-codex", "text": r#"tool:create {"kind": "codex", "name": "Codex-New"}"#,
    }));
    window.until(|u| {
        u["approval_bar"].as_str().unwrap_or("").contains("create codex session 'Codex-New'")
            && u["card_seen"] == true
    });
    window.send("clock advance 900");
    let u_modal_c2x = window.until(|u| u["card_ready"] == true);
    assert!(u_modal_c2x["approval_bar"].as_str().unwrap_or("").contains("mode: auto (bypass)"));
    window.click(centre(&u_modal_c2x["layout"]["allow"]));
    window.send("clock run");

    window.until(|u| {
        u["tabs"]["items"].as_array().is_some_and(|ts| ts.iter().any(|t| t["label"].as_str().unwrap_or("").contains("Codex-New")))
    });
    let sessions = conn.ok(json!({"op": "status"}))["sessions"].as_array().cloned().unwrap();
    let codex_new_row = sessions.iter().find(|r| r["name"].as_str().unwrap_or("").contains("Codex-New")).unwrap();
    assert_eq!(codex_new_row["provider"], "codex");
    assert_eq!(codex_new_row["account"], acc_codex.as_str());
    assert_eq!(codex_new_row["mode"], "auto");
    assert!(codex_new_row.get("finished_seq").is_none(), "empty created tab has no completed turn yet");

    // (a2) Sending a greeting to the empty newly-created tab relays Codex-New's plain reply visibly into Claude-L.
    window.send("clock freeze");
    conn.ok(json!({
        "op": "input", "session": s_claude, "generation": g_claude,
        "request_id": "c-ping-codex-new",
        "text": r#"tool:send {"to": "Codex-New", "text": "수신 확인용 인사입니다. 받았음 답장 부탁합니다."}"#,
    }));
    window.until(|u| {
        u["approval_bar"].as_str().unwrap_or("").contains("send to 'Codex-New - made by Claude-L'")
            && u["card_seen"] == true
    });
    window.send("clock advance 900");
    let u_modal_ping = window.until(|u| u["card_ready"] == true);
    window.click(centre(&u_modal_ping["layout"]["allow"]));
    window.send("clock run");

    let u_relayed = window.until(|u| {
        u["selected"] == s_claude.as_str()
            && has_line(u, |ln| ln.starts_with(">> [peer reply from 'Codex-New - made by Claude-L'"))
            && has_line(u, |ln| ln.contains("수신 확인용 인사입니다"))
    });
    let calls = conn.ok(json!({"op": "call.list"}));
    assert!(
        calls["calls"].as_array().unwrap().iter().any(|c| {
            c["title"].as_str().unwrap_or("").contains("Codex-New - made by Claude-L")
                && c["entry_count"].as_u64().unwrap_or(0) >= 2
        }),
        "{calls}"
    );
    assert_eq!(u_relayed["selected"], s_claude.as_str());

    // (b) Codex-L opens a new Global Claude tab WITH initial prompt (`kind="claude"`, `scope="global"`).
    window.send("clock freeze");
    conn.ok(json!({
        "op": "input", "session": s_codex, "generation": g_codex,
        "request_id": "x-create-claude",
        "text": r#"tool:create {"kind": "claude", "scope": "global", "name": "Claude-New", "prompt": "새 Claude 글로벌 대화창 시작"}"#,
    }));
    window.until(|u| {
        u["approval_bar"].as_str().unwrap_or("").contains("create claude session 'Claude-New' in global scope")
            && u["card_seen"] == true
    });
    window.send("clock advance 900");
    let u_modal_x2c = window.until(|u| u["card_ready"] == true);
    window.click(centre(&u_modal_x2c["layout"]["allow"]));
    window.send("clock run");

    let u_tabs4 = window.until(|u| {
        u["tabs"]["items"]
            .as_array()
            .is_some_and(|ts| ts.iter().any(|t| t["label"].as_str().unwrap_or("").contains("Claude-New") && t["global"] == true))
    });
    let claude_new_sid = u_tabs4["tabs"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["label"].as_str().unwrap_or("").contains("Claude-New"))
        .unwrap()["session"]
        .as_str()
        .unwrap()
        .to_string();
    window.click(window.tab_body(&claude_new_sid));
    let u_claude_new = window.until(|u| {
        u["selected"] == claude_new_sid.as_str() && has_line(u, |ln| ln.contains("새 Claude 글로벌 대화창 시작"))
    });
    let sessions = conn.ok(json!({"op": "status"}))["sessions"].as_array().cloned().unwrap();
    let claude_new_row = sessions.iter().find(|r| r["name"].as_str().unwrap_or("").contains("Claude-New")).unwrap();
    assert_eq!(claude_new_row["mode"], "auto");
    assert!(u_claude_new["header"].as_str().unwrap_or("").contains("mode: auto (permissions skipped)"));
    assert_eq!(u_claude_new["tabs"]["items"].as_array().unwrap().len(), 4);
}

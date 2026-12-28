//! M07-P01: maximized product window launch, dedicated Global general sessions, multi-session horizontal tab bar, and color-coded per-session telemetry bar (Model/Effort, live Tokens in/out,
//! 5h & Weekly quota with reset countdown, and CWD/Global scope).

use lico_stage::accounts::account;
use lico_stage::menus::{SESSION, VIEW};
use lico_stage::protocol;
use lico_stage::{centre, new_session, wait_until, Desk, Programs};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;

fn step_title(panel: &Value) -> &str {
    panel["form"]["wizard"]["title"].as_str().unwrap_or("")
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn limit_pairs(entry: &Value) -> Vec<(String, String)> {
    entry["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_str().unwrap().split(' ').next().unwrap().to_string(), p[1].as_str().unwrap().to_string()))
        .collect()
}

#[test]
fn maximized_launch_global_sessions_top_tabs_and_live_telemetry_bar() {
    let desk = Desk::new();
    let root = desk.folder.path().canonicalize().unwrap();
    let proj = root.join("workbench-repo");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::set_permissions(&proj, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::write(proj.join("README.md"), "# Workbench Repo\n").unwrap();
    let log_dir = root.join("logs");

    let mut args = Programs::new().with(&desk.folder, "claude", &[]).with(&desk.folder, "codex", &[]).args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let a_claude = account(&mut conn, "claude", "ClaudeMain");
    let a_codex = account(&mut conn, "codex", "CodexMain");
    let opts = conn.call(json!({"op": "session.options"}));
    let effort = opts["efforts"].as_array().and_then(|a| a.last()).and_then(Value::as_str).map(str::to_string);
    let mut create_claude = json!({"account": a_claude, "mode": "auto", "cwd": &proj, "name": "Pri-Lico"});
    if let Some(ref eff) = effort {
        create_claude["effort"] = json!(eff);
    }
    let (s_claude, g_claude) = new_session(&mut conn, "claude", create_claude);
    let (s_codex, g_codex) = new_session(&mut conn, "codex", json!({"account": a_codex, "mode": "auto", "cwd": &proj, "name": "CodexWorker"}));

    let w = desk.open();
    conn.ok(json!({"op": "settings.set", "goes_on": false}));
    w.send("load");

    // 1. Maximized launch requested by default on `lico gui` + top tab bar visible
    let u0 = w.until(|u| u["tabs"]["shown"] == true && u["tabs"]["items"].as_array().is_some_and(|ts| ts.len() == 2));
    assert_eq!(u0["layout"]["maximized_requested"], true);
    let st0 = conn.call(json!({"op": "status"}));
    assert!(protocol::reply("status", &st0).is_empty());
    let claude_st0 = st0["sessions"].as_array().unwrap().iter().find(|s| s["session"] == s_claude).unwrap();
    assert!(claude_st0.get("tokens").is_none());

    // 2. Create a dedicated Bot session via the Session menu (the tab row has no `+G` any more)
    assert!(u0["tabs"].get("new_global_rect").is_none());
    w.menu_click(SESSION, "New Bot session");
    let uf = w.until(|u| step_title(&u["panel"]) == "New Bot session - step 1 of 3 - Choose" && u["panel"]["form"]["wizard"]["home"] == true);
    assert_eq!(uf["panel"]["form"]["folder"], "");
    assert_eq!(uf["telemetry"]["shown"], false);

    w.key("shift+Return");
    let us = w.until(|u| u["panel"]["form"]["wizard"]["page"] == 1);
    assert!(us["panel"]["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("Bot session"))));
    w.key("Return");
    w.until(|u| u["panel"]["form"]["wizard"]["page"] == 2);
    w.key("Return");
    let ug = w.until(|u| {
        u["panel"].is_null() && u["tabs"]["items"].as_array().is_some_and(|ts| ts.len() == 3) && u["telemetry"]["shown"] == true && u["telemetry"]["global"] == true
    });
    let s_global = ug["selected"].as_str().unwrap().to_string();
    assert!(s_global != s_claude && s_global != s_codex);
    let global_tab = ug["tabs"]["items"].as_array().unwrap().iter().find(|t| t["session"] == s_global).unwrap();
    assert!(global_tab["global"] == true && global_tab["picture"] == "bot");
    assert!(ug["telemetry"]["cwd_text"] == "" && ug["telemetry"]["cwd_rect"].is_null());
    assert_eq!(ug["telemetry"]["tokens_text"], "Tok: in:-- out:--");
    assert!(ug["telemetry"]["context_text"] == "Ctx:--" && ug["telemetry"]["context_level"] == "unknown");

    // 3. Emit live token + quota events on Claude & Codex sessions and verify telemetry bar
    conn.ok(json!({"op": "input", "session": &s_claude, "generation": g_claude, "request_id": "tok-c1", "text": "tokens:1200:85:94500:200000"}));
    wait_until(|| conn.session(&s_claude)["activity"] == "idle");
    conn.ok(json!({"op": "input", "session": &s_claude, "generation": g_claude, "request_id": "rl-c1", "text": "ratelimit:0.22:0.07"}));
    wait_until(|| {
        let s = conn.session(&s_claude);
        s["activity"] == "idle" && s["account_usage"]["weekly_remaining_pct"] == 78
    });

    conn.ok(json!({"op": "input", "session": &s_codex, "generation": g_codex, "request_id": "tok-x1", "text": "tokens:2510000:4200:250000:272000"}));
    wait_until(|| conn.session(&s_codex)["activity"] == "idle");
    conn.ok(json!({"op": "input", "session": &s_codex, "generation": g_codex, "request_id": "rl-x1", "text": "ratelimit:92:15"}));
    wait_until(|| {
        let s = conn.session(&s_codex);
        s["activity"] == "idle" && s["account_usage"]["weekly_remaining_pct"] == 8
    });

    let st1 = conn.call(json!({"op": "status"}));
    assert!(protocol::reply("status", &st1).is_empty());
    let by_id = |id: &str| st1["sessions"].as_array().unwrap().iter().find(|s| s["session"] == id).unwrap();
    assert_eq!(by_id(&s_claude)["tokens"], json!({"input": 95_700, "output": 85}));
    assert_eq!(by_id(&s_codex)["tokens"], json!({"input": 2_510_000, "output": 4_200}));
    assert_eq!(by_id(&s_claude)["context"], json!({"used": 95_700, "size": 200_000}));
    assert_eq!(by_id(&s_codex)["context"], json!({"used": 250_000, "size": 272_000}));

    // Open About panel, then click Claude tab directly -> closes panel & switches to Claude
    w.key("alt+m");
    let mh = w.until(|u| u["menu"]["open"] == 4 && u["menu"]["items"].as_array().is_some_and(|is| !is.is_empty()));
    let about_item = mh["menu"]["items"].as_array().unwrap().iter().find(|i| i["label"].as_str().is_some_and(|l| l.contains("About"))).unwrap();
    w.click(centre(&about_item["rect"]));
    w.until(|u| u["panel"]["title"] == "About Lico");

    w.click(centre(&w.tab(&s_claude)["rect"]));
    let uc = w.until(|u| {
        u["panel"].is_null()
            && u["selected"] == s_claude
            && u["telemetry"]["shown"] == true
            && u["telemetry"]["tokens_text"].as_str().is_some_and(|t| t.contains("95.7k"))
    });
    assert_eq!(uc["telemetry"]["tokens"], json!({"input": 95_700, "output": 85}));
    assert_eq!(uc["telemetry"]["tokens_text"], "Tok: in:95.7k out:85");
    assert!(uc["telemetry"]["context_text"] == "Ctx:48% (95.7k/200k)" && uc["telemetry"]["context_level"] == "ok");
    let limits: BTreeMap<String, Vec<(String, String)>> = uc["limits"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["who"].as_str().unwrap().to_string(), limit_pairs(entry)))
        .collect();
    assert_eq!(limits.get("Claude").map(Vec::as_slice), Some(&[("5h:93%".into(), "ok".into()), ("Wk:78%".into(), "ok".into())][..]), "{limits:?}");
    assert_eq!(limits.get("Codex").map(Vec::as_slice), Some(&[("5h:85%".into(), "ok".into()), ("Wk:8%".into(), "critical".into())][..]), "{limits:?}");
    assert!(uc["telemetry"]["cwd_text"] == "" && uc["telemetry"]["cwd_rect"].is_null());
    assert_eq!(uc["path_bar"]["text"], proj.to_str().unwrap(), "{}", uc["path_bar"]);
    if let Some(ref eff) = effort {
        let cap = format!("({})", capitalize(eff));
        assert!(uc["telemetry"]["model_text"].as_str().unwrap_or("").contains(&cap), "{}", uc["telemetry"]["model_text"]);
    }

    // M31-P16: a click on the number of the background tasks says what they are, over the strip; Esc hides that and nothing else
    let g_now = conn.session(&s_claude)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": &s_claude, "generation": g_now, "request_id": "bg", "text": "bg:2"}));
    let known = w.until(|u| u["tasks"]["button"].is_array() && u["telemetry"]["status_text"].as_str().is_some_and(|s| s.contains("BG: 2")));
    w.click(centre(&known["tasks"]["button"]));
    let opened = w.until(|u| u["tasks"]["open"] == true && u["tasks"]["rows"].as_array().is_some_and(|rs| rs.len() == 2));
    assert!(
        opened["tasks"]["rows"].as_array().unwrap().iter().all(|r| r.as_str().is_some_and(|s| s.starts_with("command | runs ") && s.ends_with(" | wait"))),
        "{}",
        opened["tasks"]
    );
    assert!(opened["tasks"]["rect"][3].as_f64().unwrap() <= opened["telemetry"]["rect"][1].as_f64().unwrap(), "the strip stays in sight");
    w.key("Escape");
    let closed_tasks = w.until(|u| u["tasks"]["open"] == false);
    assert_eq!(closed_tasks["selected"], s_claude);

    // Switch to Codex tab and check critical quota level + M-scale token formatting
    w.click(centre(&w.tab(&s_codex)["rect"]));
    let ux = w.until(|u| u["selected"] == s_codex && u["telemetry"]["tokens_text"].as_str().is_some_and(|t| t.contains("2.51M")));
    assert_eq!(ux["telemetry"]["tokens_text"], "Tok: in:2.51M out:4.2k");
    assert!(ux["telemetry"]["context_text"] == "Ctx:92% (250k/272k)" && ux["telemetry"]["context_level"] == "critical");
    w.until(|u| u["panel"]["title"] == "Reset session");
    w.key("n");
    w.until(|u| u["panel"].is_null());
    assert_eq!(ux["limits"]["text"], uc["limits"]["text"], "it is about the accounts: another conversation changes nothing");

    // M27-P04: the strip's folder segment is gone; View menu `Working directory files` opens files at `proj`
    assert!(ux["telemetry"]["cwd_rect"].is_null());
    w.menu_click(VIEW, "Working directory files");
    let ufiles = w.until(|u| u["panel"]["files"]["cwd"] == proj.to_str().unwrap());
    assert!(ufiles["panel"]["files"]["entries"].as_array().unwrap().iter().any(|e| e["name"] == "README.md"));

    // Clicking `×` on blank 0-turn Global tab purges it cleanly; clicking `×` on conversation-bearing Codex tab disconnects & hides it
    w.click(centre(&w.tab(&s_global)["close_rect"]));
    wait_until(|| conn.call(json!({"op": "status"}))["sessions"].as_array().is_some_and(|ss| ss.iter().all(|s| s["session"] != s_global)));
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|ts| ts.iter().all(|t| t["session"] != s_global)));

    w.click(centre(&w.tab(&s_codex)["close_rect"]));
    wait_until(|| {
        let st = conn.session(&s_codex);
        st["state"] == "disconnected" && st["tab_closed"] == true
    });
}

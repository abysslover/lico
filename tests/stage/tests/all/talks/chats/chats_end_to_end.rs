//! End-to-end Chats flow in one window: the three tabs are Directories, Chats and Bots; the Chats tab and `lico chat latest` agree on the latest chat; one click on its card
//! resumes it in a new tab with its transcript and marks it open in Chats; the old `session.past` operation is an ordinary `unknown_op`.

use lico_stage::agy::own;
use lico_stage::{accounts, argv, centre, claude_args, lines, new_session, seeds, wait_for, wait_until, Desk};
use serde_json::{json, Value};

use crate::talks::common::{path, place};

#[test]
fn the_chats_tab_and_the_command_agree_and_one_click_resume_opens_the_latest_chat() {
    let desk = Desk::new();
    let proj = place(&desk.folder, "proj-e2e");
    let log_dir = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.set("LANG", "C.UTF-8");
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = accounts::account(&mut conn, "claude", "ClaudeWork");
    let home = desk.state().join("accounts").join(&acc).join("claude");
    seeds::claude(&home, "proj-e2e", own("cl-e2e-old"), path(&proj), "Older e2e task", "older answer", 1_760_000_100);
    seeds::claude(&home, "proj-e2e", own("cl-e2e-new"), path(&proj), "Newest e2e task", "newest answer", 1_760_000_900);
    let _here = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": proj, "name": "Here"}));

    let w = desk.open();
    w.send("load");
    let u0 = w.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1) && u["sidebar"]["shown"] == true);
    let first_sid = u0["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
    w.click(w.tab_body(&first_sid));
    w.until(|u| u["sidebar"]["cwd"] == path(&proj));

    // 1. the three tabs and what the Chats tab lists
    let sb = w.ui()["sidebar"].clone();
    assert_eq!(sb["tab_labels"], json!(["Directories", "Chats", "Bots"]));
    w.click(centre(&sb["chats_tab_rect"]));
    let listed = wait_for(|| {
        let s = w.ui()["sidebar"].clone();
        (s["tab"] == "chats" && s["chats_loading"] == false && s["chats_total"].as_u64().unwrap_or(0) >= 2).then_some(s)
    });
    let ids: Vec<&str> = listed["chats_entries"].as_array().unwrap().iter().filter_map(|e| e["provider_session"].as_str()).filter(|id| id.starts_with("cl-e2e")).collect();
    assert_eq!(ids, [own("cl-e2e-new"), own("cl-e2e-old")], "{listed}");
    w.click(centre(&listed["dir_tab_rect"]));
    w.until(|u| u["sidebar"]["tab"] == "directories");

    // 2. `lico chat latest` agrees on the newest chat that has a transcript
    let out = desk.cli(&["chat", "latest", "--cwd", path(&proj), "--account", &acc]);
    assert!(out.status.success(), "{out:?}");
    let latest: Value = serde_json::from_slice(&out.stdout).unwrap();
    let latest_ids: Vec<&str> = latest["items"].as_array().unwrap().iter().filter_map(|i| i["provider_session"].as_str()).collect();
    assert!(latest_ids == [own("cl-e2e-new")] && latest["items"][0]["turns"] == 2, "{latest}");

    // 3. one click on the card resumes it in a new tab whose transcript is that chat
    let chats_tab = w.ui()["sidebar"]["chats_tab_rect"].clone();
    w.click(centre(&chats_tab));
    let card = wait_for(|| {
        w.ui()["sidebar"]["chats_entries"]
            .as_array()?
            .iter()
            .find(|e| e["provider_session"] == own("cl-e2e-new") && e["rect"].is_array())
            .cloned()
    });
    assert!(card["title"].as_str().unwrap_or("").contains("Newest e2e task"), "{card}");
    let before = argv(&desk.folder, "claude").len();
    w.click(centre(&card["rect"]));
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 2));
    wait_until(|| {
        let all = argv(&desk.folder, "claude");
        all.len() == before + 1 && all.last().is_some_and(|a| a.iter().any(|s| s == own("cl-e2e-new")))
    });
    let opened = w.ui()["tabs"]["items"].as_array().unwrap().iter().find(|t| t["session"] != first_sid).unwrap()["session"].as_str().unwrap().to_string();
    wait_until(|| lines(&log_dir, &opened).iter().any(|r| r.contains(">> Newest e2e task")));

    // 4. the Chats tab now shows that chat as open, and `session.past` is an ordinary unknown_op
    let chats_tab = w.ui()["sidebar"]["chats_tab_rect"].clone();
    w.click(centre(&chats_tab));
    let again = wait_for(|| {
        let s = w.ui()["sidebar"].clone();
        let has_open = s["chats_entries"].as_array()?.iter().any(|e| e["provider_session"] == own("cl-e2e-new") && e["open_session"] == opened);
        (s["tab"] == "chats" && s["chats_loading"] == false && has_open).then_some(s)
    });
    assert_eq!(again["tab"], "chats");
    let gone = conn.call(json!({"op": "session.past", "global": true}));
    assert!(gone["ok"] == 0 && gone["error"] == "unknown_op", "{gone}");
}

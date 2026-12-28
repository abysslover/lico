//! In the window, the Chats tab marks a chat another program is writing, clicking its card refuses Resume with a header message (no tab or start), the host refuses
//! `resume_latest`, New stays allowed, and an empty-account `resume_latest` hints where the folder's other chats are without leaking titles.

use lico_stage::agy::own;
use lico_stage::{accounts, argv, centre, claude_args, new_session, seeds, wait_for, wait_until, Desk};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::talks::another_program::fake_claude;
use crate::talks::common::{path, place};

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn the_window_marks_a_live_chat_refuses_its_resume_allows_new_and_hints_where_the_other_chats_are() {
    let desk = Desk::new();
    let proj = place(&desk.folder, "proj-alpha");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.set("LANG", "C.UTF-8");

    // "Claude Code in another terminal", in the project folder (killed automatically on drop).
    let _terminal = fake_claude(&desk.folder, &proj, &[]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let work = accounts::account(&mut conn, "claude", "ClaudeWork");
    let empty = accounts::account(&mut conn, "claude", "EmptyOne");
    let home = desk.state().join("accounts").join(&work).join("claude");
    seeds::claude(&home, "p", own("cl-live"), path(&proj), "chat that another terminal writes", "answer", now_secs());
    seeds::claude(&home, "p", own("cl-closed"), path(&proj), "chat that is closed", "answer", 1_760_000_100);
    seeds::claude(&desk.folder.join("home/.claude"), "p", own("cl-native"), path(&proj), "chat of the default home", "answer", 1_760_000_050);
    let _here = new_session(&mut conn, "claude", json!({"account": work, "mode": "auto", "cwd": proj, "name": "Here"}));

    let w = desk.open();
    w.send("load");
    let u = w.until(|x| x["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1) && x["sidebar"]["shown"] == true);
    let tab_sid = u["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
    w.click(w.tab_body(&tab_sid));
    w.until(|x| x["sidebar"]["cwd"] == path(&proj) && x["sidebar"]["parent"].is_string());
    assert!(w.ui()["sidebar"].get("native_prompt").is_none());

    // the Chats tab marks the chat that is being written, not the closed one
    let chats_tab = w.ui()["sidebar"]["chats_tab_rect"].clone();
    w.click(centre(&chats_tab));
    let listed = wait_for(|| {
        let s = w.ui()["sidebar"].clone();
        (s["tab"] == "chats" && s["chats_loading"] == false && s["chats_total"].as_u64().unwrap_or(0) >= 2).then_some(s)
    });
    let by_id: HashMap<&str, &Value> = listed["chats_entries"].as_array().unwrap().iter().filter_map(|e| Some((e["provider_session"].as_str()?, e))).collect();
    assert!(by_id[own("cl-live")]["running_elsewhere"] == true && by_id[own("cl-closed")]["running_elsewhere"] == false, "{by_id:?}");

    // clicking the live card is refused in the window (no tab, no start, reason in header)
    let live_card = by_id[own("cl-live")];
    assert!(live_card["title"].as_str().unwrap_or("").contains("chat that another terminal writes"), "{live_card}");
    let before_tabs = w.ui()["tabs"]["items"].as_array().unwrap().len();
    let before_starts = argv(&desk.folder, "claude").len();
    w.click(centre(&live_card["rect"]));
    w.until(|x| x["header"].as_str().is_some_and(|h| h.contains("running in another terminal; it cannot be resumed from here")));
    assert_eq!(w.ui()["tabs"]["items"].as_array().unwrap().len(), before_tabs, "nothing was started");
    assert_eq!(argv(&desk.folder, "claude").len(), before_starts, "nothing was started");

    // the host refuses resume_latest, while New stays allowed
    assert_eq!(
        conn.refused(json!({"op": "session.create", "kind": "claude", "account": work, "cwd": proj, "mode": "auto", "resume_latest": true})),
        "chat_running_elsewhere"
    );
    assert_eq!(w.ui()["tabs"]["items"].as_array().unwrap().len(), before_tabs);
    assert_eq!(argv(&desk.folder, "claude").len(), before_starts);

    conn.ok(json!({"op": "session.create", "kind": "claude", "account": work, "cwd": proj, "mode": "auto"}));
    w.until(|x| x["tabs"]["items"].as_array().is_some_and(|t| t.len() == before_tabs + 1));
    wait_until(|| argv(&desk.folder, "claude").len() == before_starts + 1);
    let last_argv = argv(&desk.folder, "claude").pop().unwrap();
    assert!(!last_argv.iter().any(|a| a == "--resume"), "{last_argv:?}");

    // an account without a chat here gets a new session and a count-only hint of where the other chats are
    let hinted = conn.ok(json!({"op": "session.create", "kind": "claude", "account": empty, "cwd": proj, "mode": "auto", "resume_latest": true}));
    assert_eq!(hinted["resumed"], false, "{hinted}");
    let note = hinted["note"].as_str().unwrap();
    assert!(
        note.contains("3 chats of this folder exist under other accounts or homes (")
            && note.contains("ClaudeWork: 2")
            && note.contains("Native (~/.claude): 1"),
        "{note}"
    );
    assert!(!note.contains("chat of the default home"), "counts only, no title: {note}");
}

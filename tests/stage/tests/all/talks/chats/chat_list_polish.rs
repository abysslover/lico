//! A Chats card says when a chat was last written (a short time in an age-based colour), gives the full width to its one-line title, draws provider and state as pictures,
//! shows full details in the hint row on hover, and never asks about `Native (~/.claude)`.

use lico_stage::agy::own;
use lico_stage::{accounts, centre, claude_args, new_session, seeds, wait_for, Desk};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::talks::another_program::fake_claude;
use crate::talks::common::{path, place};

const LIVE_TITLE: &str = "Refactor the billing exporter so that the nightly job can be resumed";

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn the_list_says_when_each_chat_was_written_shows_a_live_chats_title_and_names_no_native_home() {
    let desk = Desk::new();
    let proj = place(&desk.folder, "proj-alpha");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.set("LANG", "C.UTF-8");
    desk.host(0, &args);

    let mut conn = desk.conn();
    let work = accounts::account(&mut conn, "claude", "ClaudeWork");
    let home = desk.state().join("accounts").join(&work).join("claude");
    let now = now_secs();
    seeds::claude(&home, "p", own("cl-live"), path(&proj), LIVE_TITLE, "answer", now - 90);
    seeds::claude(&home, "p", own("cl-closed"), path(&proj), "Chat that is closed", "answer", now - 7_200);
    let native = desk.folder.join("home/.claude");
    for (n, (title, age)) in [("Fix the flaky test in the picture paste", 600u64), ("Explain the build id hash", 3 * 3_600), ("Rename the sidebar groups", 2 * 86_400)].into_iter().enumerate() {
        seeds::claude(&native, "p", own(&format!("cl-native{n}")), path(&proj), title, "answer", now - age);
    }
    let _here = new_session(&mut conn, "claude", json!({"account": work, "mode": "auto", "cwd": proj, "name": "Here"}));

    // "Claude Code in another terminal" that continues `cl-live` (dropped automatically on scope exit).
    let _writer = fake_claude(&desk.folder, desk.folder.path(), &["--resume", own("cl-live")]);

    let w = desk.open();
    w.send("load");
    let u = w.until(|x| x["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1) && x["sidebar"]["shown"] == true);
    let tab_sid = u["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
    w.click(w.tab_body(&tab_sid));
    w.until(|x| x["sidebar"]["cwd"] == path(&proj) && x["sidebar"]["parent"].is_string());
    assert!(w.ui()["sidebar"].get("native_prompt").is_none());

    let chats_tab = w.ui()["sidebar"]["chats_tab_rect"].clone();
    w.click(centre(&chats_tab));
    let listed = wait_for(|| {
        let s = w.ui()["sidebar"].clone();
        (s["tab"] == "chats" && s["chats_loading"] == false && s["chats_total"].as_u64().unwrap_or(0) >= 6).then_some(s)
    });
    let entries = listed["chats_entries"].as_array().unwrap();
    assert!(!entries.is_empty(), "{listed}");
    let by_id: HashMap<&str, &Value> = entries.iter().filter_map(|e| Some((e["provider_session"].as_str()?, e))).collect();

    let live = by_id[own("cl-live")];
    assert!(live["running_elsewhere"] == true && live["state"] == "none" && live["icon"] == "claude", "{live}");
    assert!(matches!(live["age"].as_str(), Some("1m" | "2m")) && live["age_class"] == "fresh", "{live}");
    let shown = live["title_shown"].as_str().unwrap();
    assert!(shown.starts_with("Refactor the billing"), "{live}");
    assert!(LIVE_TITLE.starts_with(shown.trim_end_matches('\u{2026}')), "{live}");
    assert!(live.get("folder_shown").is_none() && live.get("title_line2").is_none(), "a card is one line: {live}");

    for (sid, age, klass) in [(own("cl-native0"), "10m", "fresh"), (own("cl-native1"), "3h", "today"), (own("cl-native2"), "2d", "week")] {
        let card = by_id[sid];
        assert!(card["age"] == age && card["age_class"] == klass && card["state"] == "none" && card.get("memory") == Some(&Value::Null), "{card}");
        assert_eq!(card["icon"], "claude", "{card}");
    }
    let closed = by_id[own("cl-closed")];
    assert!(closed["age"] == "2h" && closed["age_class"] == "today" && closed["state"] == "none", "{closed}");

    let here = entries.iter().find(|e| e["open_session"].is_string()).expect("open session card");
    assert!(here["state"] == "open" && here["memory"] == "ok" && here["icon"] == "claude", "{here}");

    // no card has a letter or a word of state any more: only the title and the time are text
    assert!(entries.iter().all(|e| ["pill", "pill_line", "sub"].iter().all(|k| e.get(*k).is_none())), "{}", entries[0]);

    // the hint row says all of it for the card under the pointer
    w.point(centre(&live["rect"]));
    let hint = wait_for(|| {
        let h = w.ui()["hint"].as_str()?.to_string();
        h.contains("billing exporter").then_some(h)
    });
    assert!(
        (hint.contains("1m ago") || hint.contains("2m ago"))
            && hint.contains("written by another program")
            && hint.contains("ClaudeWork")
            && hint.contains(&format!("#{}", &own("cl-live")[..8])),
        "{hint}"
    );
    w.point(centre(&here["rect"]));
    let hint = wait_for(|| {
        let h = w.ui()["hint"].as_str()?.to_string();
        h.contains("open").then_some(h)
    });
    assert!(hint.contains(" / open"), "{hint}");
}

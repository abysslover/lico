//! The left sidebar has three tabs (Directories, Chats, Bots; no Calls, no Global/Home labels), prefetches Chats on start with scope `all`, names each card's folder
//! (or `lico://bots` for a global session), moves Directories on card click without reordering the list, and selects `global_scope` when clicking a Bots card.

use lico_stage::agy::own;
use lico_stage::{accounts, centre, claude_args, seeds, wait_for, Desk};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::talks::common::{path, place};

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn two_tabs_a_home_pill_and_one_list_of_every_session_whose_cards_name_their_folder_and_whose_click_goes_there() {
    let desk = Desk::new();
    let proj_a = place(&desk.folder, "proj-alpha");
    let proj_b = place(&desk.folder, "proj-beta");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.set("LANG", "C.UTF-8");
    desk.host(0, &args);

    let mut conn = desk.conn();
    let work = accounts::account(&mut conn, "claude", "ClaudeWork");
    let state = desk.state();
    let home = state.join("accounts").join(&work).join("claude");
    let workspace = state.join("workspaces/sanon1");
    seeds::private_folder(&workspace);
    let workspace = workspace.canonicalize().unwrap();
    let now = now_secs();
    seeds::claude(&home, "p-alpha", own("cl-alpha"), path(&proj_a), "alpha question", "answer", now - 1_200);
    seeds::claude(&home, "p-beta", own("cl-beta"), path(&proj_b), "beta question", "answer", now - 900);
    seeds::claude(&home, "workspaces", own("cl-home"), path(&workspace), "home question", "answer", now - 600);

    let w = desk.open();
    w.send("load");

    // the list is fetched when the window starts: the tab is not even open and the list is there
    let s = wait_for(|| {
        let s = w.ui()["sidebar"].clone();
        (s["shown"] == true && s["tab"] == "directories" && s["chats_total"].as_u64().unwrap_or(0) >= 3).then_some(s)
    });
    assert!(s["chats_load_count"].as_u64().unwrap_or(0) >= 1 && s["chats_loading"] == false, "{s}");

    // three tabs (Directories, Chats, Bots), no Calls, no Bots pill on Directories, no Global/Home label, no native_prompt
    assert_eq!(s["tab_labels"], json!(["Directories", "Chats", "Bots"]), "{}", s["tab_labels"]);
    assert!(s["calls_tab_rect"].is_null() && s.get("call_entries").is_none() && s.get("call_peer_starters").is_none(), "{s}");
    assert!(s["home_label"].is_null() && s["global_rect"].is_null() && !s["bots_tab_rect"].is_null(), "{s}");
    let joined: String = s["tab_labels"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
    assert!(!joined.contains("Global") && !joined.contains("Home"), "{joined}");
    assert!(s.get("native_prompt").is_none(), "the question about the provider's own home is gone");

    w.click(centre(&s["chats_tab_rect"]));
    let listed = wait_for(|| {
        let x = w.ui()["sidebar"].clone();
        (x["tab"] == "chats" && x["chats_loading"] == false && x["chats_entries"].as_array().is_some_and(|e| e.len() == 3)).then_some(x)
    });
    assert!(listed["chats_scope"] == "all" && listed["chats_total"] == 3, "{listed}");
    let entries = listed["chats_entries"].as_array().unwrap();
    let order: Vec<&str> = entries.iter().filter_map(|e| e["provider_session"].as_str()).collect();
    assert_eq!(order, [own("cl-home"), own("cl-beta"), own("cl-alpha")], "newest first, every folder in one list");

    let by_id: HashMap<&str, &Value> = entries.iter().map(|e| (e["provider_session"].as_str().unwrap(), e)).collect();
    assert!(by_id[own("cl-home")]["age"] == "10m" && by_id[own("cl-home")]["folder"] == "lico://bots", "{}", by_id[own("cl-home")]);
    assert!(by_id[own("cl-beta")]["age"] == "15m" && by_id[own("cl-beta")]["folder"].as_str().is_some_and(|f| f.ends_with("proj-beta")), "{}", by_id[own("cl-beta")]);
    assert!(by_id[own("cl-alpha")]["age"] == "20m" && by_id[own("cl-alpha")]["folder"].as_str().is_some_and(|f| f.ends_with("proj-alpha")), "{}", by_id[own("cl-alpha")]);
    assert!(listed["global_rect"].is_null(), "the scope rows of the old tab are gone from Chats");

    // a click goes to the card's folder at once, and the list does not change with the folder
    w.click(centre(&by_id[own("cl-beta")]["rect"]));
    let there = wait_for(|| {
        let x = w.ui()["sidebar"].clone();
        (x["cwd"] == path(&proj_b) && x["global_scope"] == false).then_some(x)
    });
    assert!(there["chats_total"] == 3 && there["chats_scope"] == "all", "{there}");

    let last_rect = w.ui()["sidebar"]["chats_entries"].as_array().unwrap().last().unwrap()["rect"].clone();
    w.click(centre(&last_rect)); // cl-alpha, the oldest, last in the list
    w.until(|u| u["sidebar"]["cwd"] == path(&proj_a) && u["sidebar"]["global_scope"] == false);

    // a chat that is only opened keeps its place, also when the next list comes: nothing was said in it
    w.until(|u| {
        u["sidebar"]["chats_entries"]
            .as_array()
            .is_some_and(|arr| arr.iter().filter(|e| e["open_session"].is_string()).count() == 2)
    });
    let after_entries = w.ui()["sidebar"]["chats_entries"].clone();
    let after_order: Vec<&str> = after_entries.as_array().unwrap().iter().filter_map(|e| e["provider_session"].as_str()).collect();
    assert_eq!(after_order, [own("cl-home"), own("cl-beta"), own("cl-alpha")], "{after_entries}");

    let home_rect = after_entries.as_array().unwrap().iter().find(|e| e["provider_session"] == own("cl-home")).unwrap()["rect"].clone();
    w.click(centre(&home_rect));
    let home_sb = wait_for(|| {
        let x = w.ui()["sidebar"].clone();
        (x["global_scope"] == true && x["global_highlighted"] == true).then_some(x)
    });
    assert!(home_sb["chats_total"] == 3 && home_sb["chats_scope"] == "all", "{home_sb}");
}

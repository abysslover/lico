//! The browser remembers the pages it has shown in owner-only `browser_pages.json`, Chats lists them, a click reopens one, the More menu reopens a closed tab and clears the list,
//! local tabs are never remembered, and `session.chats` with `pages: true` merges them in one list.

use lico_stage::{accounts, centre, claude_args, host, menus, protocol, seeds, wait_for, wait_until, Conn, Desk, Folder, Start, Window};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::talks::common::{mode, path, place};

fn pages_file(desk: &Desk) -> PathBuf {
    desk.state().join("browser_pages.json")
}

fn remembered(desk: &Desk) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(pages_file(desk)) else { return Vec::new() };
    let Ok(val) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    val["pages"].as_array().into_iter().flatten().filter_map(|p| p["address"].as_str().map(str::to_string)).collect()
}

fn painted(w: &Window, tab: &str) {
    w.until(|u| {
        u["browser"]["tabs"]
            .as_array()
            .is_some_and(|tabs| tabs.iter().any(|t| t["id"] == tab && t["decoded"] == true && t["painted"].as_u64().unwrap_or(0) >= 1))
    });
}

fn go_to(w: &Window, text: &str) {
    w.key("ctrl+l");
    w.key("ctrl+u");
    w.type_text(text);
    w.key("Return");
}

fn page_cards(w: &Window) -> Vec<Value> {
    let s = w.ui()["sidebar"].clone();
    let mut loads = 0;
    if s["tab"] != "chats" {
        loads = s["chats_load_count"].as_u64().unwrap_or(0);
        w.click(centre(&s["chats_tab_rect"])); // it fetches the list again
    }
    wait_for(|| {
        let s = w.ui()["sidebar"].clone();
        if s["chats_loading"] != false || s["chats_load_count"].as_u64().unwrap_or(0) <= loads {
            return None;
        }
        let cards: Vec<Value> = s["chats_entries"].as_array()?.iter().filter(|e| e["provider"] == "browser").cloned().collect();
        (!cards.is_empty()).then_some(cards)
    })
}

fn close_tabs(w: &Window, conn: &mut Conn) {
    let left = conn.ok(json!({"op": "browser.list"}))["tabs"].as_array().unwrap().len();
    for n in (0..left).rev() {
        w.key("ctrl+w");
        wait_until(|| conn.ok(json!({"op": "browser.list"}))["tabs"].as_array().unwrap().len() == n);
    }
}

fn wait_next_second() {
    let start = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    wait_until(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() > start);
}

#[test]
fn a_page_that_loaded_is_remembered_listed_in_chats_reopened_by_a_click_and_by_the_menu_and_cleared() {
    let desk = Desk::new();
    desk.fake_engine();
    let w = desk.open();
    let mut conn = desk.conn();

    let tab = w.open_page("pages.test/one", false);
    painted(&w, &tab);
    wait_until(|| remembered(&desk) == ["https://pages.test/one"]);
    assert_eq!(mode(&pages_file(&desk)), 0o600, "the list is owner-only");

    wait_next_second(); // time is in seconds: Chats orders by it, so the two pages must not share one
    go_to(&w, "pages.test/two");
    wait_until(|| remembered(&desk) == ["https://pages.test/two", "https://pages.test/one"]);

    // a tab for this machine's own services leaves nothing
    let local = w.open_page("http://localhost:8123/", true);
    painted(&w, &local);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(remembered(&desk), ["https://pages.test/two", "https://pages.test/one"], "a local tab is never remembered");

    // Chats lists the pages among the chats: browser picture, page title, no state, newest first
    let cards = page_cards(&w);
    let card_urls: Vec<&str> = cards.iter().filter_map(|c| c["provider_session"].as_str()).collect();
    assert_eq!(card_urls, ["https://pages.test/two", "https://pages.test/one"], "{cards:?}");
    assert!(!cards.is_empty());
    assert!(cards.iter().all(|c| c["icon"] == "browser" && c["title"] == "A fake page" && c["state"] == "none"), "{cards:?}");
    assert!(cards.iter().all(|c| c.get("open_session") == Some(&Value::Null) && c.get("folder") == Some(&Value::Null)), "{cards:?}");

    // a click on a card opens that page in a new tab
    let before: BTreeSet<String> = conn.ok(json!({"op": "browser.list"}))["tabs"].as_array().unwrap().iter().filter_map(|r| r["tab"].as_str().map(str::to_string)).collect();
    w.click(centre(&cards[1]["rect"]));
    let opened = wait_for(|| {
        conn.ok(json!({"op": "browser.list"}))["tabs"]
            .as_array()?
            .iter()
            .find(|r| r["tab"].as_str().is_some_and(|t| !before.contains(t)))
            .cloned()
    });
    assert!(opened["url"] == "https://pages.test/one" && opened["local"] == false, "{opened}");
    let opened_id = opened["tab"].as_str().unwrap().to_string();
    w.until(|u| u["browser"]["active"] == opened_id);
    let locals: Vec<bool> = w.browser()["tabs"].as_array().unwrap().iter().filter(|t| t["id"] == opened_id).filter_map(|t| t["local"].as_bool()).collect();
    assert_eq!(locals, [false], "the window shows it as an ordinary tab");

    // opening a page makes it newest; close every tab: Reopen closed tab brings back newest then next
    wait_until(|| remembered(&desk) == ["https://pages.test/one", "https://pages.test/two"]);
    close_tabs(&w, &mut conn);

    w.menu_click(menus::MORE, "Reopen closed tab");
    wait_until(|| {
        let urls: Vec<String> = conn.ok(json!({"op": "browser.list"}))["tabs"].as_array().unwrap().iter().filter_map(|r| r["url"].as_str().map(str::to_string)).collect();
        urls == ["https://pages.test/one"]
    });
    w.until(|u| {
        let flags: Vec<bool> = u["browser"]["tabs"].as_array().into_iter().flatten().filter_map(|t| t["local"].as_bool()).collect();
        flags == [false]
    });

    w.menu_click(menus::MORE, "Reopen closed tab");
    wait_until(|| {
        let mut urls: Vec<String> = conn.ok(json!({"op": "browser.list"}))["tabs"].as_array().unwrap().iter().filter_map(|r| r["url"].as_str().map(str::to_string)).collect();
        urls.sort();
        urls == ["https://pages.test/one", "https://pages.test/two"]
    });

    w.menu_click(menus::MORE, "Reopen closed tab");
    w.until(|u| u["header"].as_str().is_some_and(|h| h.contains("no closed tab to reopen")));
    assert_eq!(conn.ok(json!({"op": "browser.list"}))["tabs"].as_array().unwrap().len(), 2, "nothing left to reopen");

    // clearing empties the file and the list in Chats
    let loads = w.ui()["sidebar"]["chats_load_count"].as_u64().unwrap();
    w.menu_click(menus::MORE, "Clear remembered pages");
    wait_until(|| !pages_file(&desk).exists());
    w.until(|u| u["header"].as_str().is_some_and(|h| h.contains("Remembered pages cleared (2)")));
    w.until(|u| {
        let s = &u["sidebar"];
        let no_browser = s["chats_entries"].as_array().is_some_and(|arr| arr.iter().all(|e| e["provider"] != "browser"));
        s["chats_load_count"].as_u64().unwrap_or(0) > loads && s["chats_loading"] == false && no_browser
    });

    w.menu_click(menus::MORE, "Clear remembered pages");
    w.until(|u| u["header"].as_str().is_some_and(|h| h.contains("No remembered pages.")));
}

#[test]
fn the_host_operations_take_no_address_and_the_list_is_the_only_source_of_one() {
    let desk = Desk::new();
    desk.fake_engine();
    let _w = desk.open();
    let mut conn = desk.conn();

    assert_eq!(conn.refused(json!({"op": "browser.reopen"})), "no_page");
    assert_eq!(conn.ok(json!({"op": "browser.forget"}))["forgotten"], 0);
    for (k, v) in [("url", "https://a.test/"), ("tab", "b1"), ("address", "https://a.test/")] {
        let mut r = json!({"op": "browser.reopen"});
        r[k] = json!(v);
        assert_eq!(conn.call(r)["ok"], 0, "{k}={v}");
        let mut f = json!({"op": "browser.forget"});
        f[k] = json!(v);
        assert_eq!(conn.call(f)["ok"], 0, "{k}={v}");
    }
    assert!(!pages_file(&desk).exists());
    assert_eq!(conn.ok(json!({"op": "browser.list"}))["tabs"], json!([]));
}

#[test]
fn session_chats_with_pages_lists_the_remembered_pages_among_the_chats_and_without_pages_is_as_before() {
    let folder = Folder::new();
    let state_dir = folder.join("state");
    let proj = place(&folder, "proj-alpha");
    let run = host(&folder, Start::default().arg("--text").arg("--state-dir").arg(&state_dir).args(claude_args(&folder)));
    let mut conn = run.conn();

    let acc = accounts::account(&mut conn, "claude", "LocalClaude");
    let home = state_dir.join("accounts").join(&acc).join("claude");
    seeds::claude(&home, "proj-alpha", "cl-a1", path(&proj), "alpha question", "answer", 1_760_000_010);
    seeds::claude(&home, "proj-alpha", "cl-a2", path(&proj), "beta question", "answer", 1_760_000_030);

    let file = state_dir.join("browser_pages.json");
    let pages = json!({"v": 1, "pages": [
        {"address": "https://pages.test/old", "title": "Old page", "time": 1_760_000_005u64},
        {"address": "https://pages.test/new?q=1", "title": "", "time": 1_760_000_040u64},
        {"address": "https://docs.test/beta", "title": "Beta docs", "time": 1_760_000_020u64},
    ]});
    std::fs::write(&file, pages.to_string()).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();

    let ask = |conn: &mut Conn, extra: Value| -> Value {
        let mut req = json!({"op": "session.chats", "all": true});
        req.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        conn.ok(req)
    };
    let item_ids = |reply: &Value| -> Vec<String> {
        reply["items"].as_array().unwrap().iter().filter_map(|it| it["provider_session"].as_str().map(str::to_string)).collect()
    };

    let plain = ask(&mut conn, json!({}));
    assert!(item_ids(&plain) == ["cl-a2", "cl-a1"] && plain["total"] == 2, "no pages: {plain}");
    assert_eq!(protocol::reply("session.chats", &plain), [""; 0]);

    let req_both = json!({"op": "session.chats", "all": true, "pages": true});
    assert_eq!(protocol::request(&req_both), [""; 0]);
    let both = conn.ok(req_both);
    assert_eq!(protocol::reply("session.chats", &both), [""; 0], "{both}");
    let expected = ["https://pages.test/new?q=1", "cl-a2", "https://docs.test/beta", "cl-a1", "https://pages.test/old"];
    assert_eq!(item_ids(&both), expected, "one list, newest first");
    assert!(both["total"] == 5 && both["has_more"] == false, "{both}");

    let by_id: HashMap<&str, &Value> = both["items"].as_array().unwrap().iter().map(|it| (it["provider_session"].as_str().unwrap(), it)).collect();
    let new = by_id["https://pages.test/new?q=1"];
    assert_eq!(
        json!([new["provider"], new["title"], new["updated_at"], new["cwd"], new["account"], new["global"], new["open_session"]]),
        json!(["browser", "https://pages.test/new?q=1", 1_760_000_040u64, null, null, false, null]),
        "no title: the address"
    );
    assert_eq!(by_id["https://docs.test/beta"]["title"], "Beta docs");

    // paging across a boundary of 3 loses nothing
    let mut walked = Vec::new();
    for off in [0, 3] {
        walked.extend(item_ids(&ask(&mut conn, json!({"pages": true, "offset": off, "limit": 3}))));
    }
    assert_eq!(walked, expected);

    // query matches title and address; account excludes pages; false flag is no flag
    assert_eq!(item_ids(&ask(&mut conn, json!({"pages": true, "query": "beta"}))), ["cl-a2", "https://docs.test/beta"]);
    assert_eq!(item_ids(&ask(&mut conn, json!({"pages": true, "query": "pages.test"}))), ["https://pages.test/new?q=1", "https://pages.test/old"]);
    assert_eq!(item_ids(&ask(&mut conn, json!({"pages": true, "account": acc}))), ["cl-a2", "cl-a1"]);
    assert_eq!(ask(&mut conn, json!({"pages": false}))["total"], 2);

    // `pages` is for this machine's `all` list only
    assert_eq!(conn.ok(json!({"op": "session.chats", "cwd": proj, "pages": true}))["total"], 2);

    // a group-readable or damaged file reads as an empty list of pages
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    assert_eq!(ask(&mut conn, json!({"pages": true}))["total"], 2);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::write(&file, "{damaged").unwrap();
    assert_eq!(ask(&mut conn, json!({"pages": true}))["total"], 2);
    assert_eq!(conn.call(json!({"op": "session.chats", "all": true, "pages": "yes"}))["ok"], 0);
}

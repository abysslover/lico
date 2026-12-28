//! M07-P02: two-tab left workspace sidebar (`Directories` | `Chats`), active cwd & global highlighting,
//! folder-scoped tabs (M29-P19), pagination, dotfiles, explicit refresh, filename filter, inline UTF-8 preview, external opener, and `Ctrl+B` collapse.

use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, new_session, wait_until, Desk};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

fn tab_ids(u: &Value) -> Vec<String> {
    u["tabs"]["items"].as_array().unwrap().iter().map(|t| t["session"].as_str().unwrap().to_string()).collect()
}

fn entry_names(u: &Value) -> Vec<String> {
    u["sidebar"]["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn left_two_tab_directory_sidebar_highlight_filter_preview_and_collapse() {
    let desk = Desk::new();
    let root = desk.folder.path().canonicalize().unwrap();
    let proj_a = root.join("proj-alpha");
    let proj_b = root.join("proj-beta");
    let nested_b = proj_b.join("nested");
    std::fs::create_dir_all(&proj_a).unwrap();
    std::fs::create_dir_all(&nested_b).unwrap();
    std::fs::set_permissions(&proj_a, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::set_permissions(&nested_b, std::fs::Permissions::from_mode(0o700)).unwrap();

    std::fs::write(proj_a.join("alpha_readme.md"), "# Alpha Project\nFirst repo.\n").unwrap();
    std::fs::write(proj_b.join(".env.example"), "PORT=8080\n").unwrap();
    std::fs::write(proj_b.join("notes.md"), "# Beta Notes\nInline sidebar preview check.\n").unwrap();
    std::fs::write(proj_b.join("report.html"), "<!doctype html><h1>Beta Report</h1>\n").unwrap();
    for idx in 0..60 {
        std::fs::write(proj_b.join(format!("item_{idx:02}.txt")), format!("row {idx}\n")).unwrap();
    }
    std::fs::write(nested_b.join("deep.txt"), "deep file\n").unwrap();

    let opened_log = root.join("opened_targets.log");
    let opener = root.join("record_open.sh");
    lico_testkit::stand_in(&opener, &format!("#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n", opened_log.display()));

    desk.set("LICO_OPEN_CMD", &opener);
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), root.join("logs").into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (s_a, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": proj_a, "name": "AlphaChat"}));
    let (s_b, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": proj_b, "name": "BetaChat"}));
    let (s_g, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "QuickAsk"}));
    desk.last_in(&proj_a, json!({}));

    let window = desk.open();
    window.send("load");

    // 1. Default 2-tab Left Sidebar is visible & open.
    let u0 = window.until(|u| u["sidebar"]["shown"] == true && tab_ids(u) == [s_a.as_str(), s_g.as_str()]);
    assert!(u0["sidebar"]["collapsed"] == false && u0["sidebar"]["tab"] == "directories");
    assert!(u0["sidebar"]["dir_tab_rect"].is_array() && u0["sidebar"]["chats_tab_rect"].is_array());
    assert!(u0["layout"]["list_w"].as_u64() >= Some(330));

    // 2. Selecting AlphaChat highlights proj_a; walking to proj_b exposes BetaChat and selecting it highlights proj_b.
    window.click(window.tab_body(&s_a));
    let ua = window.until(|u| u["selected"] == s_a.as_str() && u["sidebar"]["cwd"] == proj_a.to_str().unwrap() && u["sidebar"]["loading"].is_null());
    assert!(ua["sidebar"]["active_cwd_highlighted"] == true && ua["sidebar"]["global_highlighted"] == false);
    assert_eq!(entry_names(&ua), ["alpha_readme.md"]);

    window.walk(&["..", "proj-beta"]);
    window.until(|u| tab_ids(u) == [s_a.as_str(), s_b.as_str(), s_g.as_str()]);
    window.click(window.tab_body(&s_b));
    let ub = window.until(|u| u["selected"] == s_b.as_str() && u["sidebar"]["cwd"] == proj_b.to_str().unwrap() && u["sidebar"]["loading"].is_null());
    assert!(ub["sidebar"]["active_cwd_highlighted"] == true && ub["sidebar"]["total_pages"].as_u64() >= Some(2));
    assert_eq!(tab_ids(&ub), [s_b.as_str(), s_g.as_str()], "AlphaChat tab went with its folder");

    // 3. Switching to QuickAsk (no folder) turns global scope on while keeping proj_b browsable.
    window.click(window.tab_body(&s_g));
    let ug = window.until(|u| u["selected"] == s_g.as_str() && u["sidebar"]["global_highlighted"] == true);
    assert!(ug["sidebar"]["global_scope"] == true && ug["sidebar"]["cwd"] == proj_b.to_str().unwrap());

    window.click(window.tab_body(&s_b));
    let ub2 = window.until(|u| u["selected"] == s_b.as_str() && u["sidebar"]["active_cwd_highlighted"] == true);

    // 4. Pagination (`>` and `<`) across proj_b entries.
    assert_eq!(ub2["sidebar"]["page"], 1);
    window.click(centre(&ub2["sidebar"]["next_rect"]));
    let ub_p2 = window.until(|u| u["sidebar"]["page"] == 2);
    window.click(centre(&ub_p2["sidebar"]["prev_rect"]));
    let ub_p1 = window.until(|u| u["sidebar"]["page"] == 1);

    // 5. Enter `nested/`: active_cwd_highlighted=false, can_jump_active=true, removed pills stay null.
    let nested_entry = ub_p1["sidebar"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == "nested").unwrap();
    window.click(centre(&nested_entry["rect"]));
    let u_nested = window.until(|u| u["sidebar"]["cwd"] == nested_b.to_str().unwrap() && u["sidebar"]["loading"].is_null());
    assert!(u_nested["sidebar"]["active_cwd_highlighted"] == false && u_nested["sidebar"]["can_jump_active"] == true);
    assert!(u_nested["sidebar"]["jump_active_rect"].is_null() && u_nested["sidebar"]["active_dir_rect"].is_null() && u_nested["sidebar"]["global_rect"].is_null());
    assert_eq!(tab_ids(&u_nested), [s_b.as_str(), s_g.as_str()]);

    window.click(window.tab_body(&s_g));
    window.until(|u| u["selected"] == s_g.as_str() && tab_ids(u) == [s_g.as_str()]);
    window.walk(&[".."]);
    window.until(|u| tab_ids(u) == [s_b.as_str(), s_g.as_str()]);
    window.click(window.tab_body(&s_b));
    let ub_back = window.until(|u| u["selected"] == s_b.as_str() && u["sidebar"]["cwd"] == proj_b.to_str().unwrap() && u["sidebar"]["active_cwd_highlighted"] == true);

    // 6. `.dot` toggle reveals `.env.example`, and explicit `R` refresh updates without background timers.
    assert!(!entry_names(&ub_back).iter().any(|n| n == ".env.example"));
    window.click(centre(&ub_back["sidebar"]["dotfiles_rect"]));
    let u_dot = window.until(|u| entry_names(u).iter().any(|n| n == ".env.example"));
    let loads_before = u_dot["sidebar"]["load_count"].as_u64().unwrap();
    std::fs::write(proj_b.join("later.txt"), "added on disk\n").unwrap();
    std::thread::sleep(Duration::from_millis(500)); // prove no background polling reloads disk
    assert_eq!(window.ui()["sidebar"]["load_count"], loads_before);
    window.click(centre(&u_dot["sidebar"]["refresh_rect"]));
    let u_ref = window.until(|u| u["sidebar"]["refresh_count"].as_u64() >= Some(1));
    assert!(u_ref["sidebar"]["total_entries"].as_u64() >= Some(33));

    // 7. In-memory filename filter (`notes` -> `notes.md`) + inline UTF-8 preview (`Esc` straight to chat).
    window.click(centre(&u_ref["sidebar"]["filter_rect"]));
    window.until(|u| u["sidebar"]["filter_focused"] == true);
    window.type_text("notes");
    let u_flt = window.until(|u| u["sidebar"]["filter"] == "notes");
    assert_eq!(entry_names(&u_flt), ["notes.md"]);
    window.click(centre(&u_flt["sidebar"]["entries"][0]["rect"]));
    let u_prev = window.until(|u| u["panel"]["files"]["mode"] == "preview");
    assert!(u_prev["panel"]["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("Inline sidebar preview check."))));
    window.key("Escape");
    let u_chat_again = window.until(|u| u["panel"].is_null());
    assert_eq!(u_chat_again["selected"], s_b.as_str());

    // Clear filter and click `report.html` -> opens externally via LICO_OPEN_CMD without leaving chat.
    window.click(centre(&u_chat_again["sidebar"]["filter_clear_rect"]));
    let u_cleared = window.until(|u| u["sidebar"]["filter"] == "");
    window.click(centre(&u_cleared["sidebar"]["filter_rect"]));
    window.until(|u| u["sidebar"]["filter_focused"] == true);
    window.type_text("report.html");
    let u_html_flt = window.until(|u| entry_names(u) == ["report.html"]);
    window.click(centre(&u_html_flt["sidebar"]["entries"][0]["rect"]));
    let expected_html = proj_b.join("report.html").canonicalize().unwrap();
    wait_until(|| std::fs::read_to_string(&opened_log).is_ok_and(|s| s.contains(expected_html.to_str().unwrap())));
    assert!(window.ui()["panel"].is_null());
    window.click(centre(&window.ui()["sidebar"]["filter_clear_rect"]));
    window.until(|u| u["sidebar"]["filter"] == "");

    // 8. Switch to `[ Chats ]` tab and back, then `Ctrl+B` collapse & re-expand.
    window.click(centre(&window.ui()["sidebar"]["chats_tab_rect"]));
    let u_chats = window.until(|u| u["sidebar"]["tab"] == "chats");
    window.click(centre(&u_chats["sidebar"]["dir_tab_rect"]));
    window.until(|u| u["sidebar"]["tab"] == "directories");

    window.key("ctrl+b");
    let u_col = window.until(|u| u["sidebar"]["collapsed"] == true);
    assert_eq!(u_col["layout"]["list_w"], 0);
    window.key("ctrl+b");
    let u_exp = window.until(|u| u["sidebar"]["collapsed"] == false);
    assert!(u_exp["layout"]["list_w"].as_u64() >= Some(330));
}

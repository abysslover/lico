//! M04-P01: direct tab switching from open panels (`About Lico`, `Keys`, `Rename`), derived session titles (`auto_title`), fixed creation-order tabs (`M29-P17`), working directory context in header
//! (`dir: ...`), and clickable primary-action toolbar.

use lico_stage::accounts::account;
use lico_stage::menus::{FILE, HELP, MORE, SESSION, VIEW};
use lico_stage::protocol;
use lico_stage::{centre, claude_args, new_session, wait_for, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::time::{SystemTime, UNIX_EPOCH};

fn order(account: &Value) -> Vec<String> {
    account["tabs"]["items"].as_array().unwrap().iter().map(|tab| tab["session"].as_str().unwrap().to_string()).collect()
}

fn row<'a>(account: &'a Value, session: &str) -> &'a Value {
    account["rows"].as_array().unwrap().iter().find(|r| r["session"] == session).unwrap_or_else(|| panic!("no row {session} in {account}"))
}

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn host_args(desk: &Desk) -> Vec<OsString> {
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    args
}

/// Activity timestamps are whole Unix seconds: wait until the clock has advanced past `latest`.
fn next_second_after(latest: i64) {
    wait_until(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64 > latest);
}

fn idle_after(conn: &mut Conn, session: &str, min_seq: i64) {
    wait_until(|| {
        let now = conn.session(session);
        now["activity"] == "idle" && now["seq"].as_i64() >= Some(min_seq)
    });
}

fn menu_peek(window: &Window, which: usize, start: &str) -> Value {
    let entry = window.menu_entry(which, start);
    window.close_menu();
    entry
}

#[test]
fn panel_session_clicks_auto_titles_fixed_tab_order_and_toolbar() {
    let desk = Desk::new();
    let proj = desk.folder.join("alpha-proj");
    std::fs::create_dir_all(&proj).unwrap();
    desk.host(0, &host_args(&desk));

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");

    // Closed session created first (send 1 prompt so provider_session exists for close + Resume).
    let (s_closed, g_closed) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "archived-run"}));
    conn.ok(json!({"op": "input", "session": s_closed, "generation": g_closed, "request_id": "c0", "text": "seed"}));
    idle_after(&mut conn, &s_closed, 2);
    conn.ok(json!({"op": "session.close", "session": s_closed, "generation": g_closed}));
    wait_until(|| conn.session(&s_closed)["state"] == "disconnected");

    // Older active session (named).
    let (s_old, g_old) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "older-task"}));
    // Newer unnamed active session in alpha-proj folder.
    let (s_new, g_new) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": proj}));

    let window = desk.open();
    let st0 = conn.call(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st0), Vec::<String>::new(), "status violates protocol v1: {st0}");

    // Before first prompt, unnamed s_new falls back to folder basename 'alpha-proj', and tabs keep creation order (M29-P17).
    window.send("load");
    let u0 = window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 3));
    let order0 = order(&u0);
    assert_eq!(order0, [s_closed.as_str(), &s_old, &s_new], "a disconnected session keeps its place: {order0:?}");
    let new_row0 = row(&u0, &s_new);
    assert!(new_row0["display_name"] == "alpha-proj" && new_row0["auto_title"].is_null(), "{new_row0}");

    // Wait for Unix second rollover, then send first prompt to unnamed s_new -> auto_title derived and no tab moves.
    let latest0 = order0.iter().map(|s| conn.session(s)["last_active_at"].as_i64().unwrap()).max().unwrap();
    next_second_after(latest0);
    conn.ok(json!({"op": "input", "session": s_new, "generation": g_new, "request_id": "p1", "text": "Fix sidebar click from About"}));
    idle_after(&mut conn, &s_new, 2);
    window.send("load");
    let u1 = window.until(|u| row(u, &s_new)["auto_title"] == "Fix sidebar click from About");
    assert_eq!(order(&u1), order0);
    let list_text = u1["list_text"].as_str().unwrap();
    assert!(list_text.contains("Fix side\u{2026}") && !list_text.contains(&s_new[..7]), "{list_text}");

    // 1. Open More > About Lico via menu click, then click s_new tab -> About closes and s_new opens immediately.
    window.click_menu_title(MORE);
    let u_menu = wait_for(|| window.open_menu(MORE));
    let about_rect = u_menu["items"].as_array().unwrap().iter().find(|i| i["label"].as_str().is_some_and(|l| l.contains("About Lico"))).unwrap()["rect"].clone();
    window.click(centre(&about_rect));
    window.until(|u| u["panel"]["title"] == "About Lico");

    window.click(window.tab_body(&s_new));
    let u_entered = window.until(|u| u["panel"].is_null() && u["selected"] == s_new);
    let header = u_entered["header"].as_str().unwrap();
    assert!(header.contains("Fix sidebar click from About") && header.contains("dir: ") && header.ends_with("/alpha-proj"), "{header}");

    // 2. Open Help > Keys (Alt+H, Return), press Ctrl+Tab -> panel closes and wraps from last tab (s_new) to s_closed, then s_old.
    window.key("alt+h");
    window.until(|u| u["menu"]["open"] == HELP);
    window.key("Return");
    window.until(|u| u["panel"]["title"] == "Keys");
    window.key("ctrl+Tab");
    window.until(|u| u["panel"].is_null() && u["selected"] == s_closed);
    window.key("ctrl+Tab");
    window.until(|u| u["selected"] == s_old);

    // 3. Draft preservation when clicking another session tab while Rename is open.
    window.type_text("keep-old-draft");
    window.until(|u| u["input"] == "keep-old-draft");
    window.key("F2");
    window.until(|u| u["panel"]["title"].as_str().is_some_and(|t| t.contains("Rename")));
    window.type_text("discard-me");
    window.until(|u| u["input"].as_str().is_some_and(|s| s.contains("discard-me")));
    window.click(window.tab_body(&s_new));
    let u_sw = window.until(|u| u["panel"].is_null() && u["selected"] == s_new);
    assert_eq!(u_sw["input"], "");
    window.click(window.tab_body(&s_old));
    let u_back = window.until(|u| u["selected"] == s_old);
    assert_eq!(u_back["input"], "keep-old-draft");
    assert_eq!(row(&u_back, &s_old)["display_name"], "older-task");

    // 4. Fixed tab order (M29-P17): a later prompt to s_old makes its activity newest, yet no tab moves.
    let latest1 = order0.iter().map(|s| conn.session(s)["last_active_at"].as_i64().unwrap()).max().unwrap();
    next_second_after(latest1);
    conn.ok(json!({"op": "input", "session": s_old, "generation": g_old, "request_id": "p2", "text": "Bump older task"}));
    idle_after(&mut conn, &s_old, 2);
    let newest = order0.iter().map(|s| conn.session(s)["last_active_at"].as_i64().unwrap()).max().unwrap();
    let old_active = conn.session(&s_old)["last_active_at"].as_i64().unwrap();
    let new_active = conn.session(&s_new)["last_active_at"].as_i64().unwrap();
    assert!(old_active == newest && newest > new_active, "old={old_active} new={new_active} newest={newest}");
    window.send("load");
    let u_reordered = window.settled();
    assert_eq!(order(&u_reordered), order0);

    // 5. Toolbar geometry and direct mouse click actions.
    let tb = &u_reordered["toolbar"];
    assert_eq!(tb["shown"], true);
    let buttons = tb["buttons"].as_array().unwrap();
    let ids: Vec<&str> = buttons.iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["accounts", "new_session", "new_browser", "new_terminal", "dashboard", "ncue", "dcue", "words", "call_tab", "voice", "fold_answers", "chat_verbosity", "theme"]);
    let rects: Vec<[f64; 4]> = buttons.iter().map(|b| rect(&b["rect"])).collect();
    assert!(rects.iter().all(|r| 0.0 <= r[0] && r[0] < r[2] && r[2] <= 1200.0 && r[1] > 18.0 && r[3] < 100.0), "{rects:?}");
    assert!(rects.windows(2).all(|pair| pair[0][2] <= pair[1][0]), "{rects:?}");

    // Group sessions toggle: account -> workspace -> account.
    assert_eq!(menu_peek(&window, VIEW, "Group sessions:")["label"], "Group sessions: account");
    window.menu_click(VIEW, "Group sessions:");
    window.until(|u| u["settings"]["group_by"] == "workspace");
    assert_eq!(menu_peek(&window, VIEW, "Group sessions:")["label"], "Group sessions: workspace");
    window.menu_click(VIEW, "Group sessions:");
    window.until(|u| u["settings"]["group_by"] == "account");
    assert_eq!(menu_peek(&window, VIEW, "Group sessions:")["label"], "Group sessions: account");

    // Permission mode toggle: auto -> approval.
    assert_eq!(menu_peek(&window, SESSION, "Permission mode:")["label"], "Permission mode: auto");
    window.menu_click(SESSION, "Permission mode:");
    window.until(|u| u["header"].as_str().is_some_and(|h| h.contains("mode: asks for approval")));
    assert_eq!(menu_peek(&window, SESSION, "Permission mode:")["label"], "Permission mode: approval");

    // Ctrl+F opens in-session search bar; Escape closes it.
    window.key("ctrl+f");
    window.until(|u| u["search"].is_object());
    window.key("Escape");
    window.until(|u| u["search"].is_null());

    // File > Accounts opens Accounts panel; toolbar new_session switches directly to New session panel.
    window.menu_click(FILE, "Accounts");
    window.until(|u| u["panel"]["title"] == "Accounts");
    window.click(window.tool_button("new_session"));
    window.until(|u| u["panel"]["title"].as_str().is_some_and(|t| t.starts_with("New session")));

    // Click disconnected s_closed while New session is open -> closes panel, selects s_closed, Resume session is enabled and resumes it.
    window.click(window.tab_body(&s_closed));
    window.until(|u| u["panel"].is_null() && u["selected"] == s_closed);
    assert_eq!(menu_peek(&window, SESSION, "Resume session")["enabled"], true);
    window.menu_click(SESSION, "Resume session");
    wait_until(|| conn.session(&s_closed)["state"] == "running");
    window.send("load");
    wait_until(|| conn.session(&s_closed)["state"] == "running" && window.ui()["selected"] == s_closed);
}

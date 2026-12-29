//! The menu bar: its five titles, keyboard and mouse navigation, greyed entries, no session rows with Alt+number switching, and scale 2 layout.

use lico_stage::accounts::account;
use lico_stage::menus::{FILE, SESSION, VIEW};
use lico_stage::{centre, claude_args, host, new_session, Desk, Folder, Start, Window, LIGHT};
use serde_json::{json, Value};
use std::time::Duration;

fn menu(window: &Window) -> Value {
    window.ui()["menu"].take()
}

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rectangle: {value}")))
}

fn item(m: &Value, text: &str) -> Value {
    m["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["label"].as_str().is_some_and(|l| l.contains(text)))
        .cloned()
        .unwrap_or_else(|| panic!("no menu item containing {text:?} in {m}"))
}

/// Menu `which` is open and has been drawn once: every title and entry has its box.
fn drawn(window: &Window, which: usize) -> Value {
    window.when(|u| {
        let m = &u["menu"];
        let titles = m["titles"].as_array()?;
        let items = m["items"].as_array()?;
        let ok = m["open"] == which && !items.is_empty() && titles.iter().chain(items.iter()).all(|b| b["rect"].is_array());
        ok.then(|| m.clone())
    })
}

fn menu_client(desk: &Desk) -> Window {
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let client = desk.candidate(&["--ui", "--menu"]);
    client.until(|u| u["frame"]["frames"].as_u64() >= Some(1));
    let since = client.frames();
    client.focus();
    client.settle(since, 80);
    client
}

#[test]
fn a_closed_bar_with_five_titles_is_drawn_inside_the_window_and_not_clipped() {
    let desk = Desk::new();
    let window = desk.open();
    let state = window.ui();
    let m = &state["menu"];
    let titles = m["titles"].as_array().unwrap();
    let labels: Vec<_> = titles.iter().map(|t| t["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["File", "Session", "View", "Help", "More"]);
    assert!(m["open"].is_null(), "{m}");
    let rects: Vec<_> = titles.iter().map(|t| rect(&t["rect"])).collect();
    assert!(rects.windows(2).all(|pair| pair[0][2] <= pair[1][0]), "no two title boxes overlap: {rects:?}");
    assert!(rects[0][0] >= 4.0 && rects[rects.len() - 1][2] <= 1200.0 - 4.0 && rects.iter().all(|r| r[1] >= 0.0), "{rects:?}");

    let shot = window.shot();
    let (y0, y1) = (rects[0][1] as usize, rects[0][3] as usize);
    let language = rect(&state["language_box"]["rect"]); // M33-P61: the right end of the menu row holds the box of the language
    let limit = (language[0] as usize).saturating_sub(2);
    let lit: Vec<usize> = (0..limit).filter(|&x| (y0..y1).any(|y| shot.gray(x, y) > LIGHT)).collect();
    assert!(
        !lit.is_empty() && lit[0] >= 2 && *lit.last().unwrap() < shot.width / 2,
        "first letter whole and left of the language only the titles are lit: {lit:?}"
    );
    assert!(shot.bright((0, y0, shot.width, y1), LIGHT) > 100);
}

#[test]
fn f10_and_alt_letters_open_menus_arrows_and_enter_run_and_greyed_entries_say_why() {
    let desk = Desk::new();
    let window = desk.open();
    window.key("F10");
    let m = menu(&window);
    let labels: Vec<_> = m["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert!(m["open"] == FILE && labels == ["New session", "Accounts"] && item(&m, "New session")["key"] == "Ctrl+N", "{m}");
    let before = window.ink();
    window.key("Down");
    assert!(menu(&window)["selected"] == 1 && window.ink() != 0 && before > 0);
    window.key("Up");
    window.key("Return"); // runs the selected entry: New session
    let state = window.ui();
    let panel = &state["panel"];
    assert!(panel.is_object() && panel["title"].as_str().is_some_and(|t| t.starts_with("New session")) && state["menu"]["open"].is_null(), "{state}");

    window.key("Escape");
    window.key("alt+s");
    assert_eq!(menu(&window)["open"], SESSION);
    let send = window.menu_reveal(SESSION, &|label| label.contains("Send to session")).expect("Send to session entry");
    assert!(send["enabled"] == false && send["reason"] == "no session is open", "{send}");
    let r = rect(&send["rect"]);
    assert!(window.shot().bright((r[0] as usize, r[1] as usize, r[2] as usize, r[3] as usize), 70) > 50, "drawn dim with its reason beside it");

    window.key("Right");
    assert_eq!(menu(&window)["open"], VIEW);
    window.key("Escape");
    assert!(menu(&window)["open"].is_null());
    window.key("ctrl+q");
    assert!(window.ends_within(Duration::from_secs(2)).is_some(), "Quit ends the window");
}

#[test]
fn clicks_open_a_menu_run_an_entry_close_on_a_click_elsewhere_and_a_greyed_entry_only_says_why() {
    let desk = Desk::new();
    let window = desk.open();
    window.click_menu_title(FILE);
    let m = menu(&window);
    assert_eq!(m["open"], FILE);
    window.click(centre(&item(&m, "Accounts")["rect"]));
    let state = window.ui();
    assert!(state["panel"]["title"] == "Accounts" && state["menu"]["open"].is_null(), "{state}");

    window.key("Escape");
    window.click_menu_title(SESSION);
    assert_eq!(menu(&window)["open"], SESSION);
    let send = window.menu_reveal(SESSION, &|label| label.contains("Send to session")).expect("Send to session entry");
    window.click(centre(&send["rect"])); // greyed: nothing happens, only the reason is shown
    let state = window.ui();
    assert!(
        state["menu"]["open"].is_null() && state["header"].as_str().is_some_and(|h| h.contains("no session is open")) && state["panel"].is_null(),
        "{state}"
    );

    window.click_menu_title(VIEW);
    assert_eq!(menu(&window)["open"], VIEW);
    window.click((700.0, 500.0)); // a click elsewhere closes it
    assert!(menu(&window)["open"].is_null());
}

/// M24-P04: the nine rows `Session 1`..`Session 9` and Allow, Deny, Next/Previous session are gone from the menus; the Alt numbers switch.
#[test]
fn with_sessions_the_menu_has_no_session_rows_and_the_alt_numbers_switch_them() {
    let folder = Folder::new();
    let host = host(&folder, Start { args: claude_args(&folder), ..Start::default() });
    let mut conn = host.conn();
    let acct = account(&mut conn, "claude", "Work");
    for _ in 0..3 {
        new_session(&mut conn, "claude", json!({"account": acct, "mode": "default"}));
    }
    let desk = Desk::beside(&host);
    let client = menu_client(&desk);
    let state = client.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 3) && u["layout"]["rows"].as_array().is_some_and(|r| r.len() == 3));
    let order: Vec<String> = state["layout"]["rows"].as_array().unwrap().iter().map(|r| r[2].as_str().unwrap().to_string()).collect();

    client.key("alt+s");
    let m = drawn(&client, SESSION);
    let items = m["items"].as_array().unwrap();
    let labels: Vec<_> = items.iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert!(
        !labels.iter().any(|l| l.starts_with("Session ") || matches!(*l, "Allow approval" | "Deny approval" | "Next session" | "Previous session")),
        "{labels:?}"
    );
    client.key("Escape");
    client.until(|u| u["menu"]["open"].is_null());
    client.key("alt+2");
    assert_eq!(client.until(|u| u["selected"] == order[1].as_str())["selected"], order[1].as_str());
    client.key("alt+3");
    assert_eq!(client.until(|u| u["selected"] == order[2].as_str())["selected"], order[2].as_str());
    for entry in items {
        let r = rect(&entry["rect"]);
        assert!(r[0] >= 0.0 && r[2] <= 1200.0 - 4.0 && r[3] <= 800.0, "every box lies inside the window: {entry}");
    }
}

#[test]
fn at_scale_two_the_bar_and_the_open_menu_keep_inside_the_window_and_do_not_overlap() {
    let folder = Folder::new();
    let host = host(&folder, Start { args: claude_args(&folder), ..Start::default() });
    let desk = Desk::beside(&host);
    desk.set("WINIT_X11_SCALE_FACTOR", "2");
    let client = menu_client(&desk);
    client.key("F10");
    let m = drawn(&client, FILE);
    let titles: Vec<_> = m["titles"].as_array().unwrap().iter().map(|t| rect(&t["rect"])).collect();
    let language = rect(&client.ui()["language_box"]["rect"]); // the window is 2400 pixels wide at scale 2: the titles end before the box of the language
    assert!(titles.windows(2).all(|pair| pair[0][2] <= pair[1][0]) && titles[0][0] >= 8.0 && titles[titles.len() - 1][2] <= language[0], "{titles:?} language={language:?}");
    let items = m["items"].as_array().unwrap();
    for entry in items {
        let r = rect(&entry["rect"]);
        assert!(r[0] >= 0.0 && r[2] <= 1200.0 - 8.0 && r[3] <= 800.0 && r[1] >= titles[0][3] - 1.0, "margins kept and below the bar at scale 2: {entry}");
    }
    let first = rect(&items[0]["rect"]);
    assert!(first[3] - first[1] >= 30.0, "the rows are doubled too: {first:?}");
}

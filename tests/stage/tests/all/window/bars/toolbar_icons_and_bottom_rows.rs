//! M22-P04 / M24-P09 / M27-P04: toolbar icon order, square geometry, group gaps, right-edge alignment, no leftover tab-row buttons, no "Global" text anywhere, bottom rows order
//! (telemetry -> path -> hint), and full-height sidebar with menus/toolbar/dropdowns to its right.

use lico_stage::accounts::account;
use lico_stage::menus::{MORE, SESSION};
use lico_stage::{centre, claude_args, wait_for, Desk, Window};
use serde_json::Value;
use std::ffi::OsString;

const LEFT_OVER_TAB_BUTTONS: [&str; 4] = ["new_rect", "new_global_rect", "new_browser_rect", "new_browser_local_rect"];

fn step_title(panel: &Value) -> &str {
    panel["form"]["wizard"]["title"].as_str().unwrap_or("")
}

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn host_args(desk: &Desk) -> Vec<OsString> {
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    args
}

fn open_with_account(desk: &Desk) -> Window {
    desk.host(0, &host_args(desk));
    account(&mut desk.conn(), "claude", "ClaudeWork");
    let window = desk.open();
    window.send("load");
    window
}

fn menu_labels(window: &Window, index: usize) -> Vec<String> {
    window.click_menu_title(index);
    let menu = wait_for(|| window.open_menu(index));
    let labels = menu["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap().to_string()).collect();
    window.close_menu();
    labels
}

fn assert_no_global_panel(panel: &Value) {
    assert!(panel["body"].as_array().unwrap().iter().all(|line| !line.as_str().unwrap_or("").contains("Global")), "{panel}");
    assert!(!panel["title"].as_str().unwrap_or("").contains("Global"), "{panel}");
}

#[test]
fn the_toolbar_has_its_icon_buttons_the_tab_row_has_none_and_no_word_says_global() {
    let desk = Desk::new();
    let window = open_with_account(&desk);
    let u = window.until(|x| x["toolbar"]["shown"] == true && x["sidebar"]["shown"] == true && x["start_screen"].as_str().is_some_and(|s| !s.is_empty()));

    // Toolbar icon buttons: exact order, icons, labels, enabled flags, square size, group gaps, and right-edge alignment.
    let has_folder = u["sidebar"]["cwd"].as_str().is_some_and(|s| !s.is_empty()) && u["sidebar"]["global_scope"] != true;
    let buttons = u["toolbar"]["buttons"].as_array().unwrap();
    let ids: Vec<&str> = buttons.iter().map(|b| b["id"].as_str().unwrap()).collect();
    let icons: Vec<&str> = buttons.iter().map(|b| b["icon"].as_str().unwrap()).collect();
    let labels: Vec<&str> = buttons.iter().map(|b| b["label"].as_str().unwrap()).collect();
    let enabled: Vec<bool> = buttons.iter().map(|b| b["enabled"].as_bool().unwrap()).collect();
    assert_eq!(ids, ["accounts", "new_bot", "new_session", "new_browser", "new_terminal", "dashboard", "words", "call_tab", "fold_answers", "chat_verbosity", "theme"]);
    assert_eq!(icons, ["account", "bot", "plus", "browser", "terminal", "dashboard", "search", "phone", "unfold", "chat_only", "moon"]);
    let bot_word = if has_folder { "Make a Bot for this folder" } else { "New global Bot" };
    assert_eq!(
        labels,
        [
            "Accounts",
            bot_word,
            "New session",
            "Open browser",
            "Open terminal",
            "Dashboard",
            "Search words",
            "Call tab: shown",
            "Answers: expanded (all open)",
            "Chat view: chat only (tools hidden)",
            "Theme: dark",
        ],
    );
    assert_eq!(enabled, [true, true, true, true, true, has_folder, true, true, true, true, true]);
    assert!(buttons.iter().all(|b| b["rect"].is_array()), "{buttons:?}");

    // M24-P09 / M24-P11g: square icons of 2 * (font + 5) * scale, placed below the menu bar.
    let font = u["settings"]["font_px"].as_f64().unwrap();
    let menu0 = rect(&u["menu"]["titles"][0]["rect"]);
    let menu_h = menu0[3] - menu0[1];
    let scale = menu_h / (font + 10.0);
    let want = 2.0 * (font + 5.0) * scale;
    let rects: Vec<[f64; 4]> = buttons.iter().map(|b| rect(&b["rect"])).collect();
    for (b, r) in buttons.iter().zip(&rects) {
        let (wd, ht) = (r[2] - r[0], r[3] - r[1]);
        assert!((wd - ht).abs() <= 2.0 && (ht - want).abs() <= 2.0, "{} rect={r:?} want={want}", b["id"]);
        assert!(r[1] >= menu0[3], "below the menu bar: {} rect={r:?} menu0={menu0:?}", b["id"]);
    }
    assert!(rects.windows(2).all(|pair| pair[0][2] <= pair[1][0]), "left to right, not overlapping: {rects:?}");

    // Group gaps before Bot (0), Open browser (2), Dashboard (4), and Call tab after Search words (6); tight inside groups; right-edge controls flush right.
    let gap: Vec<f64> = rects.windows(2).map(|pair| pair[1][0] - pair[0][2]).collect();
    let half = want / 2.0;
    assert!([0, 2, 4, 6].into_iter().all(|i| gap[i] >= 0.45 * want), "group gaps: {gap:?} want={want}");
    let inner = [1, 3, 7, 8, 9];
    let group_min = [0, 2, 4, 6].into_iter().map(|i| gap[i]).fold(f64::INFINITY, f64::min);
    let inner_max = inner.into_iter().map(|i| gap[i]).fold(f64::NEG_INFINITY, f64::max);
    assert!(inner.into_iter().all(|i| gap[i] < half) && group_min > inner_max, "no group gap inside a group: {gap:?} want={want}");
    let window_w = u["layout"]["window_size"][0].as_f64().unwrap();
    let last_right = rects.last().unwrap()[2];
    assert!(gap[5] >= 0.45 * want && window_w - 12.0 * scale <= last_right && last_right <= window_w, "right-edge icons flush right: {rects:?} window_w={window_w}");

    // The tab row holds tabs only; start screen has no "Global".
    let tabs = u["tabs"].as_object().unwrap();
    assert!(!LEFT_OVER_TAB_BUTTONS.iter().any(|k| tabs.contains_key(*k)), "{:?}", tabs.keys().collect::<Vec<_>>());
    let start_screen = u["start_screen"].as_str().unwrap();
    assert!(!start_screen.contains("Global") && start_screen.contains("Ctrl+Shift+N  new Bot session"), "{start_screen}");

    // Menus: no entry says "Global"; Session has New Bot session and New browser tab; More has New local browser tab.
    let session_menu = menu_labels(&window, SESSION);
    assert!(session_menu.iter().any(|l| l == "New Bot session") && session_menu.iter().any(|l| l == "New browser tab"), "{session_menu:?}");
    assert!(menu_labels(&window, MORE).iter().any(|l| l == "New local browser tab"));
    for index in 0..5 {
        let labels = menu_labels(&window, index);
        assert!(!labels.iter().any(|l| l.contains("Global")), "menu {index}: {labels:?}");
    }

    // Clicking each icon opens what it says.
    window.click(centre(&buttons[0]["rect"]));
    window.until(|x| x["panel"]["title"] == "Accounts");
    window.key("Escape");
    window.until(|x| x["panel"].is_null());

    window.click(centre(&buttons[1]["rect"]));
    let home = if has_folder {
        window.until(|x| x["panel"]["form"]["wizard"].is_object() && x["panel"]["form"]["folder"] == u["sidebar"]["cwd"])
    } else {
        window.until(|x| step_title(&x["panel"]) == "New Bot session - step 1 of 3 - Choose" && x["panel"]["form"]["folder"] == "")
    };
    assert_no_global_panel(&home["panel"]);
    window.key("Escape");
    window.until(|x| x["panel"].is_null());

    window.menu_click(SESSION, "New Bot session");
    let home = window.until(|x| step_title(&x["panel"]) == "New Bot session - step 1 of 3 - Choose" && x["panel"]["form"]["folder"] == "");
    assert_no_global_panel(&home["panel"]);
    window.key("Escape");
    window.until(|x| x["panel"].is_null());

    window.click(centre(&buttons[2]["rect"]));
    window.until(|x| step_title(&x["panel"]) == "New session - step 1 of 3 - Choose");
    window.key("Escape");
    window.until(|x| x["panel"].is_null());

    window.click(centre(&buttons[6]["rect"]));
    window.until(|x| x["panel"]["title"] == "Search words");
    window.key("Escape");
    window.until(|x| x["panel"].is_null());

    window.click(centre(&buttons[3]["rect"]));
    window.until(|x| x["browser"]["shown"] == true && x["browser"]["prompt"] == false);

    window.click(centre(&buttons[4]["rect"]));
    window.until(|x| x["terminal"]["shown"] == true && x["terminal"]["tabs"].as_array().is_some_and(|t| !t.is_empty()));
    window.key("ctrl+shift+w");
    window.until(|x| x["terminal"]["tabs"].as_array().is_some_and(Vec::is_empty));
}

#[test]
fn a_bot_session_has_its_picture_a_telemetry_strip_with_no_folder_and_bottom_rows_in_order() {
    let desk = Desk::new();
    let window = open_with_account(&desk);
    let u = window.until(|x| x["toolbar"]["shown"] == true && x["sidebar"]["shown"] == true);

    // Nothing selected: the path bar is never empty and its source is never "none".
    let bar0 = &u["path_bar"];
    assert!(bar0["text"].as_str().is_some_and(|t| !t.is_empty()) && bar0["source"] != "none", "{bar0}");

    window.menu_click(SESSION, "New Bot session");
    window.until(|x| step_title(&x["panel"]) == "New Bot session - step 1 of 3 - Choose" && x["panel"]["form"]["folder"] == "");
    window.key("shift+Return");
    window.until(|x| x["panel"]["form"]["wizard"]["page"] == 1);
    window.key("Return");
    window.until(|x| x["panel"]["form"]["wizard"]["page"] == 2);
    window.key("Return");

    let home = window.until(|x| x["panel"].is_null() && x["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1) && x["telemetry"]["shown"] == true);
    let tab = &home["tabs"]["items"][0];
    assert!(tab["global"] == true && tab["picture"] == "bot", "{tab}");
    assert!(home["telemetry"]["cwd_text"] == "" && home["telemetry"]["cwd_rect"].is_null(), "{}", home["telemetry"]);
    let path_text = home["path_bar"]["text"].as_str().unwrap();
    assert!(!path_text.contains("Home") && !path_text.contains("Global") && !path_text.is_empty(), "{}", home["path_bar"]);

    // Bottom rows: hint last, path bar directly above hint, telemetry strip above path bar.
    let width = home["layout"]["window_size"][0].as_f64().unwrap();
    let height = home["layout"]["window_size"][1].as_f64().unwrap();
    let bar = &home["path_bar"];
    let bar_r = rect(&bar["rect"]);
    let hint_r = rect(&bar["hint_rect"]);
    assert!(hint_r[0] == 0.0 && hint_r[2] == width && hint_r[3] == height && hint_r[3] - hint_r[1] >= 16.0, "hint={hint_r:?} size=({width}, {height})");
    assert!(bar_r[0] == 0.0 && bar_r[2] == width && bar_r[3] == hint_r[1] && bar_r[3] - bar_r[1] >= 16.0, "bar={bar_r:?} hint={hint_r:?}");
    assert!(bar["telem_rect"].is_null() || rect(&bar["telem_rect"])[3] <= bar_r[1], "{bar}");
    assert!(home["hint"].as_str().unwrap().contains("Ctrl+N"), "{}", home["hint"]);
}

#[test]
fn the_sidebar_runs_from_the_top_and_the_menu_toolbar_and_dropdowns_stay_to_its_right() {
    let desk = Desk::new();
    let window = open_with_account(&desk);
    let u = window.until(|x| x["toolbar"]["shown"] == true && x["sidebar"]["shown"] == true && x["start_screen"].as_str().is_some_and(|s| !s.is_empty()));
    let list_w = u["layout"]["list_w"].as_f64().unwrap();
    assert!(list_w > 100.0, "{list_w}");

    // Sidebar tabs start at the very top of the window and stay inside the left column.
    let sb = &u["sidebar"];
    let dir_r = rect(&sb["dir_tab_rect"]);
    let chats_r = rect(&sb["chats_tab_rect"]);
    assert!(dir_r[1] <= 4.0 && chats_r[1] <= 4.0, "dir={dir_r:?} chats={chats_r:?}");
    assert!(dir_r[0] < list_w && chats_r[2] <= list_w, "dir={dir_r:?} chats={chats_r:?} list_w={list_w}");

    // Menu bar, toolbar, and the box of the language all sit to the right of the left column.
    let titles = u["menu"]["titles"].as_array().unwrap();
    assert!(titles.iter().all(|t| rect(&t["rect"])[0] >= list_w), "{titles:?} list_w={list_w}");
    let buttons = u["toolbar"]["buttons"].as_array().unwrap();
    assert!(buttons.iter().all(|b| rect(&b["rect"])[0] >= list_w), "{buttons:?} list_w={list_w}");
    assert!(rect(&u["language_box"]["rect"])[0] >= list_w, "{} list_w={list_w}", u["language_box"]);

    // Clicking Chats at the very top reaches the sidebar, not the menu bar.
    window.click(centre(&sb["chats_tab_rect"]));
    window.until(|x| x["sidebar"]["tab"] == "chats");

    // Every dropdown opens to the right of the sidebar column.
    for index in 0..titles.len() {
        window.click_menu_title(index);
        let menu = wait_for(|| window.open_menu(index));
        let items = menu["items"].as_array().unwrap();
        assert!(items.iter().all(|i| rect(&i["rect"])[0] >= list_w), "menu {index}: {items:?} list_w={list_w}");
        window.close_menu();
    }
}

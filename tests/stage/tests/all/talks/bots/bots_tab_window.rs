//! M27-P04 in the real window: the Bots tab is the third tab of the left side; it lists the Bots the window knows (a Bot of a folder, then the global Bots) and ends with the line that makes a global
//! Bot; the robot of the toolbar says what it does for the folder the window shows (`Make a Bot for this folder`, then `This folder has its Bot`), and the toolbar is in the owner's order.

use super::common::shot_m25;
use lico_stage::{centre, flows, Desk, Window};
use serde_json::{json, Value};

fn buttons(w: &Window) -> Vec<Value> {
    w.when(|u| {
        let bs = u["toolbar"]["buttons"].as_array()?;
        (!bs.is_empty() && bs.iter().all(|x| x["rect"].is_array())).then(|| bs.clone())
    })
}

#[test]
fn the_toolbar_is_in_the_owners_order_with_the_theme_alone_at_the_right() {
    let desk = Desk::new();
    desk.host(0, &flows::three_programs(&desk.folder, "yes"));
    let w = desk.open();
    let bar = buttons(&w);
    let ids: Vec<&str> = bar.iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["accounts", "new_bot", "new_session", "new_browser", "new_terminal", "dashboard", "words", "call_tab", "fold_answers", "chat_verbosity", "theme"]);
    let gap = |a: usize, b: usize| bar[b]["rect"][0].as_f64().unwrap() - bar[a]["rect"][2].as_f64().unwrap();
    assert!(gap(1, 2) < gap(0, 1) && gap(2, 3) > gap(1, 2) && gap(3, 4) < gap(2, 3) && gap(3, 4) < gap(4, 5) && gap(6, 7) > gap(7, 8), "icons are grouped");
    let n = bar.len();
    assert!(
        bar[n - 5]["rect"][0].as_f64().unwrap() > 900.0
            && bar[n - 4]["rect"][0].as_f64().unwrap() > bar[n - 5]["rect"][2].as_f64().unwrap()
            && bar[n - 3]["rect"][0].as_f64().unwrap() > bar[n - 4]["rect"][2].as_f64().unwrap()
            && bar[n - 2]["rect"][0].as_f64().unwrap() > bar[n - 3]["rect"][2].as_f64().unwrap()
            && bar[n - 1]["rect"][0].as_f64().unwrap() > bar[n - 2]["rect"][2].as_f64().unwrap()
            && bar[n - 6]["rect"][2].as_f64().unwrap() < 700.0,
        "words (spaced ahead of call_tab), call_tab, fold_answers, chat_verbosity and theme sit at the right edge"
    );
    shot_m25(&w, "project_1_toolbar.png");
}

#[test]
fn the_bots_tab_lists_the_bot_of_the_folder_and_ends_with_the_line_of_a_global_bot_and_the_robot_follows_the_folder() {
    let desk = Desk::new();
    let work = flows::project(desk.folder.path(), "repo");
    desk.host(0, &flows::three_programs(&desk.folder, "yes"));
    desk.last_in(&work, json!({}));

    let w = desk.open();
    let mut conn = desk.conn();
    let made = conn.ok(json!({"op": "session.create", "kind": "claude", "cwd": &work}));
    let sid = made["session"].as_str().unwrap().to_string();
    let tab_sid = w.when(|u| u["tabs"]["items"].as_array()?.first()?.get("session")?.as_str().map(str::to_string));
    assert_eq!(tab_sid, sid);
    w.click(w.tab_body(&tab_sid));
    w.until(|u| {
        u["toolbar"]["buttons"]
            .as_array()
            .and_then(|bs| bs.iter().find(|b| b["id"] == "new_bot"))
            .is_some_and(|b| b["label"] == "Make a Bot for this folder")
    });

    let pinned = conn.ok(json!({"op": "bot.pin", "dir": &work, "kind": "claude"}));
    w.until(|u| u["rows"].as_array().is_some_and(|rs| rs.len() == 2));
    let global_one = conn.ok(json!({"op": "session.create", "kind": "claude"}));
    w.until(|u| u["rows"].as_array().is_some_and(|rs| rs.len() == 3));

    let bots_tab = w.ui()["sidebar"]["bots_tab_rect"].clone();
    w.click(centre(&bots_tab));
    let side = w.when(|u| {
        let s = &u["sidebar"];
        (s["tab"] == "bots" && s["bots_lines"].as_array().is_some_and(|ls| !ls.is_empty())).then(|| s.clone())
    });
    assert_eq!(side["tab_labels"], json!(["Directories", "Chats", "Bots"]));
    assert_eq!(side["bots_lines"], json!([&pinned["session"], &global_one["session"], ""]));
    shot_m25(&w, "project_2_bots_tab.png");

    let dir_tab = w.ui()["sidebar"]["dir_tab_rect"].clone();
    w.click(centre(&dir_tab));
    w.until(|u| u["sidebar"]["tab"] == "directories");
}

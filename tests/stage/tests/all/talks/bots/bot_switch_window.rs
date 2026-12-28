//! M25-P37b in the real window: every tab of a session of the Bots place carries a slide switch, right of the title and before the close cross; a click on it pins the session in the folder the left
//! side shows, the tab becomes the first of the tabs, and a click on the switch of a pinned Bot lets it go and puts it back in the Bots place.

use super::common::{bot_list, canonical, note_of, settled, shot_m25, start_after, starts, wait_idle_with_seq, wait_working};
use lico_stage::{centre, flows, wait_upto, Conn, Desk, Window};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

fn seed_sessions(conn: &mut Conn, specs: &[(&str, Option<&Path>)]) -> BTreeMap<String, String> {
    let mut made = BTreeMap::new();
    for (name, folder) in specs {
        let mut req = json!({"op": "session.create", "kind": "claude", "name": name});
        if let Some(dir) = folder {
            req["cwd"] = json!(dir);
        }
        let reply = conn.ok(req);
        let sid = reply["session"].as_str().unwrap().to_string();
        conn.ok(json!({"op": "input", "session": &sid, "generation": &reply["generation"], "request_id": format!("r-{name}"), "text": format!("hello {name}")}));
        made.insert((*name).to_string(), sid);
    }
    for sid in made.values() {
        wait_idle_with_seq(conn, sid, Duration::from_secs(30));
    }
    made
}

fn ready(w: &Window, count: usize) -> Value {
    w.send("load");
    w.until(|u| {
        u["sidebar"]["shown"] == true
            && u["tabs"]["items"].as_array().is_some_and(|ts| ts.len() == count && ts.iter().all(|t| t["rect"].is_array()))
    })
}

fn order_of(u: &Value) -> Vec<String> {
    u["tabs"]["items"].as_array().unwrap().iter().map(|t| t["session"].as_str().unwrap().to_string()).collect()
}

fn order(w: &Window) -> Vec<String> {
    order_of(&w.ui())
}

fn open_tab(w: &Window, sid: &str) {
    let t = w.tab(sid);
    let r = &t["rect"];
    w.click((r[0].as_f64().unwrap() + 12.0, (r[1].as_f64().unwrap() + r[3].as_f64().unwrap()) / 2.0));
    wait_upto(Duration::from_secs(10), || (w.tab(sid)["selected"] == true).then_some(()));
}

fn slide(w: &Window, sid: &str) {
    let rect = w.tab(sid)["switch_rect"].clone();
    w.click(centre(&rect));
}

#[test]
fn the_switch_is_seen_on_each_tab_of_the_bots_place_between_the_title_and_the_cross_and_on_no_other() {
    let desk = Desk::new();
    let api = desk.folder.folder("api");
    desk.host(0, &flows::three_programs(&desk.folder, "yes"));
    let mut conn = desk.conn();
    let made = seed_sessions(&mut conn, &[("api", Some(&api)), ("alpha", None), ("beta", None)]);

    let w = desk.open();
    ready(&w, 3);
    for name in ["alpha", "beta"] {
        let t = w.tab(&made[name]);
        let s = &t["switch_rect"];
        assert!(s.is_array() && t["pinned"] == false, "{name}: {t}");
        let r = &t["rect"];
        let c = &t["close_rect"];
        assert!(r[0].as_f64().unwrap() < s[0].as_f64().unwrap() && s[2].as_f64().unwrap() <= c[0].as_f64().unwrap() && c[2].as_f64().unwrap() <= r[2].as_f64().unwrap() + 1.0, "{name}: {t}");
        assert!(s[1].as_f64().unwrap() <= r[1].as_f64().unwrap() + 1.0 && s[3].as_f64().unwrap() >= r[3].as_f64().unwrap() - 2.0, "the box of a click is the whole height of the tab");
        assert!(s[2].as_f64().unwrap() - s[0].as_f64().unwrap() >= 24.0, "a bar that is seen, not a dot");
    }
    let api_tab = w.tab(&made["api"]);
    assert!(api_tab["switch_rect"].is_null() && api_tab["pinned"] == false, "a session in a folder that is no Bot's has none");
    let alpha_tab = w.tab(&made["alpha"]);
    assert!(alpha_tab["switch_rect"][0].as_f64().unwrap() > alpha_tab["rect"][0].as_f64().unwrap() + 40.0, "the title has its room to the left of it");
    shot_m25(&w, "switch_1_off.png");
}

#[test]
fn a_slide_pins_the_session_in_the_folder_on_the_left_first_in_the_row_and_a_second_slide_lets_it_go_and_a_refusal_is_one_line() {
    let desk = Desk::new();
    let a = desk.folder.folder("api");
    let b = desk.folder.folder("web");
    let (a_canon, b_canon) = (canonical(&a), canonical(&b));
    desk.host(0, &flows::three_programs(&desk.folder, "yes"));
    let mut conn = desk.conn();
    let made = seed_sessions(&mut conn, &[("api", Some(&a)), ("web", Some(&b)), ("alpha", None), ("beta", None)]);
    desk.last_in(&a, json!({}));

    let w = desk.open();
    ready(&w, 3);
    open_tab(&w, &made["api"]);
    w.until(|u| u["sidebar"]["cwd"] == a_canon);
    let count = settled(&desk.folder);
    slide(&w, &made["alpha"]);
    let seen = wait_upto(Duration::from_secs(30), || {
        let e = conn.session(&made["alpha"]);
        e["bot"].as_str().is_some_and(|s| !s.is_empty()).then_some(e)
    });
    assert_eq!(seen["cwd"], a_canon, "pinned in the folder the left side shows");
    let moved = start_after(&desk.folder, count);
    assert!(moved.cwd.as_deref() == Some(a_canon.as_str()) && moved.argv.iter().any(|x| x == "--resume") && note_of(&moved).contains("pinned Bot"), "{moved:?}");
    wait_upto(Duration::from_secs(30), || (order(&w).first() == Some(&made["alpha"]) && w.tab(&made["alpha"])["pinned"] == true).then_some(()));
    let pinned_flags: Vec<bool> = w.ui()["tabs"]["items"].as_array().unwrap().iter().map(|t| t["pinned"].as_bool().unwrap()).collect();
    assert_eq!(pinned_flags, [true, false, false], "only the Bot is on, and it is the first tab");
    let row_bot = w.ui()["rows"].as_array().unwrap().iter().find(|r| r["session"] == made["alpha"]).unwrap()["bot"].clone();
    assert_eq!(row_bot, seen["bot"]);
    shot_m25(&w, "switch_2_pinned.png");

    // the folder of the Bot is the address of its tab
    open_tab(&w, &made["alpha"]);
    let expected_addr = format!("lico://bots/{}", a_canon.trim_start_matches('/'));
    w.until(|u| u["path_bar"]["text"] == expected_addr);

    // a second Bot in the same folder is refused, in one line, and nothing moves
    let count = settled(&desk.folder);
    slide(&w, &made["beta"]);
    let line = w.when(|u| u["header"].as_str().filter(|h| h.contains("Pin: this folder has a Bot already")).map(str::to_string));
    assert!(!line.contains('\n') && w.tab(&made["beta"])["pinned"] == false && order(&w).first() == Some(&made["alpha"]));
    assert_eq!(starts(&desk.folder).len(), count, "no program was stopped for a refusal");

    // a Bot in another folder: the newest pin is the first tab
    w.walk(&["..", "web"]);
    w.until(|u| u["sidebar"]["cwd"] == b_canon && order_of(u) == [made["alpha"].clone(), made["web"].clone(), made["beta"].clone()]);
    slide(&w, &made["beta"]);
    wait_upto(Duration::from_secs(30), || {
        let ord = order(&w);
        (ord.len() >= 2 && ord[0] == made["beta"] && ord[1] == made["alpha"]).then_some(())
    });
    assert_eq!(conn.session(&made["beta"])["cwd"], b_canon);
    let top2: Vec<bool> = w.ui()["tabs"]["items"].as_array().unwrap().iter().take(2).map(|t| t["pinned"].as_bool().unwrap()).collect();
    assert_eq!(top2, [true, true]);
    shot_m25(&w, "switch_3_two_pinned.png");

    // letting go: the session goes back to the Bots place and is no longer among the first tabs
    slide(&w, &made["alpha"]);
    wait_upto(Duration::from_secs(30), || {
        let e = conn.session(&made["alpha"]);
        (e["bot"].as_str().unwrap_or("").is_empty() && e["cwd"].as_str().unwrap_or("").is_empty()).then_some(())
    });
    wait_upto(Duration::from_secs(30), || {
        let ord = order(&w);
        (w.tab(&made["alpha"])["pinned"] == false && ord.first() == Some(&made["beta"])).then_some(())
    });
    assert!(w.tab(&made["alpha"])["switch_rect"].is_array(), "back in the Bots place it has its switch, off");
    wait_upto(Duration::from_secs(10), || (w.tab(&made["alpha"])["selected"] == true && w.ui()["path_bar"]["text"] == "lico://bots").then_some(()));
    shot_m25(&w, "switch_4_let_go.png");

    // the light theme is the same switch in the other colours
    let theme_rect = w.when(|u| u["toolbar"]["buttons"].as_array()?.iter().find(|b| b["id"] == "theme" && b["rect"].is_array()).map(|b| b["rect"].clone()));
    let was: Vec<Value> = w.ui()["tabs"]["items"].as_array().unwrap().iter().map(|t| t["switch_rect"].clone()).collect();
    w.click(centre(&theme_rect));
    w.until(|u| u["theme"]["choice"] == "light");
    let now_rects: Vec<Value> = w.ui()["tabs"]["items"].as_array().unwrap().iter().map(|t| t["switch_rect"].clone()).collect();
    assert_eq!(now_rects, was, "the theme changes the colours, not the places");
    shot_m25(&w, "switch_6_light.png");
}

#[test]
fn a_codex_session_slides_into_the_folder_like_a_claude_one_and_a_turn_that_runs_is_refused_in_a_line_and_nothing_is_stopped() {
    let desk = Desk::new();
    desk.host(0, &flows::three_programs(&desk.folder, "yes"));
    let mut conn = desk.conn();
    let mut made = BTreeMap::new();
    for (name, kind) in [("gamma", "codex"), ("delta", "claude")] {
        let reply = conn.ok(json!({"op": "session.create", "kind": kind, "name": name}));
        let sid = reply["session"].as_str().unwrap().to_string();
        conn.ok(json!({"op": "input", "session": &sid, "generation": &reply["generation"], "request_id": format!("r-{name}"), "text": format!("hello {name}")}));
        made.insert(name.to_string(), sid);
    }
    for sid in made.values() {
        wait_idle_with_seq(&mut conn, sid, Duration::from_secs(30));
    }
    let g_delta = conn.session(&made["delta"])["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": &made["delta"], "generation": g_delta, "request_id": "r-slow", "text": "slow:25"}));
    wait_working(&mut conn, &made["delta"], Duration::from_secs(20));

    let w = desk.open();
    ready(&w, 2);
    let count = starts(&desk.folder).len();
    slide(&w, &made["delta"]);
    let line = wait_upto(Duration::from_secs(30), || w.ui()["header"].as_str().filter(|h| h.contains("Pin: wait until the answer is done")).map(str::to_string));
    assert!(!line.contains('\n') && w.tab(&made["delta"])["pinned"] == false && conn.session(&made["delta"]).get("bot").is_none());
    assert!(bot_list(&mut conn)["bots"] == json!([]) && starts(&desk.folder).len() == count, "nothing was stopped");

    slide(&w, &made["gamma"]);
    let seen = wait_upto(Duration::from_secs(30), || {
        let e = conn.session(&made["gamma"]);
        e["bot"].as_str().is_some_and(|s| !s.is_empty()).then_some(e)
    });
    assert_eq!(seen["cwd"], w.ui()["sidebar"]["cwd"], "pinned in the folder the left side shows");
    wait_upto(Duration::from_secs(30), || (order(&w).first() == Some(&made["gamma"]) && w.tab(&made["gamma"])["pinned"] == true).then_some(()));
    wait_upto(Duration::from_secs(30), || {
        let e = conn.session(&made["gamma"]);
        (e["state"] == "running" && e["activity"] == "idle").then_some(())
    });
    shot_m25(&w, "switch_5_codex_pinned.png");
}

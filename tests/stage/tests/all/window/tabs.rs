//! The strip of tabs: their order, where a dragged one lands, and which of them are there for the folder on the left. A place is read from the settled window (`Window::settled`).

use lico_stage::flows::{idle_after, project, says, three_programs};
use lico_stage::{centre, claude_args, new_session, unsettled, wait_for, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};
use std::path::Path;

fn order(account: &Value) -> Vec<String> {
    account["tabs"]["items"].as_array().unwrap().iter().map(|tab| tab["session"].as_str().unwrap().to_string()).collect()
}

fn ordered(window: &Window, expected: &[&str]) -> Value {
    wait_for(|| Some(window.settled()).filter(|account| order(account) == expected))
}

fn front(window: &Window, session: &str) {
    window.click(window.tab_body(session));
    window.until(|u| u["selected"] == session);
}

/// The sessions in the order of the host.
fn hosts(conn: &mut Conn) -> Vec<String> {
    conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().map(|s| s["session"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_session_that_speaks_keeps_its_tab_and_a_press_reaches_the_tab_it_names() {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let (one, _) = new_session(&mut conn, "claude", json!({"name": "one"}));
    let (two, generation) = new_session(&mut conn, "claude", json!({"name": "two"}));
    let window = desk.open();
    let before = ordered(&window, &[&one, &two]);
    let frame = |name: &str| before["frame"][name].as_u64().unwrap();
    assert!(frame("listings") >= 1 && frame("listing_drawn") >= frame("listing_wanted") && frame("listing_wanted") >= 1, "{}", before["frame"]);
    let active = |conn: &mut Conn, session: &str| conn.session(session)["last_active_at"].as_i64().unwrap();
    let newest = active(&mut conn, &one).max(active(&mut conn, &two));
    wait_until(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 > newest); // the time of an activity is in whole seconds: the next one must be a later one
    says(&mut conn, &two, generation, "lines:2");
    wait_until(|| conn.session(&two)["activity"] == "idle" && active(&mut conn, &two) > newest);
    let after = window.settled();
    assert_eq!(order(&after), [one.as_str(), &two], "the session that spoke is still the last tab");
    for row in after["rows"].as_array().unwrap() {
        assert_eq!(row["last_active_at"], active(&mut conn, row["session"].as_str().unwrap()));
    }
    for session in [&one, &two, &one] {
        front(&window, session);
    }
}

/// Presses the tab of `session`, brings it to `to` in a few moves and holds it there; what the window says of its tabs then.
fn held(window: &Window, session: &str, to: (f64, f64)) -> Value {
    let from = window.tab_body(session);
    let (x, y, ..) = window.display.place(window.id());
    let point = |at: (f64, f64)| window.display.point(at.0.trunc() + f64::from(x), at.1.trunc() + f64::from(y));
    point(from);
    window.display.button(1, true);
    for step in 1..=4 {
        let part = f64::from(step) / 4.0;
        point((from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part));
    }
    window.when(|u| (u["selected"] == session && u["tabs"]["drag"].is_object()).then(|| u["tabs"].clone()))
}

fn let_go(window: &Window) {
    window.display.button(1, false);
}

/// A point at the front edge of a tab: a tab let go there lands before it.
fn gap_before(window: &Window, session: &str) -> (f64, f64) {
    let rect = window.tab(session)["rect"].take();
    (rect[0].as_f64().unwrap() + 4.0, centre(&rect).1)
}

/// M29-P18: the bar in the gap says where the tab would land, and the release asks the host, so another window or a restart shows the same order.
#[test]
fn a_dragged_tab_stands_where_it_was_let_go_for_the_window_and_the_host_and_a_pinned_bot_stays_first() {
    let desk = Desk::new();
    let work = project(desk.folder.path(), "repo");
    desk.host(0, &three_programs(&desk.folder, "yes"));
    desk.last_in(&work, json!({}));
    let window = desk.open();
    let mut conn = desk.conn();
    let bot = conn.ok(json!({"op": "bot.pin", "dir": work, "kind": "claude"}))["session"].as_str().unwrap().to_string();
    let [a, b, c] = ["one", "two", "three"].map(|name| new_session(&mut conn, "claude", json!({"name": name})).0);
    ordered(&window, &[&bot, &a, &b, &c]);
    let mut others = || hosts(&mut conn).into_iter().filter(|s| *s != bot).collect::<Vec<_>>();
    let no_drag = |window: &Window| window.until(|u| u["tabs"]["drag"].is_null());

    // the last tab goes between the first two
    held(&window, &c, gap_before(&window, &b));
    let tabs = window.when(|u| u["tabs"]["drag"]["mark_x"].is_number().then(|| u["tabs"].clone())); // the bar is placed by the frame that draws it
    let edge = |session: &str, side: usize| tabs["items"].as_array().unwrap().iter().find(|t| t["session"] == session).unwrap()["rect"][side].as_f64().unwrap();
    let drag = &tabs["drag"];
    assert!(drag["session"] == c.as_str() && drag["lands"] == true && drag["before"] == b.as_str(), "{drag}");
    let mark = drag["mark_x"].as_f64().unwrap();
    assert!(edge(&a, 2) <= mark && mark <= edge(&b, 0), "the bar stands in the gap between the two: {tabs}");
    assert_eq!(order(&window.settled()), [&bot, &a, &b, &c].map(String::as_str), "nothing moves while the button is held");
    assert_eq!(others(), [&a, &b, &c].map(String::as_str));
    let_go(&window);
    ordered(&window, &[&bot, &a, &c, &b]);
    no_drag(&window);
    assert_eq!(others(), [&a, &c, &b].map(String::as_str), "every window and a restart show the order of the host");

    // over the pinned Bot it becomes the first after it
    let tabs = held(&window, &b, window.tab_body(&bot));
    assert!(tabs["drag"]["lands"] == true && tabs["drag"]["before"] == a.as_str(), "{}", tabs["drag"]);
    let_go(&window);
    ordered(&window, &[&bot, &b, &a, &c]);
    assert_eq!(others(), [&b, &a, &c].map(String::as_str));

    // past the last tab is the last place
    let last = window.tab(&c)["rect"].take();
    let tabs = held(&window, &b, (last[2].as_f64().unwrap() + 40.0, centre(&last).1));
    assert!(tabs["drag"]["lands"] == true && tabs["drag"]["before"].is_null(), "{}", tabs["drag"]);
    let_go(&window);
    ordered(&window, &[&bot, &a, &c, &b]);
    assert_eq!(others(), [&a, &c, &b].map(String::as_str));

    // far below the strip, Escape, a pull at the pinned tab and a plain click move nothing
    let gap = gap_before(&window, &a);
    let tabs = held(&window, &b, (gap.0, gap.1 + 300.0));
    assert_eq!(tabs["drag"], json!({"session": b, "lands": false, "before": null, "mark_x": null}));
    let_go(&window);
    no_drag(&window);
    assert_eq!(held(&window, &b, gap)["drag"]["before"], a.as_str());
    window.key("Escape");
    assert!(window.ui()["tabs"]["drag"].is_null(), "Escape lets the tab go where it was");
    let_go(&window);
    window.drag(window.tab_body(&bot), gap, 3);
    window.until(|u| u["selected"] == bot.as_str());
    assert!(window.ui()["tabs"]["drag"].is_null());
    front(&window, &c);
    assert_eq!(order(&window.settled()), [&bot, &a, &c, &b].map(String::as_str));
    assert_eq!(others(), [&a, &c, &b].map(String::as_str));
    assert!(window.ui()["sidebar"]["dirmenu"]["flash"].is_null(), "no refusal was shown");
}

#[test]
fn a_pinned_bots_tab_cannot_be_dragged() {
    let desk = Desk::new();
    let work = project(desk.folder.path(), "repo");
    desk.host(0, &three_programs(&desk.folder, "yes"));
    desk.last_in(&work, json!({}));
    let window = desk.open();
    let mut conn = desk.conn();
    let bot = conn.ok(json!({"op": "bot.pin", "dir": work, "kind": "claude"}))["session"].as_str().unwrap().to_string();
    let (a, _) = new_session(&mut conn, "claude", json!({"name": "one"}));
    ordered(&window, &[&bot, &a]);
    let (from, to) = (window.tab_body(&bot), window.tab_body(&a));
    window.display.point(from.0, from.1);
    window.display.button(1, true);
    for x in [to.0 - 6.0, to.0, to.0 + 3.0] {
        window.display.point(x, to.1);
    }
    window.until(|u| u["selected"] == bot.as_str());
    assert!(window.ui()["tabs"]["drag"].is_null());
    let_go(&window);
    assert_eq!(order(&window.settled()), [&bot, &a].map(String::as_str));
}

/// M29-P20 (the owner's answer to the card OD-235).
#[test]
fn a_tab_that_is_closed_and_opened_again_is_the_last_one_and_no_other_moves() {
    let desk = Desk::new();
    let work = project(desk.folder.path(), "repo");
    desk.host(0, &claude_args(&desk.folder));
    desk.last_in(&work, json!({}));
    let mut conn = desk.conn();
    let made = ["one", "two", "three"].map(|name| new_session(&mut conn, "claude", json!({"name": name, "cwd": work})));
    let [one, two, three] = [&made[0].0, &made[1].0, &made[2].0].map(String::as_str);
    says(&mut conn, one, made[0].1, "lines:2"); // it has a conversation: the cross dismisses its tab and deletes nothing
    idle_after(&mut conn, one, 2);
    let window = desk.open();
    ordered(&window, &[one, two, three]);
    assert_eq!(hosts(&mut conn), [one, two, three]);

    window.click(centre(&window.tab(one)["close_rect"]));
    wait_until(|| {
        let now = conn.session(one);
        now["tab_closed"] == true && now["state"] == "disconnected"
    });
    ordered(&window, &[two, three]);
    assert_eq!(hosts(&mut conn), [one, two, three], "the host keeps the session at its place");
    let places = |window: &Window| [two, three].map(|session| window.tab(session)["rect"].take());
    let before = places(&window);

    // its card in Chats brings it back, last and in front
    window.click(centre(&window.ui()["sidebar"]["chats_tab_rect"]));
    let card = window.when(|u| {
        let side = &u["sidebar"];
        side["chats_entries"].as_array().filter(|_| side["chats_loading"] == false)?.iter().find(|e| e["open_session"] == one && e["rect"].is_array()).cloned()
    });
    assert_eq!(card["state"], "closed", "{card}");
    window.click(centre(&card["rect"]));
    window.until(|u| u["selected"] == one);
    wait_until(|| {
        let now = conn.session(one);
        now["state"] == "running" && now.get("tab_closed").is_none()
    });
    ordered(&window, &[two, three, one]);
    assert_eq!(hosts(&mut conn), [two, three, one], "the list of the host is in the order of the tabs");
    assert_eq!(places(&window), before, "no other tab moved");
}

/// The account of a window that lists `s1`, idle.
fn account(listings: i64, wanted: i64, drawn: i64, active: i64) -> Value {
    json!({"frame": {"listings": listings, "listing_wanted": wanted, "listing_drawn": drawn}, "rows": [{"session": "s1", "state": "running", "activity": "idle", "last_active_at": active}]})
}

#[test]
fn an_account_is_settled_when_its_rows_are_what_the_host_says_and_its_frame_is_of_its_last_list() {
    // a session without a provider is no row of the window
    let host = |active: i64, state: i64| {
        json!({"sessions": [{"session": "s1", "provider": "claude", "state": "running", "activity": "idle", "last_active_at": active, "state_at": state}, {"session": "synthetic", "state": "running"}]})
    };
    let now = host(7, 3);
    assert_eq!(unsettled(&now, &account(9, 4, 4, 7)), None, "five lists since then changed nothing");
    assert!(unsettled(&now, &account(4, 4, 4, 5)).unwrap().contains("s1"), "an older time of activity");
    assert!(unsettled(&now, &account(0, 0, 0, 7)).is_some(), "no list was taken yet");
    assert!(unsettled(&now, &account(4, 4, 3, 7)).unwrap().contains("a frame is owed"));
    // a state that changed after the last activity: the window keeps the later of the two as the time of the row
    assert_eq!(unsettled(&host(2, 7), &account(9, 4, 4, 7)), None);
}

/// The terminals and the pages the strip shows.
fn terminals(window: &Window) -> Vec<String> {
    window.terminal()["tabs"].as_array().unwrap().iter().filter(|t| t["rect"].is_array()).map(|t| t["id"].as_str().unwrap().to_string()).collect()
}

fn pages(window: &Window) -> Vec<String> {
    window.browser()["strip"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_string()).collect()
}

fn of_folder(window: &Window, folder: &Path) -> Value {
    wait_for(|| Some(window.settled()).filter(|account| account["tabs"]["folder"]["workspace"] == folder.to_str().unwrap()))
}

/// M29-P19 (the owner, 2026-12-22): once the folder is decided the sessions, the pages and the terminals that belong to it are shown, and none of another folder.
#[test]
fn the_strip_shows_the_tabs_of_the_folder_on_the_left_and_a_box_says_what_waits_elsewhere() {
    let desk = Desk::new();
    desk.plain_shell();
    desk.fake_engine();
    desk.host(0, &three_programs(&desk.folder, "yes"));
    let base = desk.folder.path().canonicalize().unwrap();
    let (one, two) = (project(&base, "one"), project(&base, "two"));
    std::fs::create_dir(one.join("src")).unwrap();
    let mut conn = desk.conn();
    let mut made = |name: &str, more: Value| {
        let mut more = more;
        more["name"] = name.into();
        new_session(&mut conn, "claude", more)
    };
    let (a1, _) = made("a1", json!({"cwd": one}));
    let (a2, generation) = made("a2", json!({"cwd": one.join("src")})); // a folder inside the project is the same project
    let (b1, _) = made("b1", json!({"cwd": two}));
    let (bot, _) = made("bot", json!({})); // a session of no folder
    let far = conn.ok(json!({"op": "terminal.open", "cwd": two, "shell": "/bin/sh", "workspace": two}))["tab"].as_str().unwrap().to_string();
    desk.last_in(&one, json!({}));
    let window = desk.open();

    window.side(Some(&one));
    let first = of_folder(&window, &one);
    assert_eq!(order(&first), [&a1, &a2, &bot].map(String::as_str), "the ones of this project and the one of no folder");
    assert!(first["tabs"]["folder"]["elsewhere"].is_null(), "nothing waits elsewhere");
    window.until(|u| u["terminal"]["listed"] == true);
    assert!(terminals(&window).is_empty(), "the terminal of the other project is no tab here");

    // a terminal and a page opened here belong here, also for the host
    front(&window, &a1);
    window.open_terminal();
    let mine = window.when(|u| u["terminal"]["tabs"].as_array()?.iter().find(|t| t["id"] != far.as_str()).map(|t| t["id"].as_str().unwrap().to_string()));
    wait_until(|| terminals(&window) == [mine.as_str()]);
    let listed = conn.ok(json!({"op": "terminal.list"}));
    let mut places: Vec<_> = listed["terminals"].as_array().unwrap().iter().map(|t| (t["tab"].as_str().unwrap(), t["workspace"].as_str().unwrap())).collect();
    places.sort();
    let mut expected = [(far.as_str(), two.to_str().unwrap()), (mine.as_str(), one.to_str().unwrap())];
    expected.sort();
    assert_eq!(places, expected);
    let page = window.open_page("https://pages.test/start", false);
    assert_eq!(pages(&window), [page.as_str()]);
    let listed = conn.ok(json!({"op": "browser.list"}));
    assert!(listed["tabs"].as_array().unwrap().iter().map(|t| (&t["tab"], &t["workspace"])).eq([(&json!(page), &json!(one))]), "{listed}");

    // M29-P22: every tab begins with the picture of its kind. The pointer leaves the button it pressed: the box that explains it would lie over the pictures.
    window.point((700.0, 500.0));
    let drawn = wait_for(|| {
        let tabs = window.settled()["tabs"].take();
        let shown = tabs["browser_items"].as_array().is_some_and(|all| all.iter().map(|e| &e["id"]).eq([page.as_str()]));
        (shown && terminals(&window) == [mine.as_str()]).then_some(tabs)
    });
    let mut pictures = Vec::new();
    let front_word = |label: &Value| label.as_str().unwrap().split(' ').next().unwrap().to_string();
    for (tab, (session, picture, name)) in drawn["items"].as_array().unwrap().iter().zip([(&a1, "claude", "a1"), (&a2, "claude", "a2"), (&bot, "bot", "bot")]) {
        assert!(tab["session"] == session.as_str() && tab["picture"] == picture && front_word(&tab["label"]) == name, "{tab}");
        pictures.push(tab.clone());
    }
    pictures.extend(drawn["browser_items"].as_array().unwrap().iter().filter(|t| t["picture"] == "browser").cloned());
    pictures.extend(window.terminal()["tabs"].as_array().unwrap().iter().filter(|t| t["id"] == mine.as_str() && t["picture"] == "terminal").cloned());
    assert_eq!(pictures.len(), 5, "{pictures:?}");
    let shot = window.shot();
    for tab in &pictures {
        let [left, top, right, bottom] = [0, 1, 2, 3].map(|n| tab["picture_rect"][n].as_f64().unwrap());
        assert!(tab["rect"][0].as_f64() <= Some(left) && Some(right) <= tab["rect"][2].as_f64() && right - left >= 8.0, "{tab}");
        assert!(shot.bright((left as usize, top as usize, right as usize, bottom as usize), 120) > 8, "no picture is drawn at the front of {tab}");
    }

    // the left side goes to the other project
    window.walk(&["..", "two"]);
    window.side(Some(&two));
    assert_eq!(order(&of_folder(&window, &two)), [&b1, &bot].map(String::as_str), "the tab of no folder is in both");
    assert!(pages(&window) == [page.as_str()] && window.browser()["shown"] == true, "the page in front keeps its tab, whatever folder it is of");
    assert_eq!(terminals(&window), [far.as_str()]);
    front(&window, &b1);
    wait_until(|| pages(&window).is_empty());
    assert_eq!(terminals(&window), [far.as_str()]);
    assert_eq!(order(&window.settled()), [&b1, &bot].map(String::as_str));

    // a session of the first project ends an answer nobody has seen: one box says so, and a press goes there and takes the left side along
    says(&mut conn, &a2, generation, "hello");
    wait_until(|| {
        let now = conn.session(&a2);
        now["activity"] == "idle" && now["finished_seq"].is_number()
    });
    let elsewhere = wait_for(|| {
        let tabs = window.settled()["tabs"].take();
        tabs["folder"]["elsewhere"]["rect"].is_array().then_some(tabs)
    });
    let waits = &elsewhere["folder"]["elsewhere"];
    assert!(waits["count"] == 1 && waits["asks"] == false && waits["session"] == a2.as_str() && waits["label"] == "\u{2022} 1", "{waits}");
    assert!(elsewhere["items"].as_array().unwrap().iter().all(|t| t["rect"][2].as_f64() <= waits["rect"][0].as_f64()), "the box stands right of the tabs");
    window.click(centre(&waits["rect"]));
    window.side(Some(&one.join("src")));
    let back = of_folder(&window, &one);
    assert_eq!(order(&back), [&a1, &a2, &bot].map(String::as_str));
    assert!(window.tab(&a2)["selected"] == true && back["tabs"]["folder"]["elsewhere"].is_null(), "{}", back["tabs"]["folder"]);
    assert!(pages(&window) == [page.as_str()] && terminals(&window) == [mine.as_str()], "the terminal and the page of the first project are tabs again");
}

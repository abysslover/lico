//! `M33-P61`: the right end of the menu row has the language of the window as a box with a list, where the icon of the window's size was; the host keeps what is chosen in it.

use lico_stage::accounts::account;
use lico_stage::menus::SESSION;
use lico_stage::{centre, claude_args, new_session, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};
use std::time::Duration;

const KOREAN: &str = "\u{d55c}\u{ad6d}\u{c5b4}";

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn kept(conn: &mut Conn) -> Value {
    conn.ok(json!({"op": "status"}))["settings"]["language"].take()
}

fn keep(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_M25_SCREENS").filter(|v| !v.is_empty()).map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        w.shot().png(&dir.join(format!("{name}.png")));
    }
}

/// A press on the box, and the lines of its list.
fn open(w: &Window) -> Vec<Value> {
    w.click(centre(&w.ui()["language_box"]["rect"]));
    let u = w.until(|u| u["language_box"]["open"] == true && u["language_box"]["items"][0]["rect"].is_array());
    u["language_box"]["items"].as_array().unwrap().clone()
}

fn closed(w: &Window) -> Value {
    w.until(|u| u["language_box"]["open"] == false)
}

fn line<'a>(items: &'a [Value], name: &str) -> &'a Value {
    items.iter().find(|i| i["label"] == name).unwrap_or_else(|| panic!("{name} is not in {items:?}"))
}

fn first_title(u: &Value) -> f64 {
    let r = rect(&u["menu"]["titles"][0]["rect"]);
    r[2] - r[0]
}

/// Gives the window another width; what it says once it has drawn in it.
fn resized(w: &Window, width: u32) -> Value {
    let since = w.frames();
    w.display.resize(w.id(), width, 800);
    w.until(|u| u["layout"]["window_size"][0] == width);
    w.settle(since, 2000);
    w.ui()
}

/// The place of a button of the icon bar.
fn button(w: &Window, id: &str) -> Value {
    w.ui()["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == id).unwrap()["rect"].clone()
}

fn theme(w: &Window, choice: &str) {
    w.click(centre(&button(w, "theme")));
    w.until(|u| u["theme"]["choice"] == choice);
}

/// A window with one conversation in it.
fn rig(desk: &Desk) -> (Conn, Window, String) {
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let own = account(&mut conn, "claude", "Main");
    let (sid, _) = new_session(&mut conn, "claude", json!({"account": own, "mode": "auto", "name": "Words"}));
    let w = desk.open();
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|tabs| tabs.len() == 1) && u["language_box"]["rect"].is_array());
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid.as_str());
    (conn, w, sid)
}

#[test]
fn the_language_is_chosen_from_the_list_at_the_right_end_of_the_menu_row_and_the_host_keeps_it() {
    let desk = Desk::new();
    let (mut conn, w, _) = rig(&desk);
    let u = w.ui();
    let (r, last) = (rect(&u["language_box"]["rect"]), rect(&u["menu"]["titles"].as_array().unwrap().last().unwrap()["rect"]));
    assert!(u["language_box"]["label"] == "English" && r[0] > last[2] && r[2] <= 1200.0 && 1200.0 - r[2] <= 12.0 && r[3] <= last[3], "{r:?} after {last:?}");
    assert!(kept(&mut conn).is_null());
    let english = first_title(&u);
    keep(&w, "lang_dark_en_closed");

    // the pointer on it: its words, in both languages
    w.point(centre(&u["language_box"]["rect"]));
    let u = w.until(|u| u["language_box"]["hover"] == true && u["tip"]["rect"].is_array());
    assert_eq!(u["tip"]["lines"][0], "Language of the window (\u{c5b8}\u{c5b4})");
    keep(&w, "lang_dark_en_hover");

    // the list stands under it, inside the window, with a mark at the one that is on
    w.type_text("a draft");
    let items = open(&w);
    assert_eq!(items.iter().map(|i| (i["label"].as_str().unwrap(), i["on"] == true)).collect::<Vec<_>>(), [("English", true), (KOREAN, false)]);
    assert!(items.iter().map(|i| rect(&i["rect"])).all(|i| i[1] >= r[3] && i[2] <= 1200.0), "{items:?} under {r:?}");
    keep(&w, "lang_dark_en_open");

    // a press on the language that is on, Esc and a press elsewhere only close it
    w.click(centre(&line(&items, "English")["rect"]));
    assert_eq!(closed(&w)["language_box"]["label"], "English");
    open(&w);
    w.key("Escape");
    assert_eq!(closed(&w)["input"], "a draft");
    open(&w);
    w.click(centre(&button(&w, "new_session")));
    assert!(closed(&w)["panel"].is_null(), "the button under the pointer did nothing");
    assert!(kept(&mut conn).is_null(), "the host was asked for nothing until now");

    // the other one is there at once, and kept
    let items = open(&w);
    w.click(centre(&line(&items, KOREAN)["rect"]));
    let u = w.until(|u| u["language_box"]["label"] == KOREAN && first_title(u) != english);
    assert!(u["language_box"]["open"] == false && u["input"] == "a draft" && rect(&u["language_box"]["rect"]) == r, "{}", u["language_box"]);
    wait_until(|| kept(&mut conn) == "ko");
    keep(&w, "lang_dark_ko_closed");
    w.point(centre(&u["language_box"]["rect"]));
    let tip = w.until(|u| u["language_box"]["hover"] == true && u["tip"]["rect"].is_array())["tip"]["lines"][0].take();
    assert!(tip.as_str().is_some_and(|t| t.ends_with("(Language)")), "whoever cannot read Korean finds it: {tip}");
    keep(&w, "lang_dark_ko_hover");
    let items = open(&w);
    assert!(line(&items, KOREAN)["on"] == true && line(&items, "English")["on"] == false, "their own names in every language: {items:?}");
    keep(&w, "lang_dark_ko_open");
    w.key("Escape");
    closed(&w);
    theme(&w, "light");
    keep(&w, "lang_light_ko_closed");
    open(&w);
    keep(&w, "lang_light_ko_open");

    // back by the keys
    w.keys(&["Up", "Return"]);
    let u = w.until(|u| u["language_box"]["label"] == "English" && first_title(u) == english);
    assert_eq!(u["input"], "a draft", "Enter chose and sent nothing");
    wait_until(|| kept(&mut conn).is_null());
    open(&w);
    keep(&w, "lang_light_en_open");
}

#[test]
fn it_works_over_a_panel_gives_way_to_a_menu_and_has_a_short_form_in_a_narrow_window() {
    let desk = Desk::new();
    let (mut conn, w, _) = rig(&desk);

    // a menu takes the place of the list, and the list that of a menu
    open(&w);
    w.click_menu_title(SESSION);
    w.until(|u| u["menu"]["open"] == SESSION && u["language_box"]["open"] == false);
    open(&w);
    assert!(w.ui()["menu"]["open"].is_null());
    w.key("Escape");
    closed(&w);

    // the panel stays, and what is typed in it
    w.key("F2");
    w.until(|u| !u["panel"].is_null() && u["input"] == "Words");
    w.type_text(" and more");
    w.until(|u| u["input"] == "Words and more");
    let items = open(&w);
    keep(&w, "lang_panel_open");
    w.click(centre(&line(&items, KOREAN)["rect"]));
    let u = w.until(|u| u["language_box"]["label"] == KOREAN);
    assert!(!u["panel"].is_null() && u["input"] == "Words and more", "{} {}", u["panel"], u["input"]);
    wait_until(|| kept(&mut conn) == "ko");
    w.key("Escape");
    w.until(|u| u["panel"].is_null());

    // smaller and smaller: the list closes, the whole name goes to the short one, and the titles are never covered
    open(&w);
    let mut labels = Vec::new();
    for width in [900u32, 700, 680, 660, 640, 620, 560, 480, 400] {
        let u = resized(&w, width);
        let (it, last) = (&u["language_box"], rect(&u["menu"]["titles"].as_array().unwrap().last().unwrap()["rect"]));
        assert_eq!(it["open"], false, "{width}");
        if it["rect"].is_array() {
            let r = rect(&it["rect"]);
            assert!(r[0] >= last[2] && r[2] <= f64::from(width), "{r:?} beside {last:?} in {width}");
            labels.push((width, it["label"].as_str().unwrap().to_string()));
        }
    }
    let short = labels.iter().find(|(_, label)| label == "\u{d55c}").unwrap_or_else(|| panic!("no short form: {labels:?}")).0;
    assert_eq!(labels[0], (900, KOREAN.to_string()));
    assert_eq!(resized(&w, short)["language_box"]["label"], "\u{d55c}");
    keep(&w, "lang_narrow_ko_closed");
    let items = open(&w);
    assert!(items.iter().all(|i| rect(&i["rect"])[2] <= f64::from(short)) && line(&items, "English")["on"] == false, "{items:?}");
    keep(&w, "lang_narrow_ko_open");
    w.click(centre(&line(&items, "English")["rect"]));
    wait_until(|| kept(&mut conn).is_null());
    closed(&w);
    keep(&w, "lang_narrow_en_closed");
}

#[test]
fn at_scale_two_the_box_and_its_list_are_twice_as_large_and_inside_the_window() {
    let desk = Desk::sized(2400, 1600);
    desk.set("WINIT_X11_SCALE_FACTOR", "2");
    let (_, w, _) = rig(&desk);
    let r = rect(&w.ui()["language_box"]["rect"]);
    assert!(r[3] - r[1] >= 30.0 && r[2] <= 2400.0, "{r:?}");
    let items = open(&w);
    assert!(items.iter().map(|i| rect(&i["rect"])).all(|i| i[1] >= r[3] && i[2] <= 2400.0 && i[3] - i[1] >= 36.0), "{items:?}");
    keep(&w, "lang_scale_two_open");
}

#[test]
fn a_key_that_is_held_and_a_double_click_reach_nothing_behind_the_list() {
    let desk = Desk::new();
    let (_, w, _) = rig(&desk);
    let long = Duration::from_millis(1100); // (the repeats begin after about 660)
    w.type_text("half a draft");
    for by in ["Return", "space", "Escape"] {
        open(&w);
        w.key("Down");
        w.hold(by, long);
        let u = closed(&w);
        assert!(u["input"] == "half a draft" && u["panel"].is_null(), "{by}: {} {}", u["input"], u["panel"]);
        assert_eq!(u["language_box"]["label"], KOREAN);
    }
    assert!(!w.lines().iter().any(|l| l.to_string().contains("half a draft")), "nothing was sent: {:?}", w.lines());

    // the panel behind the list stays, with what is typed in it, until Esc is pressed again
    w.key("F2");
    w.until(|u| !u["panel"].is_null() && u["input"] == "Words");
    w.type_text(" and more");
    open(&w);
    w.hold("Escape", long);
    let u = closed(&w);
    assert!(!u["panel"].is_null() && u["input"] == "Words and more", "{} {}", u["panel"], u["input"]);
    w.key("Escape");
    assert_eq!(w.until(|u| u["panel"].is_null())["input"], "half a draft");

    // the other language lies over the buttons at the right: the second press is not theirs
    let items = open(&w);
    let line = rect(&line(&items, "English")["rect"]);
    let under = |id: &str| {
        let r = rect(&button(&w, id));
        let both = [r[0].max(line[0]), r[1].max(line[1]), r[2].min(line[2]), r[3].min(line[3])];
        (both[2] - both[0] > 2.0 && both[3] - both[1] > 2.0).then_some(((both[0] + both[2]) / 2.0, (both[1] + both[3]) / 2.0))
    };
    let at = under("chat_verbosity").or_else(|| under("theme")).expect("a button lies under the line");
    let set = |u: &Value| (u["settings"]["chat_verbosity"].clone(), u["theme"]["choice"].clone());
    let before = set(&w.ui());
    w.clicks(at, 1, 2);
    let u = w.until(|u| u["language_box"]["label"] == "English");
    assert_eq!((set(&u), &u["language_box"]["open"]), (before, &json!(false)));
}

#[test]
fn a_syllable_that_is_begun_closes_the_list_and_one_that_ends_leaves_it_open() {
    let desk = Desk::new();
    desk.with_input_method();
    let (_, w, _) = rig(&desk);
    w.key("shift+space");
    open(&w);
    w.keys(&["r", "k"]);
    assert_eq!(closed(&w)["language_box"]["label"], "English", "the typing is seen where it goes");
    open(&w);
    w.key("Down");
    let u = w.until(|u| u["language_box"]["selected"] == 1);
    assert!(u["input"] == "\u{ac00}" && u["language_box"]["open"] == true, "{} {}", u["input"], u["language_box"]);
    w.key("Return");
    assert_eq!(w.until(|u| u["language_box"]["label"] == KOREAN)["input"], "\u{ac00}");
}

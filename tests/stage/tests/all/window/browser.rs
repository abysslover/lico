//! The browser tab in the window. The tabs of the host run the stand-in of the engine (`Ground::fake_engine`): no real site and no real name is looked up.

use super::composition::{KEYS, TEXT};
use lico_stage::{centre, wait_for, wait_until, Conn, Desk, Ground, Window};
use serde_json::{json, Value};
use std::time::Duration;

const START: &str = "https://pages.test/start";

fn tabs(conn: &mut Conn) -> Vec<Value> {
    conn.ok(json!({"op": "browser.list"}))["tabs"].as_array().unwrap().clone()
}

fn urls(conn: &mut Conn) -> Vec<String> {
    tabs(conn).iter().map(|t| t["url"].as_str().unwrap().to_string()).collect()
}

fn listed(conn: &mut Conn, tab: &str) -> Value {
    tabs(conn).into_iter().find(|t| t["tab"] == tab).unwrap_or_else(|| panic!("the host has no tab {tab}"))
}

/// Waits until the host says that `tab` is at `url`.
#[track_caller]
fn at(conn: &mut Conn, tab: &str, url: &str) {
    wait_until(|| listed(conn, tab)["url"] == url);
}

/// The tab once a picture of its page is on the window.
#[track_caller]
fn painted(window: &Window, tab: &str) -> Value {
    window.when(|u| u["browser"]["tabs"].as_array()?.iter().find(|t| t["id"] == tab && t["decoded"] == true && t["painted"].as_u64() >= Some(1)).cloned())
}

fn frame(window: &Window, tab: &str) -> u64 {
    painted(window, tab)["frame_seq"].as_u64().unwrap()
}

/// What the browser part of the window says once it fits.
#[track_caller]
fn when(window: &Window, mut fits: impl FnMut(&Value) -> bool) -> Value {
    window.when(|u| Some(&u["browser"]).filter(|b| fits(b)).cloned())
}

fn has(text: &Value, part: &str) -> bool {
    text.as_str().is_some_and(|text| text.contains(part))
}

#[track_caller]
fn page_has_the_keys(window: &Window) {
    window.until(|u| u["browser"]["page_focus"] == true);
}

/// The bar of a tab that has a page: Ctrl+L gives it the keys, Ctrl+U clears it, Enter goes.
fn go_to(window: &Window, text: &str) {
    window.key("ctrl+l");
    window.key("ctrl+u");
    window.type_text(text);
    window.key("Return");
}

/// A window with one page in front.
fn a_page(desk: &Desk, address: &str) -> (Window, String) {
    desk.fake_engine();
    let window = desk.open();
    let tab = window.open_page(address, false);
    painted(&window, &tab);
    (window, tab)
}

fn on_page(window: &Window, x: f64, y: f64) -> (f64, f64) {
    let rect = window.browser()["rect"].take();
    (rect[0].as_f64().unwrap() + x, rect[1].as_f64().unwrap() + y)
}

/// The texts that were put into the page.
fn inserted(ground: &Ground) -> Vec<String> {
    ground.engine_input().iter().filter(|(method, _)| method == "Input.insertText").map(|(_, p)| p["text"].as_str().unwrap().to_string()).collect()
}

/// The presses, releases and turns of the mouse that reached the page.
fn mouse(ground: &Ground) -> Vec<Value> {
    ground.engine_input().into_iter().filter(|(method, p)| method == "Input.dispatchMouseEvent" && p["type"] != "mouseMoved").map(|(_, p)| p).collect()
}

/// From Latin to Hangul. The window makes its input context after it is ready, and does not say when.
fn to_hangul(window: &Window) {
    std::thread::sleep(Duration::from_millis(450));
    window.key("shift+space");
    std::thread::sleep(Duration::from_millis(250));
}

#[test]
fn a_new_tab_is_an_empty_page_with_the_keys_in_the_bar_and_f1_explains_it() {
    let desk = Desk::new();
    desk.fake_engine();
    let window = desk.open();
    let mut conn = desk.conn();
    let strip = window.ui()["tabs"].take();
    assert!(strip.get("new_browser_rect").is_none() && strip.get("new_browser_local_rect").is_none(), "the strip has no buttons of its own: {strip}");
    window.new_browser_tab(false);
    let b = when(&window, |b| b["shown"] == true && b["prompt"] == false && b["bar"].is_object());
    assert!(has(&b["header"], "search or type an address") && has(&b["header"], "F1 help") && b["help"] == false && b["page"] == "blank", "{b}");
    let bar = &b["bar"];
    assert!(bar["focus"] == true && bar["text"] == "Search or type an address" && bar["enabled"] == false, "{bar}");
    assert_eq!(b["row"], b["header"], "the row under the page says what the header says, not the address");
    let number = |value: &Value| value.as_f64().unwrap();
    assert!(number(&bar["back"][1]) < number(&b["rect"][1]) && number(&bar["field"][2]) > number(&bar["field"][0]) + 200.0, "the bar is above the page and its field has room: {b}");
    // M27-P04b: the strip has the tab at once, and it is no tab of the host yet
    let strip = b["strip"].as_array().unwrap();
    assert!(strip.len() == 1 && strip[0]["id"] == "new" && strip[0]["selected"] == true && has(&strip[0]["caption"], "New tab"), "{strip:?}");
    assert_eq!(tabs(&mut conn), Vec::<Value>::new());
    // no tab yet: the buttons of the bar do nothing
    window.click(centre(&bar["back"]));
    window.click(centre(&bar["reload"]));
    assert!(tabs(&mut conn).is_empty() && window.browser()["prompt"] == false);

    window.key("F1");
    let b = when(&window, |b| b["help"] == true && b["page"] == "help");
    assert!(b["help_lines"].as_array().unwrap().iter().any(|line| has(line, "lico browser open https://SITE")), "{}", b["help_lines"]);
    window.key("F1");
    when(&window, |b| b["help"] == false && b["page"] == "blank");

    window.type_text(START);
    window.key("Return");
    let tab = window.when(|u| u["browser"]["active"].as_str().map(str::to_string));
    painted(&window, &tab);
    let strip = window.browser()["strip"].take();
    assert!(strip.as_array().unwrap().len() == 1 && strip[0]["id"] == tab.as_str() && strip[0]["selected"] == true, "the tab of the host takes the place of the empty one: {strip}");

    window.key("F1");
    let lines = when(&window, |b| b["help"] == true && b["help_lines"][0].is_string())["help_lines"].take();
    let text = lines.as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect::<Vec<_>>().join(" ");
    let said = [
        "F1 shows and hides", "80, 443, 8080 and 8443", "notice in the bottom row, not an error page", "Moli engine", "Windows platform", "next list", "localhost", "lico browser open https://SITE",
        "refuse an automated browser", "Words typed in the bar are searched for", "browser_search", "socket has no password",
    ];
    for part in said {
        assert!(text.contains(part), "{part:?} is not in {text}");
    }
    window.key("F1");
    when(&window, |b| b["help"] == false);
}

#[test]
fn a_page_is_painted_and_the_address_goes_back_reloads_and_closes() {
    let desk = Desk::new();
    let (window, tab) = a_page(&desk, START);
    let mut conn = desk.conn();
    let b = window.browser();
    // the frame of the stand-in is a JPEG (M20-P02): its blue comes back to within the rounding of YCbCr
    let pixel = b["last_pixel"].as_u64().unwrap();
    assert!((pixel & 0xFF).abs_diff(0x5A) <= 4 && pixel >> 24 == 0xFF, "the first pixel of the frame is painted at the page: {pixel:#x}");
    assert!(b["rect"][2].as_f64() > Some(400.0) && b["rect"][3].as_f64() > Some(200.0) && b["rect"][0].as_f64() > Some(0.0), "{}", b["rect"]);
    let b = when(&window, |b| has(&b["header"], "A fake page") && has(&b["header"], "ready") && b["bar"]["text"] == "pages.test/start"); // without its https:// while the page has the keys
    assert!(b["bar"]["focus"] == false && b["bar"]["enabled"] == true && b["page"] == "frame", "{b}");
    assert_eq!(painted(&window, &tab)["sent"][0], b["rect"][2], "the host was told the size of the page");
    let row = listed(&mut conn, &tab);
    assert!(row["shown"] == true && row["viewport"][0] == b["rect"][2], "{row}");

    window.until(|u| has(&u["input"], "pages.test/start"));
    go_to(&window, "https://pages.test/two");
    at(&mut conn, &tab, "https://pages.test/two");
    let before = frame(&window, &tab);
    window.key("alt+Left");
    at(&mut conn, &tab, START);
    window.until(|u| has(&u["input"], "pages.test/start") && !has(&u["input"], "pages.test/two")); // M17-P11: an address nobody edited follows the page
    let reloads = || desk.engine_input().iter().filter(|(method, _)| method == "Page.reload").count();
    assert_eq!(reloads(), 0);
    window.key("F5");
    wait_until(|| reloads() == 1 && frame(&window, &tab) > before);

    go_to(&window, "ftp://x.test/");
    window.until(|u| has(&u["header"], "only http and https"));
    assert_eq!(listed(&mut conn, &tab)["url"], START, "a refused address goes nowhere");

    // an empty tab in front hides this one, and the host stops sending its pictures
    window.new_browser_tab(false);
    wait_until(|| listed(&mut conn, &tab)["shown"] == false);
    let held = window.browser()["tabs"].take();
    assert!(held.as_array().unwrap().len() == 1 && held[0]["decoded"] == false, "a hidden tab keeps only its compressed picture: {held}");
    window.type_text("https://pages.test/three");
    window.key("Return");
    let second = window.when(|u| u["browser"]["active"].as_str().filter(|a| *a != tab).map(str::to_string));
    painted(&window, &second);
    window.key("ctrl+w");
    wait_until(|| tabs(&mut conn).iter().map(|t| &t["tab"]).eq([&json!(tab)]));
    window.until(|u| u["browser"]["active"] == tab.as_str());
    window.key("ctrl+w");
    wait_until(|| {
        let now = conn.ok(json!({"op": "browser.list"}));
        now["tabs"] == json!([]) && now["engines"][0]["running"] == false
    });
}

/// M22-P05b: a wrong setting is said, not skipped. M33-P07: words typed in a tab for this machine are searched beside it, for that one reaches no search site.
#[test]
fn words_typed_in_the_bar_are_searched_and_an_address_stays_an_address() {
    let desk = Desk::new();
    let engine = desk.fake_engine();
    desk.browser_setting(json!({"engine_dir": engine, "browser_search": "https://search.test/find?q=%s&hl=ko"}));
    let window = desk.open();
    let mut conn = desk.conn();
    let tab = window.open_page("red fox", false);
    at(&mut conn, &tab, "https://search.test/find?q=red%20fox&hl=ko");
    painted(&window, &tab);
    go_to(&window, "lico"); // one word without a dot
    at(&mut conn, &tab, "https://search.test/find?q=lico&hl=ko");
    go_to(&window, "pages.test/two");
    at(&mut conn, &tab, "https://pages.test/two");
    go_to(&window, "ftp://x.test/"); // refused, never searched
    window.until(|u| has(&u["header"], "only http and https"));
    assert_eq!(listed(&mut conn, &tab)["url"], "https://pages.test/two");

    // the setting is read at each search
    desk.browser_setting(json!({"engine_dir": engine, "browser_search": "http://search.test/find?q=%s"}));
    go_to(&window, "red fox");
    window.until(|u| has(&u["header"], "browser_search"));
    assert_eq!(listed(&mut conn, &tab)["url"], "https://pages.test/two", "a search that is refused changes nothing");
    go_to(&window, "pages.test/three");
    at(&mut conn, &tab, "https://pages.test/three");
    desk.browser_setting(json!({"engine_dir": engine}));
    go_to(&window, "red fox");
    at(&mut conn, &tab, "https://www.google.com/search?q=red%20fox");

    let mut searched = |url: &str| wait_until(|| tabs(&mut conn).iter().any(|t| t["url"] == url && t["local"] == false));
    window.new_browser_tab(true);
    let b = when(&window, |b| b["prompt"] == true && b["bar"].is_object());
    assert!(b["bar"]["text"] == "Search or type an address" && has(&b["header"], "(this machine) | search or type an address and press Enter"), "{b}");
    window.type_text("blue fox");
    window.key("Return");
    searched("https://www.google.com/search?q=blue%20fox");
    let beside = window.when(|u| u["browser"]["active"].as_str().filter(|a| *a != tab).map(str::to_string));
    painted(&window, &beside); // the window has the tab before the next one is asked for
    let here = window.open_page("http://localhost:8080/", true);
    painted(&window, &here);
    go_to(&window, "green fox");
    searched("https://www.google.com/search?q=green%20fox");
    let here = listed(&mut conn, &here);
    assert!(here["local"] == true && !has(&here["url"], "google"), "the tab for this machine went nowhere: {here}");
}

#[test]
fn a_local_tab_says_so_and_a_refusal_says_why() {
    let desk = Desk::new();
    desk.fake_engine();
    let window = desk.open();
    window.open_page("http://192.168.1.5/", true);
    let b = when(&window, |b| has(&b["header"], "only this machine's own services"));
    assert!(has(&b["header"], "this tab can reach services on this machine and no other site"), "{}", b["header"]);
    window.open_page("http://93.184.216.34:25/", false);
    let b = when(&window, |b| has(&b["header"], "not one of 80, 443, 8080 and 8443"));
    assert!(!has(&b["header"], "this tab can reach services"), "an ordinary tab does not carry the sentence of a local one: {}", b["header"]);
    assert_eq!(tabs(&mut desk.conn()).len(), 2);
}

/// The engine has no such switch (M20): the setting file of 0.6.2 that still names one is read, and nothing says it.
#[test]
fn an_old_setting_that_names_stealth_is_read_and_never_said() {
    let desk = Desk::new();
    let engine = desk.fake_engine();
    desk.browser_setting(json!({"engine_dir": engine, "stealth": true}));
    let window = desk.open();
    let tab = window.open_page(START, false);
    painted(&window, &tab);
    let header = window.browser()["header"].take();
    assert!(header.is_string() && !has(&header, "stealth"), "{header}");
    let row = listed(&mut desk.conn(), &tab);
    assert!(row.get("stealth").is_none(), "{row}");
}

#[test]
fn an_engine_that_is_not_installed_shows_where_to_get_it_and_where_to_put_it() {
    let desk = Desk::new();
    desk.browser_setting(json!({"auto_install": false})); // nothing is downloaded by a test
    let window = desk.open();
    window.open_page(START, false);
    let b = when(&window, |b| has(&b["header"], ".local/share/lico/browser/moli-v1.1.25"));
    let said = [
        "the engine is not installed; by hand: download", "https://github.com/lexmount/moli/releases/download/v1.1.25/moli-x86_64-unknown-linux-gnu.tar.gz",
        "04c73204626054c9ec0064f7fc00abb0dcfa7f8b9c3ec9df5de8e2afc301087f",
    ];
    for part in said {
        assert!(has(&b["header"], part), "{part:?} is not in {}", b["header"]);
    }
}

#[test]
fn korean_composes_in_the_address_and_opens_nothing() {
    let desk = Desk::new();
    desk.with_input_method();
    desk.fake_engine();
    let window = desk.open();
    window.new_browser_tab(false);
    to_hangul(&window);
    window.display.keys(&KEYS, Duration::from_millis(60));
    let u = window.until(|u| has(&u["input"], TEXT.trim()));
    assert!(u["browser"]["prompt"] == false && u["browser"]["tabs"] == json!([]), "{}", u["browser"]);
    assert!(tabs(&mut desk.conn()).is_empty(), "the text stayed in the bar");
}

#[test]
fn what_the_person_does_reaches_the_page_and_the_keys_of_lico_do_not() {
    let desk = Desk::new();
    let (window, _) = a_page(&desk, START);
    page_has_the_keys(&window);
    window.click(on_page(&window, 40.0, 30.0));
    let press = wait_for(|| {
        let all = mouse(&desk);
        let last: Vec<_> = all.iter().rev().take(2).map(|p| p["type"].clone()).collect();
        (last == ["mouseReleased", "mousePressed"]).then(|| all[all.len() - 2].clone())
    });
    assert!(press["x"] == 40.0 && press["y"] == 30.0 && press["button"] == "left", "in the coordinates of the page: {press}");
    window.clicks(on_page(&window, 50.0, 50.0), 5, 1);
    wait_until(|| mouse(&desk).iter().any(|p| p["type"] == "mouseWheel" && p["deltaY"].as_f64() > Some(0.0)));
    window.type_text("ab");
    window.key("Return");
    wait_until(|| inserted(&desk) == ["a", "b"] && desk.engine_input().iter().any(|(method, p)| method == "Input.dispatchKeyEvent" && p["key"] == "Enter"));

    let before = desk.engine_input().len();
    window.key("alt+Left");
    window.key("F5");
    window.key("ctrl+l");
    window.until(|u| u["browser"]["page_focus"] == false);
    window.type_text("zz");
    window.until(|u| has(&u["input"], "zz"));
    window.quiet(Duration::from_millis(200));
    let later: Vec<_> = desk.engine_input().drain(before..).filter(|(method, _)| method == "Input.dispatchKeyEvent" || method == "Input.insertText").collect();
    assert!(later.is_empty(), "keys of Lico or of the bar reached the page: {later:?}");
    window.click(on_page(&window, 10.0, 10.0));
    page_has_the_keys(&window);
}

/// M17-P11: the engine draws no caret, so the row under the page says where typing goes. M22-P05a: the frame of the bar says it too.
#[test]
fn the_bottom_row_says_where_typing_goes_and_the_pointer_changes_over_the_page() {
    let desk = Desk::new();
    let (window, tab) = a_page(&desk, START);
    page_has_the_keys(&window);
    assert!(has(&window.browser()["header"], "typing goes to the page (Ctrl+L: address)"), "{}", window.browser()["header"]);
    window.click(on_page(&window, 120.0, 90.0));
    let b = window.browser();
    assert!(b.get("mark").is_none() && b.get("mark_pixel").is_none(), "a click leaves no ring (the owner's word): {b}");
    window.point(on_page(&window, 200.0, 150.0));
    window.until(|u| u["browser"]["pointer"] == "crosshair");
    window.point((30.0, 300.0)); // over the left side
    window.until(|u| u["browser"]["pointer"] == "default");
    window.key("ctrl+l");
    let b = when(&window, |b| b["page_focus"] == false);
    assert!(has(&b["header"], "typing goes to the address row (click the page to type in it)") && has(&b["row"], "typing goes to the address row") && b["bar"]["focus"] == true, "{b}");
    window.type_text("https://pages.test/two");
    window.key("Return");
    at(&mut desk.conn(), &tab, "https://pages.test/two");
    window.click(on_page(&window, 60.0, 70.0));
    window.until(|u| u["browser"]["page_focus"] == true && u["browser"]["bar"]["focus"] == false);
}

#[test]
fn the_buttons_of_the_bar_go_back_forward_and_reload_and_a_click_on_the_field_selects_the_address() {
    let desk = Desk::new();
    let (window, tab) = a_page(&desk, START);
    let mut conn = desk.conn();
    window.key("ctrl+l");
    window.type_text("https://pages.test/two"); // the address is selected: typing takes its place
    window.key("Return");
    wait_until(|| urls(&mut conn) == ["https://pages.test/two"]);
    let bar = when(&window, |b| b["bar"]["enabled"] == true)["bar"].take();
    window.click(centre(&bar["back"]));
    wait_until(|| urls(&mut conn) == [START]);
    window.click(centre(&bar["forward"]));
    wait_until(|| urls(&mut conn) == ["https://pages.test/two"]);
    let before = frame(&window, &tab);
    window.click(centre(&bar["reload"]));
    wait_until(|| frame(&window, &tab) > before);
    assert_eq!(window.browser()["page_focus"], true, "a button does not take the keys from the page");

    window.until(|u| u["input"] == "https://pages.test/two");
    let spot = (bar["field"][0].as_f64().unwrap() as usize + 12, bar["field"][1].as_f64().unwrap() as usize + 3); // above the letters
    let plain = window.shot().gray(spot.0, spot.1);
    window.click(centre(&bar["field"]));
    let b = when(&window, |b| b["page_focus"] == false && b["bar"]["focus"] == true);
    assert!(window.shot().gray(spot.0, spot.1) > plain + 25, "the selected address is painted in the colour of a selection");
    assert!(b["bar"]["selection"] == "https://pages.test/two" && b["bar"]["text"] == "https://pages.test/two", "with the keys the field shows the whole address: {}", b["bar"]);
    window.type_text("https://pages.test/three");
    window.key("Return");
    wait_until(|| urls(&mut conn) == ["https://pages.test/three"]);
    page_has_the_keys(&window);
}

#[test]
fn a_long_address_is_cut_in_the_middle_and_whole_with_the_keys_and_the_caret_stays_in_the_field() {
    let desk = Desk::new();
    let long = format!("https://pages.test/{}/the-end.html", (0..40).map(|i| format!("segment{i}")).collect::<Vec<_>>().join("/"));
    let (window, _) = a_page(&desk, &long);
    let bar = when(&window, |b| has(&b["bar"]["text"], "\u{2026}"))["bar"].take();
    let text = bar["text"].as_str().unwrap();
    assert!(text.starts_with("pages.test/") && text.ends_with("the-end.html") && text.matches('\u{2026}').count() == 1, "{text}");
    window.key("ctrl+l");
    let now = when(&window, |b| b["bar"]["focus"] == true)["bar"].take();
    assert!(now["text"] == long.as_str() && now["selection"] == long.as_str(), "{now}");
    let (left, right) = (bar["field"][0].as_f64().unwrap(), bar["field"][2].as_f64().unwrap());
    let caret = || window.when(|u| u["browser"]["bar"]["caret"][0].as_f64());
    window.key("End");
    assert!(left < caret() && caret() < right, "{} is not in the field", caret());
    window.key("Home");
    let first = caret();
    assert!(left < first && first < left + 40.0, "{first} is not at the start of the field");
    let (shot, x, y) = (window.shot(), first as usize, bar["field"][1].as_f64().unwrap() as usize + 3);
    assert!(shot.gray(x, y).max(shot.gray(x + 1, y)) > 150 && shot.gray(x + 8, y) < 100, "a light caret on a dark field");
}

#[test]
fn the_mouse_places_the_caret_and_selects_in_the_bar() {
    let desk = Desk::new();
    let (window, _) = a_page(&desk, START);
    window.key("ctrl+l");
    window.key("Home");
    let caret = || window.when(|u| u["browser"]["bar"]["caret"][0].as_f64());
    let first = caret();
    window.key("End");
    let letter = (caret() - first) / START.len() as f64;
    let y = centre(&window.browser()["bar"]["field"]).1;
    let before = |letters: f64| (first + letters * letter + 1.0, y);
    window.click(before(8.0)); // between "https://" and "pages"
    window.until(|u| u["browser"]["bar"]["selection"].as_str().unwrap_or("").is_empty());
    window.type_text("X");
    window.until(|u| u["input"] == "https://Xpages.test/start");
    window.drag(before(9.0), before(14.0), 1);
    let selected = window.when(|u| u["browser"]["bar"]["selection"].as_str().filter(|s| !s.is_empty()).map(str::to_string));
    assert_eq!(selected, "pages");
    window.type_text("ok");
    window.until(|u| u["input"] == "https://Xok.test/start");
}

#[test]
fn korean_committed_in_a_page_reaches_it_as_text_and_the_bar_keeps_its_own() {
    let desk = Desk::new();
    desk.with_input_method();
    let (window, _) = a_page(&desk, START);
    window.until(|u| has(&u["input"], "pages.test/start"));
    window.click(on_page(&window, 60.0, 60.0));
    page_has_the_keys(&window);
    to_hangul(&window);
    window.display.keys(&KEYS[..6], Duration::from_millis(60)); // a word that is half composed: the header shows it
    let header = when(&window, |b| has(&b["header"], "composing: "))["header"].take();
    let composing = header.as_str().unwrap().split("composing: ").nth(1).unwrap().split(" |").next().unwrap();
    assert!(!composing.trim().is_empty(), "{header}");
    window.display.keys(&KEYS[6..], Duration::from_millis(60));
    wait_until(|| inserted(&desk).concat().ends_with("한글 "));
    assert_eq!(inserted(&desk).concat(), TEXT);
    let input = window.ui()["input"].take();
    assert!(has(&input, "pages.test/start") && !input.as_str().unwrap().split('[').next().unwrap().contains("안녕"), "{input}");
}

#[test]
fn a_paste_goes_to_the_page_once_and_is_capped() {
    let desk = Desk::new();
    let (window, _) = a_page(&desk, START);
    window.click(on_page(&window, 20.0, 20.0));
    page_has_the_keys(&window);
    desk.put_on_clipboard(&format!("가나다 pasted {}", "x".repeat(6000)));
    window.key("ctrl+v");
    let got = wait_for(|| Some(inserted(&desk)).filter(|got| !got.is_empty()));
    assert!(got.len() == 1 && got[0].starts_with("가나다 pasted ") && got[0].chars().count() <= 4096, "{} inserts, the first of {} letters", got.len(), got[0].chars().count());
}

#[test]
fn at_scale_two_the_page_is_asked_for_at_most_1400_by_900_and_the_tab_says_so() {
    let desk = Desk::sized(2400, 1600);
    desk.set("WINIT_X11_SCALE_FACTOR", "2");
    let (window, tab) = a_page(&desk, START);
    let rect = window.browser()["rect"].take();
    assert!(rect[2].as_f64() > Some(1400.0) && rect[3].as_f64() > Some(900.0), "the page has more room than the cap: {rect}");
    let mut conn = desk.conn();
    wait_until(|| listed(&mut conn, &tab)["viewport"] == json!([1400, 900]));
    assert_eq!(listed(&mut conn, &tab)["shown"], true);
    window.until(|u| has(&u["browser"]["header"], "the page is drawn at 1400 x 900"));
}

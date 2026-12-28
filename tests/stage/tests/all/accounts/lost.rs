//! Whether an account is signed in, as a key: green when it is, red when its login is lost, and none when the host does not know or the session has no account of Lico's. A click on a red key opens the
//! sign-in and comes back to where it was; a turn that fails for the login opens it by itself, once for each failure.

use lico_stage::accounts::{account, give_code, login_args, sign_in};
use lico_stage::flows::says;
use lico_stage::{all_drawn, body, centre, claude_args, inside, new_session, seeds, wait_until, Desk, Window};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

/// A desk with a host whose sign-in wants a code, and a project folder in which the person was last.
fn desk() -> (Desk, PathBuf) {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &[claude_args(&desk.folder), login_args(&["login", "code"])].concat());
    let work = desk.folder.folder("proj");
    desk.last_in(&work, json!({}));
    (desk, work)
}

fn opened(desk: &Desk) -> Window {
    let window = desk.open();
    window.send("load");
    window
}

fn lost(window: &Window, accounts: &[&str]) {
    window.until(|u| u["signin"]["signed_out"] == json!(accounts));
}

/// The sign-in is open, and `back` says where it goes when it is over.
fn signing_in(window: &Window, back: &str) {
    window.until(|u| u["panel"]["title"].as_str().is_some_and(|t| t.starts_with("Sign in:")) && u["signin"]["back"] == back);
}

/// The card of an account in the list, once `check` holds for it.
fn card(window: &Window, who: &str, check: impl Fn(&Value) -> bool) -> Value {
    window.when(|u| u["panel"]["acct"]["cards"].as_array()?.iter().find(|c| c["account"] == who && c["key_rect"].is_array() && check(c)).cloned())
}

/// The card of a conversation in Chats, once the list is there and `check` holds for it.
fn chat(window: &Window, id: &str, check: impl Fn(&Value) -> bool) -> Value {
    window.when(|u| u["sidebar"]["chats_entries"].as_array()?.iter().find(|c| c["provider_session"] == id && check(c)).cloned().filter(|_| u["sidebar"]["chats_loading"] == false))
}

fn left(rect: &Value) -> f64 {
    rect[0].as_f64().unwrap()
}

fn right(rect: &Value) -> f64 {
    rect[2].as_f64().unwrap()
}

/// M25-P23b.
#[test]
fn a_lost_login_is_a_key_on_the_cards_of_its_chats_and_a_click_on_it_opens_the_sign_in_and_comes_back() {
    let (desk, work) = desk();
    let mut conn = desk.conn();
    let [out, fine] = ["Work", "Fine"].map(|label| account(&mut conn, "claude", label));
    sign_in(&mut conn, &fine);
    let folder = work.to_str().unwrap();
    for (who, id, asked) in [(&out, "cl-work", "Work chat"), (&fine, "cl-fine", "Fine chat")] {
        seeds::claude(&desk.state().join("accounts").join(who).join("claude"), "p", id, folder, asked, "answer", 1_760_000_000);
    }
    let (here, _) = new_session(&mut conn, "claude", json!({"account": fine, "cwd": work, "name": "Here"}));
    let window = opened(&desk);
    window.to_front(&here);
    lost(&window, &[&out]);
    window.click(centre(&window.side(Some(&work))["chats_tab_rect"]));
    let (bad, good) = (chat(&window, "cl-work", |c| c["lost"] == true), chat(&window, "cl-fine", |_| true));
    assert!(inside(&bad["key_rect"], &bad["rect"]) && right(&bad["key_rect"]) <= left(&bad["glyph_rect"]) && right(&bad["title_rect"]) <= left(&bad["key_rect"]), "{bad}");
    assert!(good["lost"] == false && good["key_rect"] == json!([0.0, 0.0, 0.0, 0.0]), "{good}");
    let u = window.until(|u| u["sidebar"]["chats_entries"].as_array().is_some_and(|all| all.len() == 3));
    assert_eq!(u["sidebar"]["chats_entries"].as_array().unwrap().iter().filter(|c| c["lost"] == true).count(), 1);
    let tabs = u["tabs"]["items"].as_array().unwrap().len();

    window.click(centre(&bad["key_rect"]));
    signing_in(&window, "place");
    assert_eq!(window.ui()["tabs"]["items"].as_array().unwrap().len(), tabs, "the chat is not opened by a click on its key");
    give_code(&mut conn, &out);
    let back = window.until(|u| u["panel"].is_null() && u["signin"]["signed_out"] == json!([]));
    assert!(back["header"].as_str().unwrap().contains("Signed in.") && back["sidebar"]["tab"] == "chats", "{}", back["header"]);
    chat(&window, "cl-work", |c| c["lost"] == false);
    assert_eq!(window.ui()["tabs"]["items"].as_array().unwrap().len(), tabs, "nor is it when the sign-in is done");
}

#[test]
fn a_key_on_the_card_of_an_account_is_red_when_its_login_is_lost_and_escape_and_a_success_go_back_to_the_list() {
    let (desk, _) = desk();
    let mut conn = desk.conn();
    let [fine, out] = ["Fine", "Work"].map(|label| account(&mut conn, "claude", label));
    sign_in(&mut conn, &fine);
    let window = opened(&desk);
    lost(&window, &[&out]);
    window.key("ctrl+a");
    window.titled("Accounts");
    let bad = card(&window, &out, |c| c["lost"] == true);
    let good = card(&window, &fine, |c| c["signed_in"] == true);
    assert!(bad["signed_in"] == false && inside(&bad["key_rect"], &bad["rect"]), "{bad}");
    assert!(good["lost"] == false && inside(&good["key_rect"], &good["rect"]), "{good}");
    // the green key is a part of its card: a click on it opens the page and no sign-in
    window.click(centre(&good["key_rect"]));
    window.titled("Account: claude / Fine");
    assert!(window.ui()["signin"]["back"].is_null());
    window.key("Escape");
    window.titled("Accounts");

    window.click(centre(&card(&window, &out, |_| true)["key_rect"]));
    signing_in(&window, "accounts");
    window.key("Escape");
    window.until(|u| u["panel"]["title"] == "Accounts" && u["signin"]["back"].is_null());
    wait_until(|| matches!(conn.ok(json!({"op": "account.login.status", "account": out}))["state"].as_str(), Some("cancelled" | "none")));
    assert_eq!(window.ui()["signin"]["signed_out"], json!([out]), "Escape renewed nothing");
    window.click(centre(&card(&window, &out, |_| true)["key_rect"]));
    signing_in(&window, "accounts");
    give_code(&mut conn, &out);
    window.panel(|p| p["title"] == "Accounts" && body(p).lines().any(|line| line == "Signed in."));
    card(&window, &out, |c| c["lost"] == false && c["signed_in"] == true);
    lost(&window, &[]);
}

/// For four seconds no panel comes up.
fn stays_closed(window: &Window) {
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(500));
        assert!(window.ui()["panel"].is_null(), "{}", window.ui()["panel"]);
    }
}

#[test]
fn a_turn_that_fails_for_the_login_opens_the_sign_in_once_and_the_person_comes_back_to_the_session() {
    let (desk, work) = desk();
    let mut conn = desk.conn();
    let who = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": who, "cwd": work, "name": "Left"}));
    let window = opened(&desk);
    window.to_front(&sid);
    assert_eq!(window.ui()["signin"]["opened_for"], json!([]), "one that is only signed out does not open it");
    let mut fails = |request: &str| conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": request, "text": "loggedout"}));
    let opens = || {
        signing_in(&window, "place");
        assert_eq!(window.ui()["signin"]["opened_for"], json!([sid]));
    };
    fails("f1");
    opens();
    window.key("Escape");
    assert_eq!(window.closed()["selected"], sid.as_str());
    stays_closed(&window);
    assert_eq!(window.ui()["signin"]["opened_for"], json!([sid]));
    // a sign-in that ends well settles it, so the next failure is a new one
    let mut other = desk.conn();
    sign_in(&mut other, &who);
    window.until(|u| u["signin"]["opened_for"] == json!([]) && u["signin"]["signed_out"] == json!([]));
    fails("f2");
    opens();
    give_code(&mut other, &who);
    let back = window.closed();
    assert!(back["selected"] == sid.as_str() && back["header"].as_str().unwrap().contains("Signed in."), "{}", back["header"]);
}

#[test]
fn the_persons_own_login_is_never_signed_in_to_from_lico() {
    let (desk, work) = desk();
    let mut conn = desk.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": "native-claude", "cwd": work, "name": "Own"}));
    let window = opened(&desk);
    window.to_front(&sid);
    says(&mut conn, &sid, generation, "loggedout");
    window.until(|u| u["header"].as_str().is_some_and(|h| h.contains("account: sign in again")));
    stays_closed(&window);
    let signin = window.ui()["signin"].take();
    assert!(signin["opened_for"] == json!([]) && signin["signed_out"] == json!([]), "{signin}");
}

/// The strip of the session in front, once its key is this one.
fn strip(window: &Window, key: &str) -> Value {
    window.when(|u| Some(u["telemetry"].clone()).filter(|t| t["shown"] == true && t["key"] == key))
}

/// M25-P25.
#[test]
fn the_strip_of_a_session_has_the_key_of_its_account_and_a_click_on_a_red_one_signs_in_and_comes_back() {
    let (desk, work) = desk();
    let mut conn = desk.conn();
    let [fine, out] = ["Fine", "Work"].map(|label| account(&mut conn, "claude", label));
    sign_in(&mut conn, &fine);
    let [green, red, own] = [fine.as_str(), &out, "native-claude"].map(|who| new_session(&mut conn, "claude", json!({"account": who, "cwd": work})).0);
    let window = opened(&desk);
    lost(&window, &[&out]);
    assert_eq!(window.ui()["signin"]["opened_for"], json!([]), "found signed out: no turn has failed");

    window.to_front(&green);
    let t = strip(&window, "in");
    assert!(inside(&t["key_rect"], &t["rect"]) && t["status_text"].as_str().unwrap().starts_with("idle"), "{t}");
    let [x0, y0, x1, y1] = [0, 1, 2, 3].map(|n| t["key_rect"][n].as_f64().unwrap().round() as usize);
    let shot = window.shot();
    let grays = |from: usize, to: usize| -> Vec<u8> { (y0..y1).flat_map(|y| (from..to).map(move |x| (x, y))).map(|(x, y)| shot.gray(x, y)).collect() };
    let ink = grays(x0 - 4, x1 + 4);
    assert!(ink.iter().max().unwrap() - ink.iter().min().unwrap() > 60, "the key is drawn on the strip");
    let gap = grays(x1, x1 + 3);
    assert!(gap.iter().all(|g| *g == gap[0]), "the words begin after the key and not on it: {gap:?}");

    window.to_front(&red);
    let t = strip(&window, "lost");
    assert!(inside(&t["key_rect"], &t["rect"]), "{t}");
    window.click(centre(&t["key_rect"]));
    signing_in(&window, "place");
    give_code(&mut conn, &out);
    assert_eq!(window.closed()["selected"], red.as_str());
    strip(&window, "in");
    lost(&window, &[]);

    window.to_front(&own);
    assert!(strip(&window, "")["key_rect"].is_null(), "a session on the person's own login has no key");
}

/// M27-P04: where a session of the Bots place is, the path bar says.
#[test]
fn the_strip_of_a_session_of_the_bots_place_shows_no_folder() {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    account(&mut desk.conn(), "claude", "ClaudeWork");
    let window = opened(&desk);
    window.until(|u| u["toolbar"]["shown"] == true && u["sidebar"]["shown"] == true);
    window.menu_click(lico_stage::menus::SESSION, "New Bot session");
    window.panel(|p| p["form"]["wizard"]["title"] == "New Bot session - step 1 of 3 - Choose" && all_drawn(&p["form"]["tiles"]));
    window.key("shift+Return");
    for page in [1, 2] {
        window.panel(|p| p["form"]["wizard"]["page"] == page);
        window.key("Return");
    }
    let without_a_folder = |u: Value| {
        let t = &u["telemetry"];
        assert!(t["cwd_text"] == "" && t["cwd_rect"].is_null() && t["global"] == true, "{t}");
        assert!(t["tokens_text"] != "" && t["model_text"] != "", "the rest of the strip is there: {t}");
        u
    };
    let u = without_a_folder(window.until(|u| u["panel"].is_null() && u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1) && u["telemetry"]["shown"] == true));
    assert!(u["path_bar"]["text"].as_str().is_some_and(|t| !t.is_empty()), "{}", u["path_bar"]);
    window.click(centre(&u["sidebar"]["bots_tab_rect"]));
    without_a_folder(window.until(|u| u["sidebar"]["tab"] == "bots"));
}

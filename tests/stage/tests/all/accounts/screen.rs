//! The screen of the accounts: a card for each and a plus for a new one, and the page of an account with a picture for everything that can be done with it.

use lico_stage::accounts::{account, accounts, login_args};
use lico_stage::flows::three_programs;
use lico_stage::{agy, all_drawn, body, centre, claude_args, each, size, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};

/// A window of a host with these accounts (label, provider).
fn opened(made: &[(&str, &str)]) -> Window {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    made.iter().for_each(|(label, provider)| drop(account(&mut conn, provider, label)));
    let window = desk.open();
    window.send("load");
    window
}

/// The list of accounts, opened with the button of the toolbar, once `count` cards are drawn.
fn cards(window: &Window, count: usize) -> Value {
    window.click(window.tool_button("accounts"));
    let fits = |p: &Value| p["acct"]["cards"].as_array().is_some_and(|all| all.len() == count) && all_drawn(&p["acct"]["cards"]);
    window.panel(fits)
}

/// The page of an account, once its six pictures are drawn.
fn page(window: &Window, check: impl Fn(&Value) -> bool) -> Value {
    window.panel(|p| p["acct"]["buttons"].as_array().is_some_and(|all| all.len() == 6) && all_drawn(&p["acct"]["buttons"]) && check(p))
}

fn default_of(conn: &mut Conn, label: &str) -> Option<bool> {
    accounts(conn).values().find(|a| a["label"] == label).and_then(|a| a["default"].as_bool())
}

#[test]
fn the_list_is_a_card_for_each_account_and_a_plus_and_a_click_on_a_card_opens_its_page() {
    let window = opened(&[("Work", "claude"), ("Home", "codex")]);
    let list = cards(&window, 3);
    let all = &list["acct"]["cards"];
    assert_eq!(each(all, "icon"), ["claude", "codex", "plus"]);
    assert_eq!(each(all, "plus"), [false, false, true]);
    assert!(all[0]["text"].as_str().unwrap().contains("Work") && all[1]["text"].as_str().unwrap().contains("Home"), "{all}");
    assert!(body(&list).contains("Work"), "the text stays under the pictures for the keys: {list}");
    window.click(centre(&all[1]["rect"]));
    let page = page(&window, |_| true);
    assert_eq!(page["title"], "Account: codex / Home");
    assert_eq!(each(&page["acct"]["buttons"], "icon"), ["key", "pencil", "star", "box", "trash", "trash_x"]);
    assert_eq!(each(&page["acct"]["buttons"], "key"), ["s", "r", "f", "k", "d", "e"]);
    assert_eq!(page["acct"]["cards"], json!([]), "the page has no cards");
    assert_eq!(default_of(&mut window.conn(), "Home"), Some(true), "the only account of a provider is its default");
}

#[test]
fn the_star_makes_an_account_the_default_and_the_bin_asks_before_it_removes() {
    let window = opened(&[("Work", "claude"), ("Other", "claude")]);
    let mut conn = window.conn();
    let list = cards(&window, 3);
    assert_eq!(each(&list["acct"]["cards"], "default")[..2], [true, false], "the first account of a provider is its default");
    window.click(centre(&list["acct"]["cards"][1]["rect"]));
    window.click(centre(&page(&window, |_| true)["acct"]["buttons"][2]["rect"]));
    wait_until(|| default_of(&mut conn, "Other") == Some(true));
    assert_eq!(default_of(&mut conn, "Work"), Some(false));
    window.click(centre(&page(&window, |_| true)["acct"]["buttons"][4]["rect"]));
    let asked = page(&window, |p| each(&p["acct"]["buttons"], "pending").contains(&json!(true)));
    assert_eq!(each(&asked["acct"]["buttons"], "pending"), [false, false, false, false, true, false]);
    assert!(default_of(&mut conn, "Other").is_some(), "one click removes nothing");
    window.click(centre(&asked["acct"]["buttons"][4]["rect"]));
    wait_until(|| default_of(&mut conn, "Other").is_none());
    assert!(default_of(&mut conn, "Work").is_some());
}

#[test]
fn with_no_account_there_is_only_the_plus_and_it_begins_a_new_one() {
    let window = opened(&[]);
    let list = cards(&window, 1);
    let plus = &list["acct"]["cards"][0];
    assert!(plus["plus"] == true && plus["icon"] == "plus", "{plus}");
    window.click(centre(&plus["rect"]));
    let next = window.panel(|p| p["title"] != "Accounts");
    assert!(next["title"] == "New claude account" && next["text_entry"] == true && next["acct"]["cards"] == json!([]), "{next}");
}

/// The three pictures of the providers of a new account, once they are drawn.
fn providers(window: &Window) -> Value {
    window.panel(|p| all_drawn(&p["acct"]["providers"]))["acct"]["providers"].take()
}

fn new_account(window: &Window) -> Value {
    window.key("ctrl+a");
    window.titled("Accounts");
    window.key("a");
    window.titled("New claude account");
    providers(window)
}

/// The window of a host with the three programs, whose sign-in is the stand-in of the one of agy.
fn of_three(on_the_path: bool) -> Window {
    let desk = Desk::new();
    if on_the_path {
        agy::on_the_path(&desk);
    }
    desk.set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &[three_programs(&desk.folder, "yes"), login_args(&["login-agy", "code"])].concat());
    desk.open()
}

/// M25-P11.
#[test]
fn a_new_account_begins_with_the_picture_of_its_provider_and_one_of_agy_is_named_and_signed_in_like_the_others() {
    const URL: &str = "https://accounts.example.invalid/o/oauth2/auth?state=CANARYURLSTATE7";
    const CODE: &str = "CANARYCODE9";
    let window = of_three(true);
    let mut conn = window.conn();
    let shown = new_account(&window);
    assert_eq!(each(&shown, "provider"), ["claude", "agy", "codex"], "the order the owner asked for");
    assert_eq!(each(&shown, "icon"), ["claude", "agy", "codex"]);
    assert_eq!(each(&shown, "word"), ["Claude", "agy", "Codex"]);
    assert_eq!(each(&shown, "enabled"), [true, true, true]);
    assert_eq!(each(&shown, "chosen"), [true, false, false]);
    let sides = [0, 1, 2].map(|n| size(&shown[n]["rect"]));
    assert!(sides[0].0 >= 40 && sides.iter().all(|s| *s == sides[0]), "three pictures of one size: {sides:?}");
    let text = body(&window.ui()["panel"]);
    assert!(text.contains("Target:") && text.contains("local (this machine)"), "Claude and Codex may run on another computer: {text}");
    // Shift+Tab goes back round the three, Tab forward again
    window.key("shift+Tab");
    window.titled("New codex account");
    window.key("Tab");
    window.titled("New claude account");
    let choose = |n: usize, title: &str| {
        window.click(centre(&shown[n]["rect"]));
        window.titled(title)
    };
    let of_agy = choose(1, "New agy account");
    assert!(!body(&of_agy).contains("Target:"), "agy runs here: there is no computer to choose: {of_agy}");
    assert_eq!(each(&providers(&window), "chosen"), [false, true, false]);
    choose(2, "New codex account");
    choose(0, "New claude account");
    assert_eq!(choose(1, "New agy account")["text_entry"], true);
    window.type_text("Google");
    window.key("Return");
    window.titled("Account: agy / Google");
    let all = accounts(&mut conn);
    assert_eq!(all.len(), 1, "{all:?}");
    let (id, made) = all.first_key_value().unwrap();
    assert!(made["provider"] == "agy" && made["label"] == "Google" && made["ssh_host"].is_null() && made["default"] == true, "{made}");
    // the sign-in is the program's own: its address, then the code as stars
    window.key("s");
    window.panel(|p| p["title"] == "Sign in: agy / Google" && body(p).lines().any(|line| line == URL) && p["text_entry"] == true);
    window.type_text(CODE);
    let masked = window.until(|u| u["panel"]["input_len"] == CODE.len());
    assert!(masked["panel"]["input"] == "*".repeat(CODE.len()) && !masked.to_string().contains(CODE), "{}", masked["panel"]);
    window.key("Return");
    window.panel(|p| p["title"] == "Account: agy / Google" && body(p).lines().any(|line| line == "Signed in."));
    let own = window.state().join("accounts").join(id).join("home/.gemini/antigravity-cli/signed_in");
    assert!(own.exists(), "what the program keeps lies in the home of the account");
    window.key("Escape");
    let list = window.panel(|p| p["title"] == "Accounts" && all_drawn(&p["acct"]["cards"]));
    assert_eq!(each(&list["acct"]["cards"], "icon"), ["agy", "plus"]);
}

#[test]
fn a_provider_whose_program_is_not_on_this_machine_is_grey_says_so_and_is_passed_over_by_tab() {
    let window = of_three(false);
    let shown = new_account(&window);
    assert_eq!(each(&shown, "enabled"), [true, false, true]);
    window.click(centre(&shown[1]["rect"]));
    let said = window.panel(|p| body(p).lines().any(|line| line == "agy is not installed on this machine."));
    assert_eq!(said["title"], "New claude account", "a grey picture is not taken");
    for (key, title) in [("Tab", "New codex account"), ("Tab", "New claude account"), ("shift+Tab", "New codex account")] {
        window.key(key);
        window.titled(title);
    }
}

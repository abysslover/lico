//! The sign-in of an account in the window: the steps as pictures, the address, the box the code is pasted into, and that the code is seen nowhere.

use lico_stage::accounts::{account, home_of, login_args};
use lico_stage::flows::three_programs;
use lico_stage::{agy, all_drawn, body, centre, each, host, inside, size, wait_for, wait_until, Desk, Folder, Programs, Start, Window};
use serde_json::{json, Value};
use std::time::Duration;

const CODE: &str = "CANARYCODE9";
const URL: &str = "https://login.example.invalid/authorize?state=CANARYURLSTATE7";
const URL_OF_AGY: &str = "https://accounts.example.invalid/o/oauth2/auth?state=CANARYURLSTATE7";
const URL_OF_CLAUDE: &str = "https://claude.example.invalid/oauth/authorize?code=true&client_id=FAKECLIENT&state=FAKESTATE1&code_challenge=FAKECHALLENGE2";

fn has_line(panel: &Value, line: &str) -> bool {
    body(panel).lines().any(|one| one == line)
}

/// Goes to the sign-in of the first account: the list, its page, `S`.
fn to_the_sign_in(window: &Window, name: &str) {
    window.key("ctrl+a");
    window.titled("Accounts");
    window.key("1");
    window.titled(&format!("Account: {name}"));
    window.key("s");
    window.titled(&format!("Sign in: {name}"));
}

/// A window with an account of `provider` at its sign-in, by the stand-in `words`: the window and the id of the account.
fn signing_in(provider: &str, label: &str, words: &[&str]) -> (Window, String) {
    let desk = Desk::new();
    agy::on_the_path(&desk);
    desk.set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &[three_programs(&desk.folder, "yes"), login_args(words)].concat());
    let who = account(&mut desk.conn(), provider, label);
    let window = desk.open();
    to_the_sign_in(&window, &format!("{provider} / {label}"));
    (window, who)
}

/// The pictures of the sign-in, once `check` holds for them.
fn pictures(window: &Window, check: impl Fn(&Value) -> bool) -> Value {
    window.panel(|p| p["acct"]["login"]["pictured"] == true && check(&p["acct"]["login"]))["acct"]["login"].take()
}

fn asks(login: &Value) -> bool {
    login["field"]["active"] == true
}

fn stars(window: &Window, count: usize) -> Value {
    pictures(window, |login| login["field"]["stars"] == count)
}

fn signed_in(window: &Window, name: &str) -> Value {
    window.panel(|p| p["title"] == format!("Account: {name}") && has_line(p, "Signed in."))
}

#[test]
fn a_sign_in_is_steps_an_address_and_a_box_for_the_code_and_the_buttons_copy_paste_and_send() {
    let (window, who) = signing_in("agy", "Google", &["login-agy", "code"]);
    let shown = pictures(&window, asks);
    assert_eq!(each(&shown["steps"], "icon"), ["browser", "key", "paste"]);
    assert_eq!(each(&shown["steps"], "word"), ["Open", "Sign in", "Code"]);
    assert_eq!(each(&shown["steps"], "progress"), ["done", "done", "active"], "the address is out and the program asks for the code");
    assert!(shown["address"] == URL_OF_AGY && shown["retry"] == false && shown["device"] == false, "{shown}");
    let whole = json!([0, 0, 1200, 800]);
    let drawn = [&shown["address_rect"], &shown["field"]["rect"]].into_iter().chain(shown["buttons"].as_object().unwrap().values());
    assert!(all_drawn(&shown["steps"]) && drawn.chain(shown["steps"].as_array().unwrap().iter().map(|s| &s["rect"])).all(|rect| inside(rect, &whole)), "{shown}");
    assert!(shown["address_rect"][3].as_f64() <= shown["field"]["rect"][1].as_f64(), "the address is above the box: {shown}");
    let sides: Vec<_> = shown["steps"].as_array().unwrap().iter().map(|s| size(&s["rect"])).collect();
    assert!(sides[0].0 >= 40 && sides.iter().all(|s| *s == sides[0]), "{sides:?}");
    let text = body(&window.ui()["panel"]);
    assert!(text.contains(URL_OF_AGY) && text.contains("The provider asks for a code"), "the text under the pictures: {text}");

    assert_eq!(window.display.selection_owner("CLIPBOARD"), 0, "showing the address copies nothing");
    window.click(centre(&shown["buttons"]["copy"]));
    wait_until(|| window.display.selection_owner("CLIPBOARD") != 0);
    assert_eq!(window.display.selection_text("CLIPBOARD").as_deref(), Some(URL_OF_AGY));
    window.put_on_clipboard(CODE);
    window.click(centre(&shown["buttons"]["paste"]));
    let pasted = stars(&window, CODE.len());
    assert_eq!(pasted["steps"][2]["progress"], "active");
    let now = window.ui();
    assert!(now["panel"]["input"] == "*".repeat(CODE.len()) && now["panel"]["input_len"] == CODE.len() && !now.to_string().contains(CODE), "{}", now["panel"]);
    window.click(centre(&pasted["buttons"]["send"]));
    signed_in(&window, "agy / Google");
    assert!(window.state().join("accounts").join(who).join("home/.gemini/antigravity-cli/signed_in").exists());
    assert!(!window.ui().to_string().contains(CODE), "what was sent is gone from the window");
}

#[test]
fn one_that_failed_shows_a_cross_and_a_picture_that_starts_it_again() {
    let (window, _) = signing_in("agy", "Google", &["login-agy", "code"]);
    pictures(&window, asks);
    window.type_text("WRONGCODE");
    window.click(centre(&stars(&window, "WRONGCODE".len())["buttons"]["send"]));
    let failed = pictures(&window, |login| login["retry"] == true && login["retry_rect"].is_array());
    assert_eq!(each(&failed["steps"], "progress"), ["failed", "todo", "todo"]);
    assert_eq!(failed["steps"][0]["icon"], "browser");
    assert!(failed["address"].is_null() && failed["field"].is_null() && failed["buttons"].as_object().unwrap().values().all(Value::is_null), "nothing to use when it is over: {failed}");
    assert_eq!(failed["note"], "The sign-in did not work. Press Again to try once more.");
    assert!(!body(&window.ui()["panel"]).contains("Code sent."), "the screen says what happened");
    window.click(centre(&failed["retry_rect"]));
    let again = pictures(&window, |login| login["retry"] == false && asks(login));
    assert_eq!(each(&again["steps"], "progress"), ["done", "done", "active"]);
    assert_eq!(again["address"], URL_OF_AGY);
    window.type_text(CODE);
    stars(&window, CODE.len());
    window.key("Return");
    signed_in(&window, "agy / Google");
}

#[test]
fn one_of_codex_has_two_steps_a_second_way_and_no_box_while_no_code_is_asked_for() {
    let (window, _) = signing_in("codex", "Work", &["login", "hang"]);
    let shown = pictures(&window, |login| login["address"].is_string());
    assert_eq!(shown["address"], URL);
    assert_eq!(each(&shown["steps"], "word"), ["Open", "Sign in"]);
    assert_eq!(each(&shown["steps"], "progress"), ["done", "active"]);
    assert!(shown["field"].is_null() && shown["device"] == true, "{shown}");
    assert!(body(&window.ui()["panel"]).contains("D  use the device-code sign-in instead"), "the key stays");
    window.key("Escape");
    window.until(|u| u["panel"]["title"] != "Sign in: codex / Work");
}

/// What the window says of itself, and in `kept` everything it wrote to its output before that.
fn dump(window: &Window, kept: &mut Vec<Value>) -> Value {
    window.send("ui");
    loop {
        let said = window.event(Duration::from_secs(20)).expect("the window answers");
        if said["ev"] == "ui" {
            return said;
        }
        kept.push(said);
    }
}

#[test]
fn a_code_that_is_typed_reaches_the_program_and_neither_the_window_nor_its_output_shows_it() {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &login_args(&["login", "code"]));
    let who = account(&mut desk.conn(), "codex", "Work");
    let window = desk.candidate(&["--ui"]);
    window.focus();
    window.key("ctrl+a");
    assert!(has_line(&window.titled("Accounts"), "1  codex / Work  (default)"));
    window.key("Escape");
    to_the_sign_in(&window, "codex / Work");
    window.panel(|p| has_line(p, URL) && p["text_entry"] == true);
    assert_eq!(window.display.selection_owner("CLIPBOARD"), 0, "showing the address copies nothing");
    window.key("ctrl+shift+c"); // a chord, for the input line takes the code already
    wait_until(|| window.display.selection_owner("CLIPBOARD") != 0);
    assert_eq!(window.display.selection_text("CLIPBOARD").as_deref(), Some(URL));

    let mut kept = Vec::new();
    let pause = Duration::from_millis(12);
    let length = |kept: &mut Vec<Value>, count: usize| wait_until(|| dump(&window, kept)["panel"]["input_len"] == count);
    window.display.type_text(&format!("{CODE}8"), pause); // the last letter is a mistake, taken back in the same line
    length(&mut kept, CODE.len() + 1);
    window.display.keys(&["BackSpace"], pause);
    length(&mut kept, CODE.len());
    window.display.keys(&["Return"], pause);
    let done = wait_for(|| {
        let u = dump(&window, &mut kept);
        assert!(!u.to_string().contains(CODE), "it is gone from the window at once: {}", u["panel"]);
        Some(u).filter(|u| has_line(&u["panel"], "Signed in."))
    });
    assert_eq!(done["panel"]["input"], "");
    assert!(!kept.iter().any(|event| event["ev"] == "ime" && event["text"].as_str().is_some_and(|text| !text.is_empty())), "{kept:?}");
    let own = desk.state().join("accounts").join(who);
    assert_eq!(std::fs::read_to_string(own.join("home/received_code")).unwrap(), CODE);
    assert!(own.join("codex/auth.json").exists());
    assert_eq!(done["panel"]["title"], "Account: codex / Work", "back where the sign-in was asked for");
    window.key("Escape");
    window.titled("Accounts");
    window.key("Escape");
    window.closed();
}

#[test]
fn the_form_of_a_new_session_takes_the_account_that_is_chosen_and_a_new_one_is_made_in_it() {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &[Programs::new().with(&desk.folder, "codex", &[]).args(&desk.folder), login_args(&["login", "code"])].concat());
    let mut conn = desk.conn();
    let [first, other] = ["Work", "Other"].map(|label| account(&mut conn, "codex", label));
    let window = desk.candidate(&["--ui"]);
    window.focus();
    assert!(window.ui()["panel"].is_null(), "nothing is open until a person asks");
    let step = |page: i64| window.panel(|p| p["form"]["wizard"]["page"] == page);
    let sessions = |conn: &mut lico_stage::Conn| conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().clone();

    window.key("ctrl+n");
    let form = step(0)["form"].take();
    assert!(form["wizard"]["title"].as_str().unwrap().starts_with("New session - step 1 of 3") && form["provider"] == "codex" && form["account"] == first.as_str(), "{form}");
    assert_eq!(each(&form["tiles"], "provider"), ["claude", "agy", "codex", "local"]);
    assert_eq!(each(&form["tiles"], "enabled"), [false, false, true, true], "there is no account of Claude and no program of agy");
    window.key("shift+Return"); // the picture in the focus with its options; Return alone would start at once
    assert!(body(&step(1)).contains("< Work (default) >"));
    window.key("Up"); // from the row of the folder to the one of the account
    window.key("Right");
    assert_eq!(window.panel(|p| p["form"]["account"] == other.as_str())["form"]["focus"], "Account");
    assert!(sessions(&mut conn).is_empty(), "choosing makes nothing");
    window.key("Return");
    step(2);
    window.key("Return");
    let state = window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|rows| rows.len() == 1));
    let made = sessions(&mut conn);
    assert!(made.len() == 1 && made[0]["account"] == other.as_str() && made[0]["provider"] == "codex", "{made:?}");
    assert!(state["rows"][0]["label"] == "Other" && state["selected"] == made[0]["session"], "{}", state["rows"]);

    // a new account is made in the form, with the input line as its field, and going back makes no session
    window.key("ctrl+n");
    assert_eq!(step(0)["form"]["account"], other.as_str(), "the form begins with what was used last");
    window.key("shift+Return");
    step(1);
    window.key("Up");
    window.key("Right"); // after the last account: a new one
    let none = window.panel(|p| p["form"]["account"] == "");
    assert!(none["form"]["problem"].as_str().unwrap().starts_with("add an account"), "{none}");
    window.key("Return");
    assert_eq!(window.panel(|p| p["text_entry"] == true && p["form"].is_object())["title"], "New codex account");
    window.type_text("Home");
    window.key("Return");
    let back = window.panel(|p| p["form"]["wizard"]["page"] == 1 && p["form"]["account"].as_str().is_some_and(|a| !a.is_empty()));
    let all = lico_stage::accounts::accounts(&mut conn);
    let home = all.iter().find(|(_, a)| a["label"] == "Home").map(|(id, _)| id.as_str());
    assert!(back["form"]["focus"] == "SignIn" && back["form"]["account"].as_str() == home && all.len() == 3, "{back}");
    assert!(back["form"]["wizard"]["title"].as_str().unwrap().starts_with("New session - step 2 of 3"));
    window.key("Escape");
    step(0);
    window.key("Escape");
    window.closed();
    assert_eq!(sessions(&mut conn).len(), 1);
}

/// The bytes of the real `claude auth login`: a link of OSC 8 whose words repeat the address, and a question with no newline after it.
#[test]
fn the_host_reads_the_question_of_the_real_program_without_a_newline_and_the_address_out_of_its_link() {
    let folder = Folder::new();
    let host = host(&folder, Start::default().args(login_args(&["login-claude"])));
    let mut conn = host.conn();
    let who = account(&mut conn, "claude", "Work");
    conn.ok(json!({"op": "account.login.start", "account": who}));
    let shown = wait_for(|| Some(conn.ok(json!({"op": "account.login.status", "account": who}))).filter(|s| s["needs_code"] == true));
    assert!(shown["url"] == URL_OF_CLAUDE && shown["state"] == "code", "{shown}");
    conn.ok(json!({"op": "account.login.input", "account": who, "code": CODE}));
    wait_until(|| conn.ok(json!({"op": "account.login.status", "account": who}))["state"] == "succeeded");
    let own = home_of(&folder, &who).join("home");
    assert_eq!(std::fs::read_to_string(own.join("received_raw")).unwrap(), format!("{CODE}\n"));
    let seen: Value = serde_json::from_slice(&std::fs::read(own.join("seen.json")).unwrap()).unwrap();
    assert!(seen["env"].as_array().unwrap().contains(&json!("BROWSER")), "the program opens no browser: the window does: {seen}");
}

#[test]
fn a_code_from_the_clipboard_is_taken_with_ctrl_v_and_the_address_is_opened_once_and_clean() {
    let desk = Desk::new();
    desk.notes_what_is_opened();
    desk.host(0, &login_args(&["login-claude"]));
    let who = account(&mut desk.conn(), "claude", "Work");
    let window = desk.open();
    to_the_sign_in(&window, "claude / Work");
    let shown = window.panel(|p| has_line(p, URL_OF_CLAUDE) && p["text_entry"] == true);
    assert!(body(&shown).contains("paste it below"), "{shown}");
    std::thread::sleep(Duration::from_millis(1500)); // the window asks how the sign-in stands all the time
    assert_eq!(desk.opened(), [URL_OF_CLAUDE]);
    desk.put_on_clipboard(CODE);
    window.key("ctrl+v");
    window.panel(|p| p["input_len"] == CODE.len());
    window.key("Return");
    signed_in(&window, "claude / Work");
    assert!(!window.ui().to_string().contains(CODE));
    assert_eq!(std::fs::read_to_string(desk.state().join("accounts").join(who).join("home/received_raw")).unwrap(), format!("{CODE}\n"));
    std::thread::sleep(Duration::from_millis(1500)); // no second one follows
    assert_eq!(desk.opened(), [URL_OF_CLAUDE]);
}

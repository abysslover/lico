use super::*;
use crate::gui::scroll_oracle::app;

fn open(names: &[(&str, bool)]) -> App {
    let mut app = app(1.0, false);
    app.panel_open(Step::Accounts);
    let p = app.ui.panel.as_mut().unwrap();
    (p.step, p.account) = (Step::Actions, "a1".into());
    app.panel_choice(Step::Actions, 'k');
    let list: Vec<Value> = names.iter().map(|(name, on)| json!({"name": name, "entries": 2, "on": on})).collect();
    app.on_services_async("a1", &json!({"ok": 1, "keyring": "ready", "names": list}));
    app
}

fn body(app: &App) -> Vec<String> {
    app.panel_view().unwrap().1
}

#[test]
fn the_names_are_lines_with_a_mark_and_the_filter_is_what_is_typed() {
    let mut app = open(&[("atlassian-api", true), ("Bank", false), ("Mail", false)]);
    assert!(app.text_mode());
    assert_eq!(body(&app)[HEAD..HEAD + 3], ["> [x]  atlassian-api  (2)", "  [ ]  Bank  (2)", "  [ ]  Mail  (2)"]);
    app.ed.put("ma");
    assert_eq!(body(&app)[HEAD], "> [ ]  Mail  (2)");
    app.ed.put("zz");
    assert_eq!(body(&app)[HEAD], "No name holds what you typed.");
    assert!(app.services_press(&Key::Named(NamedKey::Enter), false), "nothing to switch");
}

#[test]
fn a_switch_the_host_did_not_take_leaves_the_mark_and_is_said() {
    let mut app = open(&[("atlassian-api", false), ("Bank", false)]);
    assert!(app.services_click(HEAD + 1), "there is no host here");
    assert_eq!(body(&app)[HEAD..HEAD + 2], ["  [ ]  atlassian-api  (2)", "> [ ]  Bank  (2)"], "the keys follow the click");
    assert!(app.ui.panel.as_ref().unwrap().notice.starts_with("Not changed: "));
    assert!(!app.services_click(0) && !app.services_click(HEAD + 2), "the other lines are no name");
}

fn press(app: &mut App, key: NamedKey) {
    assert!(app.services_press(&Key::Named(key), false));
}

fn told(app: &mut App, service: &str, users: Value) {
    app.on_service_users("a1", service, &json!({"ok": 1, "keyring": "ready", "entries": users}));
}

#[test]
fn a_key_is_added_in_three_steps_and_escape_goes_back_one_at_a_time() {
    let mut app = open(&[("atlassian-api", true), ("Bank", false)]);
    let at = body(&app).iter().position(|line| line == ADD).unwrap();
    assert!(app.services_click(at));
    assert_eq!(body(&app)[HEAD..HEAD + 2], ["> atlassian-api  (2)", "  Bank  (2)"]);
    app.ed.put("new-one");
    assert_eq!(body(&app)[HEAD], "> + new-one", "what was typed is a new service");
    assert!(app.services_back() && !app.services_back(), "the first step is left, then the screen");
    press(&mut app, NamedKey::Tab);
    press(&mut app, NamedKey::Enter);
    told(&mut app, "Bank", json!([{"user": "late", "changed": 0}]));
    told(&mut app, "atlassian-api", json!([{"user": "email", "changed": 1_700_000_000}, {"user": "token", "changed": 0}]));
    assert_eq!(body(&app)[HEAD..HEAD + 2], [format!("> email  ({})", day(1_700_000_000)), "  token".to_string()], "an answer for another service is dropped");
    assert!(app.services_click(HEAD + 1));
    assert_eq!((body(&app)[0].as_str(), app.text_mode()), ("atlassian-api: token", false), "no key is typed");
    assert!(app.services_press(&Key::Character("x".into()), false) && app.ed.text().is_empty());
    assert!(app.services_back() && app.text_mode() && body(&app)[HEAD].starts_with("> email"));
}

#[test]
fn a_key_goes_to_the_command_on_its_input_and_what_came_of_it_is_said() {
    let dir = std::env::temp_dir().join(format!("lico-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = |name: &str, text: &str| {
        let path = dir.join(name);
        lico_testkit::stand_in(&path, text);
        path
    };
    let takes = script("takes", &format!("#!/bin/sh\necho \"$*\" > {0}/words\ncat > {0}/key\necho '{{\"new\":true}}'\n", dir.display()));
    let locked = script("locked", "#!/bin/sh\ncat > /dev/null\nexit 3\n");
    let mut app = open(&[("Bank", false)]);
    press(&mut app, NamedKey::Tab);
    app.ed.put("new-one");
    press(&mut app, NamedKey::Enter);
    told(&mut app, "new-one", json!([]));
    app.ed.put("me");
    press(&mut app, NamedKey::Enter);
    let notice = |app: &App| app.ui.panel.as_ref().unwrap().notice.clone();
    app.services_give(Err("Nothing was kept: the clipboard has no text."), &takes);
    assert!(notice(&app).contains("no text") && !dir.join("key").exists());
    app.services_give(Ok(b"made-up-value".to_vec()), &locked);
    assert!(notice(&app).contains("locked") && body(&app)[HEAD] == KEEP, "it can be tried again");
    app.services_give(Ok(b"made-up-value".to_vec()), &takes);
    assert!(notice(&app).starts_with("The key was added"), "{}", notice(&app));
    assert_eq!(std::fs::read_to_string(dir.join("key")).unwrap(), "made-up-value");
    assert_eq!(std::fs::read_to_string(dir.join("words")).unwrap(), "cred --data-dir . put --service new-one --user me\n", "the key is no argument");
    assert!(!body(&app).join("\n").contains("made-up"));
    app.services_back();
    app.services_back();
    assert!(body(&app).iter().any(|line| line.contains("[ ]  new-one  (1)")), "the new service can be allowed, and is not by itself");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_was_copied_is_one_line_without_the_space_around_it() {
    assert_eq!(key_of(" made-up \n"), Ok("made-up"));
    assert!(key_of(" \n").unwrap_err().contains("no text") && key_of("a\nb").unwrap_err().contains("several lines"));
    let long = "k".repeat(129);
    assert!(!valid_name(&long) && !valid_name("") && valid_name("me@example.org"), "a key that was typed as a name is not offered");
}

#[test]
fn a_long_list_is_shown_a_page_at_a_time() {
    let names: Vec<String> = (0..30).map(|i| format!("s{i:02}")).collect();
    let mut app = open(&names.iter().map(|n| (n.as_str(), false)).collect::<Vec<_>>());
    let down = |app: &mut App, key| assert!(app.services_press(&Key::Named(key), false));
    assert!(body(&app).contains(&"1 to 12 of 30".to_string()));
    down(&mut app, NamedKey::PageDown);
    assert_eq!(body(&app)[HEAD], "> [ ]  s12  (2)");
    down(&mut app, NamedKey::PageDown);
    down(&mut app, NamedKey::PageDown);
    down(&mut app, NamedKey::ArrowDown);
    assert!(body(&app).contains(&"25 to 30 of 30".to_string()) && body(&app)[HEAD + 5] == "> [ ]  s29  (2)", "the end: {:?}", body(&app));
}

#[test]
fn each_reason_for_no_list_is_said() {
    let mut app = open(&[]);
    let mut say = |reply: Value| {
        app.on_services_async("a1", &reply);
        body(&app)[HEAD].clone()
    };
    assert_eq!(say(json!({"ok": 1, "keyring": "ready", "names": []})), "The keyring has no entry with the name of a service.");
    assert_eq!(say(json!({"ok": 1, "keyring": "closed", "names": []})), "The keyring of this computer is locked, or there is none.");
    assert_eq!(say(json!({"ok": 0, "error": "option_unavailable"})), "The sessions of this account run on another computer, where this keyring is not.");
    assert!(say(json!({"ok": 0, "error": "host_timeout"})).starts_with("The keyring could not be read: "));
    app.on_services_async("a2", &json!({"ok": 1, "keyring": "closed", "names": []}));
    assert!(body(&app)[HEAD].starts_with("The keyring could not be read: "), "an answer for another account is dropped");
}

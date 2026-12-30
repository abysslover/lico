//! `/model` and `/effort` in the window: cards for the models and pictures for the efforts, picked by a click, a number, the keys or a word after the command. The agent never gets the command as a text
//! (M25-P14b). The menu of the right click in the conversation (M25-P14c) opens the same window; a terminal gets neither.

use lico_stage::menus::SESSION;
use lico_stage::proc::Proc;
use lico_stage::{calls, centre, each, new_session, received, sent, size, wait_until, Desk, Programs, Window};
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::time::Duration;

const EFFORTS: [&str; 6] = ["low", "medium", "high", "xhigh", "max", "Ultracode"];

/// A window with a session of `kind` in front.
fn window_of(kind: &str, more: Value) -> (Window, String, i64) {
    let desk = Desk::new();
    desk.set("LANG", "C.UTF-8");
    desk.host(0, &Programs::new().with(&desk.folder, kind, &[]).args(&desk.folder));
    let (sid, generation) = new_session(&mut desk.conn(), kind, more);
    if kind == "claude" {
        // until the program has said what it offers, the window would ask once and show the short list of its help
        wait_until(|| desk.conn().ok(json!({"op": "session.choices", "session": sid}))["source"] == "program");
    }
    let window = desk.open();
    window.to_front(&sid);
    (window, sid, generation)
}

fn claude() -> (Window, String, i64) {
    window_of("claude", json!({"mode": "default"}))
}

/// Types a line into the box and presses Enter.
fn command(window: &Window, line: &str) {
    window.type_text(line);
    window.key("Return");
}

/// The window of the model and the effort, once `check` holds for it.
fn choices(window: &Window, check: impl Fn(&Value) -> bool) -> Value {
    window.when(|u| Some(u["panel"]["choices"].clone()).filter(|c| c.is_object() && check(c)))
}

/// It, once its cards are drawn and it has at least so many models.
fn drawn(window: &Window, models: usize) -> Value {
    choices(window, |c| c["pictured"] == true && c["loading"] == false && c["ids"].as_array().is_some_and(|ids| ids.len() >= models))
}

fn says(window: &Window, sentence: &str) -> Value {
    choices(window, |c| c["sentence"] == sentence)
}

fn escape(window: &Window) {
    window.key("Escape");
    window.closed();
}

/// What the host asked of Claude to change.
fn asked(window: &Window) -> Vec<Value> {
    let all = sent(&window.folder, "claude").into_iter().filter(|m| m["type"] == "control_request").map(|mut m| m["request"].take());
    all.filter(|r| r["subtype"] == "set_model" || r["subtype"] == "apply_flag_settings").collect()
}

fn effort_is(level: &str) -> Value {
    json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": level}})
}

fn model_is(name: &str) -> Value {
    json!({"subtype": "set_model", "model": name})
}

#[test]
fn slash_model_shows_the_programs_own_list_and_a_number_or_a_click_switches_and_the_agent_never_reads_the_command() {
    let (window, sid, _) = claude();
    command(&window, "/model");
    let shown = drawn(&window, 5);
    let u = window.ui();
    assert!(u["panel"]["title"] == "Model and effort: claude" && shown["group"] == "model" && shown["model"] == "default", "{shown}");
    assert_eq!(shown["ids"], json!(["default", "opus", "fable", "sonnet", "haiku"]), "in the program's order; its help names only three of them");
    assert_eq!(each(&shown["models"], "current"), [true, false, false, false, false]);
    assert_eq!(shown["models"][0]["focused"], true);
    assert_eq!(each(&shown["efforts"], "name"), EFFORTS);
    assert!(each(&shown["efforts"], "enabled").iter().all(|on| on == true));
    assert!(shown["models"].as_array().unwrap().iter().all(|m| size(&m["rect"]).0 > 0 && size(&m["rect"]).1 > 0));
    let pictures: Vec<_> = shown["efforts"].as_array().unwrap().iter().map(|e| size(&e["rect"])).collect();
    assert!(pictures.iter().all(|p| p.0 == pictures[0].0 && p.0 >= 40 && p.1 > 0), "{pictures:?}");
    assert!(!u["panel"]["input"].as_str().unwrap_or("").contains("/model") && !u["input"].as_str().unwrap().contains("/model"), "the command is gone from the box");

    // the models are five: there is no ninth to pick
    window.key("9");
    assert!(window.ui()["panel"]["choices"]["model"] == "default" && asked(&window).is_empty());
    window.key("2");
    choices(&window, |c| c["model"] == "opus" && c["sentence"] == "Now on Opus.");
    window.click(centre(&shown["models"][3]["rect"]));
    let now = choices(&window, |c| c["model"] == "sonnet" && c["sentence"] == "Now on Sonnet.");
    assert!(now["models"][3]["current"] == true && now["loading"] == false, "{now}");
    assert_eq!(window.conn().ok(json!({"op": "session.choices", "session": sid}))["model"], "sonnet");
    assert_eq!(asked(&window), [model_is("opus"), model_is("sonnet")]);
    escape(&window);
    assert!(!std::fs::read_to_string(received(&window.folder, "claude")).unwrap().contains("/model"));
}

/// M31-P07y: the level it runs on is what the program said itself; Ultracode is no level.
#[test]
fn a_picture_switches_the_effort_the_keys_walk_over_both_rows_and_ultracode_is_turned_on_and_off() {
    let (window, ..) = claude();
    command(&window, "/model");
    let shown = drawn(&window, 5);
    assert!(shown["effort"] == "high" && shown["efforts"][2]["current"] == true, "{shown}");
    window.click(centre(&shown["efforts"][3]["rect"]));
    let now = choices(&window, |c| c["effort"] == "xhigh");
    assert_eq!(asked(&window), [effort_is("xhigh")]);
    assert!(now["group"] == "effort" && now["efforts"][3]["focused"] == true, "the click left the ring there: {now}");
    window.keys(&["Left", "Left", "Left"]);
    choices(&window, |c| c["efforts"][0]["focused"] == true);
    window.key("Return");
    let now = choices(&window, |c| c["effort"] == "low");
    for (on, sentence) in [(true, "Ultracode is now on."), (false, "Ultracode is now off.")] {
        window.click(centre(&now["efforts"][5]["rect"]));
        choices(&window, |c| c["ultracode"] == on && c["sentence"] == sentence && c["effort"] == "low");
    }
    window.click(centre(&now["models"][3]["rect"]));
    says(&window, "Now on Sonnet.");
    window.click(centre(&now["efforts"][0]["rect"]));
    choices(&window, |c| c["group"] == "effort");
    window.key("Tab");
    choices(&window, |c| c["group"] == "model" && c["models"][3]["focused"] == true);
    // two cards in a row: Up and Down go by a row
    for (key, card) in [("Up", 1), ("Down", 3)] {
        window.key(key);
        choices(&window, |c| c["models"][card]["focused"] == true);
    }
    escape(&window);
}

/// M31-P07y.
#[test]
fn a_slash_lists_what_the_program_takes_and_enter_writes_the_name_and_sends_nothing() {
    let (window, ..) = claude();
    let names = |u: &Value| each(&u["mention_popup"]["items"], "insert_token");
    window.type_text("/");
    let all = names(&window.until(|u| u["mention_popup"]["shown"] == true && u["mention_popup"]["items"].as_array().is_some_and(|items| !items.is_empty())));
    assert!(["/compact", "/review", "/model"].iter().all(|name| all.contains(&json!(name))), "{all:?}");
    window.type_text("rev");
    window.until(|u| names(u) == ["/review"]);
    window.key("Return");
    window.until(|u| u["mention_popup"]["shown"] == false && u["input"].as_str().unwrap().starts_with("/review"));
    assert!(!std::fs::read_to_string(received(&window.folder, "claude")).unwrap().contains("/review"));
}

/// M33-P05.
#[test]
fn an_effort_picked_while_the_agent_works_is_next_and_is_used_when_the_turn_ends() {
    let (window, sid, generation) = claude();
    let mut conn = window.conn();
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "t1", "text": "stall"}));
    wait_until(|| conn.ok(json!({"op": "session.choices", "session": sid}))["busy"] == true);
    command(&window, "/effort");
    let shown = drawn(&window, 5);
    assert_eq!(shown["sentence"], "A turn is running: what you choose is used as soon as this turn ends.");
    assert!(each(&shown["efforts"], "enabled").iter().all(|on| on == true));
    window.click(centre(&shown["efforts"][3]["rect"]));
    let kept = choices(&window, |c| c["next"] == "effort xhigh" && c["loading"] == false);
    assert!(kept["sentence"] == "Effort xhigh is used as soon as this turn ends." && kept["effort"] == "high" && kept["efforts"][3]["next"] == true, "{kept}");
    escape(&window);
    let strip = |u: &Value| u["telemetry"]["status_text"].as_str().unwrap_or("").to_string();
    window.until(|u| strip(u).contains("effort xhigh after this turn"));
    command(&window, "/effort");
    says(&window, "Chosen: effort xhigh. It is used as soon as this turn ends.");
    assert!(asked(&window).is_empty(), "nothing is asked of the program under its turn");
    std::fs::write(format!("{}.end", received(&window.folder, "claude").display()), "").unwrap();
    let done = choices(&window, |c| c["effort"] == "xhigh" && c["next"] == "");
    assert_eq!(done["sentence"], "The turn has ended. In use now: effort xhigh.");
    escape(&window);
    window.until(|u| !strip(u).is_empty() && !strip(u).contains("after this turn"));
    assert_eq!(asked(&window), [effort_is("xhigh")]);
}

#[test]
fn a_word_after_the_command_switches_at_once_and_a_word_the_program_does_not_offer_changes_nothing() {
    let (window, ..) = claude();
    command(&window, "/model OPUS"); // in letters of any size
    choices(&window, |c| c["model"] == "opus" && c["sentence"] == "Now on Opus.");
    escape(&window);
    command(&window, "/model gpt-9");
    choices(&window, |c| c["model"] == "opus" && c["sentence"] == "The program does not offer \"gpt-9\" as a model.");
    window.key("Return"); // the keys are on the model that runs
    says(&window, "Already on Opus.");
    escape(&window);
    command(&window, "/effort Max");
    choices(&window, |c| c["effort"] == "max" && c["sentence"] == "Effort is now max.");
    assert_eq!(asked(&window), [model_is("opus"), effort_is("max")]);
}

#[test]
fn the_menu_session_has_a_line_that_opens_the_same_window_on_the_models() {
    let (window, ..) = claude();
    let line = window.menu_entry(SESSION, "Model and effort...");
    assert!(line["label"] == "Model and effort..." && line["reason"].is_null() && line["key"] == "/model", "{line}");
    window.click(centre(&line["rect"]));
    let shown = drawn(&window, 5);
    assert_eq!(window.ui()["panel"]["title"], "Model and effort: claude");
    assert!(shown["group"] == "model" && shown["models"][0]["focused"] == true, "{shown}");
}

/// Picks a model that does not run in a session of `kind`; its number.
fn picks_another(window: &Window, sid: &str, kind: &str) -> Value {
    let mut conn = window.conn();
    wait_until(|| conn.ok(json!({"op": "session.choices", "session": sid}))["ready"] == true);
    command(window, "/model");
    let shown = drawn(window, 2);
    assert!(window.ui()["panel"]["title"] == format!("Model and effort: {kind}") && shown["provider"] == kind, "{shown}");
    let other = shown["models"].as_array().unwrap().iter().find(|m| m["current"] == false).unwrap();
    window.click(centre(&other["rect"]));
    let id = shown["ids"][other["index"].as_u64().unwrap() as usize].clone();
    choices(window, |c| c["model"] == id && c["sentence"].as_str().is_some_and(|s| s.starts_with("Now on ")));
    assert_eq!(conn.ok(json!({"op": "session.choices", "session": sid}))["model"], id);
    id
}

#[test]
fn codex_offers_its_own_models_and_a_pick_is_asked_of_the_host() {
    let (window, sid, _) = window_of("codex", json!({}));
    picks_another(&window, &sid, "codex");
}

#[test]
fn agy_offers_its_own_models_and_a_pick_is_told_to_it() {
    let (window, sid, _) = window_of("agy", json!({}));
    let id = picks_another(&window, &sid, "agy");
    let told = calls(&window.folder, "agy", "session/set_config_option");
    assert!(told.len() == 1 && told[0]["configId"] == "model" && told[0]["value"] == id, "{told:?}");
}

/// A point in the middle of the conversation.
fn in_the_chat(window: &Window) -> (f64, f64) {
    let layout = window.ui()["layout"].take();
    (layout["list_w"].as_f64().unwrap() + 300.0, layout["chat_top"].as_f64().unwrap() + 150.0)
}

/// The menu of the right click, once `check` holds for it.
fn menu(window: &Window, check: impl Fn(&Value) -> bool) -> Value {
    window.when(|u| Some(u["chatmenu"].clone()).filter(|m| m["open"] == true && check(m)))
}

fn right_click(window: &Window) -> Value {
    window.clicks(in_the_chat(window), 3, 1);
    menu(window, |m| m["items"].as_array().is_some_and(|items| !items.is_empty() && items.iter().all(|i| i["rect"].is_array())))
}

fn no_menu(window: &Window) {
    window.until(|u| u["chatmenu"] == json!({"open": false}));
}

fn on_the_row(window: &Window, row: &str) {
    choices(window, |c| c["pictured"] == true && c["group"] == row);
    assert_eq!(window.ui()["panel"]["title"], "Model and effort: claude");
    no_menu(window);
    escape(window);
}

fn renaming(window: &Window) {
    window.panel(|p| p["text_entry"] == true && p["title"].as_str().is_some_and(|t| t.contains("Rename")));
    no_menu(window);
    escape(window);
}

#[test]
fn a_right_click_in_the_conversation_opens_a_menu_and_a_click_or_a_key_on_a_line_opens_its_window() {
    let (window, ..) = claude();
    no_menu(&window);
    let shown = right_click(&window);
    let labels: Vec<_> = each(&shown["items"], "label").iter().map(|l| l.as_str().unwrap().split(':').next().unwrap().to_string()).collect();
    assert_eq!(labels, ["Model", "Effort", "Rename", "Move to folder...", "Reset session..."]);
    assert!(shown["selected"] == 0 && size(&shown["rect"]).0 > 0 && shown["items"].as_array().unwrap().iter().all(|i| size(&i["rect"]).0 > 0), "{shown}");
    window.click(centre(&shown["items"][1]["rect"]));
    on_the_row(&window, "effort");
    right_click(&window);
    window.key("Escape");
    no_menu(&window);
    assert!(window.ui()["panel"].is_null());

    let lines = right_click(&window)["items"].take();
    for (key, line) in [("Down", 1), ("Up", 0)] {
        window.key(key);
        menu(&window, |m| m["selected"] == line);
    }
    for line in [1, 0] {
        window.point(centre(&lines[line]["rect"]));
        menu(&window, |m| m["selected"] == line);
    }
    window.key("x");
    let u = window.ui();
    assert!(u["chatmenu"]["open"] == true && !u["input"].as_str().unwrap().contains('x'), "the menu takes every key while it is open");
    window.key("Down");
    menu(&window, |m| m["selected"] == 1);
    window.key("space");
    on_the_row(&window, "effort");
    right_click(&window);
    window.key("Return");
    on_the_row(&window, "model");
    // a click elsewhere closes it and does no more
    right_click(&window);
    let (x, y) = in_the_chat(&window);
    window.click((x + 200.0, y + 100.0));
    no_menu(&window);
    assert!(window.ui()["panel"].is_null());
    // M27-P04
    let rename = right_click(&window)["items"][2].take();
    assert_eq!(rename["label"], "Rename");
    window.click(centre(&rename["rect"]));
    renaming(&window);
    right_click(&window);
    window.keys(&["Down", "Down"]);
    menu(&window, |m| m["selected"] == 2);
    window.key("Return");
    renaming(&window);
    assert!(asked(&window).is_empty(), "the menu and the windows asked the program nothing");
}

#[test]
fn the_lines_of_the_right_click_say_what_runs_now() {
    let (window, ..) = claude();
    right_click(&window);
    window.key("Return");
    drawn(&window, 5);
    window.key("2");
    choices(&window, |c| c["model"] == "opus");
    escape(&window);
    let again = right_click(&window);
    assert!(again["items"][0]["label"] == "Model: opus" && again["items"][1]["label"].as_str().unwrap().starts_with("Effort"), "{again}");
    assert_eq!(asked(&window), [model_is("opus")]);
}

#[test]
fn a_terminal_gets_the_command_as_a_text_and_no_menu_from_a_right_click() {
    let desk = Desk::new();
    desk.set("LANG", "C.UTF-8");
    desk.plain_shell();
    let window = desk.open();
    window.open_shell();
    window.run_in_terminal("/model", "not found");
    assert!(window.ui()["panel"].is_null());
    window.clicks(in_the_chat(&window), 3, 1);
    assert_eq!(window.ui()["chatmenu"], json!({"open": false}));
}

/// M31-P13.
#[test]
fn a_goal_that_the_usage_limit_stopped_has_a_button_that_sets_it_to_work_again() {
    let conversation = lico_stage::agy::conversation();
    let (window, ..) = window_of("codex", json!({"resume_id": conversation}));
    let ends = |word: &str| std::fs::write(format!("{}.goal_end", received(&window.folder, "codex").display()), word).unwrap();
    let active = json!({"state": "active", "button": null});
    command(&window, "/goal a better picture");
    window.until(|u| u["goal"] == active && u["turn_stop"]["runs"] == true);
    ends("usageLimited");
    let button = window.when(|u| Some(u["goal"]["button"].clone()).filter(|b| b.is_array() && u["goal"]["state"] == "usage"));
    window.click(centre(&button));
    window.until(|u| u["goal"] == active);
    command(&window, "/goal pause");
    window.until(|u| u["goal"]["state"] == "paused");
    std::thread::sleep(Duration::from_millis(800));
    let u = window.ui();
    assert!(u["turn_stop"]["runs"] == true && u["goal"] == json!({"state": "paused", "button": null}), "a turn still works: {}", u["goal"]);
    ends("paused"); // the turn that ran ends, and no other begins
    window.until(|u| u["goal"]["button"].is_array());

    // while another program has the conversation open, the box is read only and there is no button
    let kept = window.folder.folder("sessions").join(format!("rollout-2026-10-01T10-00-00-{conversation}.jsonl"));
    std::fs::write(&kept, "").unwrap();
    let mut command = Command::new("sleep");
    command.arg("120").stdin(std::fs::File::open(&kept).unwrap()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut holder = Proc::start(command);
    window.until(|u| u["header"].as_str().is_some_and(|h| h.contains("읽기 전용 (sleep)")) && u["goal"] == json!({"state": "", "button": null}));
    holder.kill();
    window.until(|u| u["goal"]["button"].is_array());
}

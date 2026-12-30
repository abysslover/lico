//! M22-P04b / M22-P07: account icon in toolbar, 3-step new-session wizard, Local LLM scan, Bot wizard, and chips/cards.

use lico_stage::accounts::account;
use lico_stage::menus::SESSION;
use lico_stage::model_server::{openai_models, processes_at, ModelServer, Process, Socket};
use lico_stage::{centre, claude_args, wait_until, Desk, Window};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::time::Duration;

fn step_title(panel: &Value) -> &str {
    panel["form"]["wizard"]["title"].as_str().unwrap_or("")
}

fn shift_click(window: &Window, at: (f64, f64)) {
    let since = window.frames();
    let (wx, wy, ..) = window.display.place(window.id());
    window.display.point(at.0.trunc() + f64::from(wx), at.1.trunc() + f64::from(wy));
    window.display.key_down("shift");
    window.display.press(1, 1);
    window.display.key_up("shift");
    window.settle(since, 200);
}

fn setup_desk(accounts: &[(&str, &str)], extra: &[OsString]) -> (Desk, BTreeMap<String, String>) {
    let desk = Desk::new();
    let mut args = claude_args(&desk.folder);
    args.extend(extra.iter().cloned());
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let mut made = BTreeMap::new();
    for &(label, provider) in accounts {
        made.insert(label.to_string(), account(&mut conn, provider, label));
    }
    (desk, made)
}

fn ready(window: &Window) -> Value {
    window.send("load");
    window.until(|u| {
        u["toolbar"]["shown"] == true
            && u["sidebar"]["shown"] == true
            && u["toolbar"]["buttons"][0]["rect"].is_array()
    })
}

fn button(window: &Window, id: &str) -> Value {
    window.ui()["toolbar"]["buttons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == id)
        .unwrap_or_else(|| panic!("no toolbar button {id:?}"))
        .clone()
}

fn panel_until(window: &Window, mut pred: impl FnMut(&Value) -> bool) -> Value {
    window.when(|u| {
        let p = &u["panel"];
        (!p.is_null() && pred(p)).then(|| p.clone())
    })
}

fn step(window: &Window, page: u64) -> Value {
    panel_until(window, |p| {
        p["form"].is_object()
            && p["form"]["wizard"]["page"].as_u64() == Some(page)
            && (page > 0 || p["form"]["tiles"].as_array().is_some_and(|ts| ts.iter().all(|t| t["rect"].is_array())))
    })
}

fn boxes(window: &Window, page: u64) -> (Value, BTreeMap<String, Value>) {
    let p = panel_until(window, |p| {
        p["form"].is_object()
            && p["form"]["wizard"]["page"].as_u64() == Some(page)
            && p["form"]["cards"].as_array().is_some_and(|cs| {
                !cs.is_empty()
                    && cs.iter().all(|c| c["items"].as_array().is_some_and(|is| is.iter().all(|i| i["rect"].is_array())))
            })
    });
    let mut map = BTreeMap::new();
    for c in p["form"]["cards"].as_array().unwrap() {
        let key = c["label"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| c["items"][0]["text"].as_str().unwrap_or(""));
        map.insert(key.to_string(), c.clone());
    }
    (p, map)
}

fn gray_at(window: &Window, rect: &Value, inset: usize) -> u8 {
    window.shot().gray(rect[0].as_f64().unwrap() as usize + inset, rect[1].as_f64().unwrap() as usize + inset)
}

fn ink(window: &Window, rect: &Value, threshold: u8) -> usize {
    window.shot().bright(
        (
            rect[0].as_f64().unwrap() as usize,
            rect[1].as_f64().unwrap() as usize,
            rect[2].as_f64().unwrap() as usize,
            rect[3].as_f64().unwrap() as usize,
        ),
        threshold,
    )
}

fn body_lines(panel: &Value) -> Vec<&str> {
    panel["body"].as_array().unwrap().iter().filter_map(Value::as_str).collect()
}

#[test]
fn the_account_icon_leads_the_toolbar_it_is_lit_while_there_is_no_account_and_the_plus_and_the_house_are_never_greyed() {
    let (desk, _) = setup_desk(&[], &[]);
    let window = desk.open();
    ready(&window);

    let buttons = window.when(|u| {
        let b = u["toolbar"]["buttons"].as_array()?;
        (b.first().is_some_and(|first| first["active"] == true)).then(|| b.clone())
    });
    let ids: Vec<&str> = buttons.iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        vec![
            "accounts", "new_bot", "new_session", "new_browser", "new_terminal",
            "dashboard", "words", "call_tab", "fold_answers", "chat_verbosity", "theme",
        ]
    );
    let icons: Vec<&str> = buttons.iter().map(|b| b["icon"].as_str().unwrap()).collect();
    assert_eq!(
        icons,
        vec!["account", "bot", "plus", "browser", "terminal", "dashboard", "search", "phone", "unfold", "chat_only", "moon"]
    );
    assert!(buttons[0]["label"].as_str().unwrap_or("").starts_with("Accounts: none yet"));
    let actives: Vec<bool> = buttons.iter().map(|b| b["active"].as_bool().unwrap()).collect();
    assert_eq!(actives, vec![true, false, false, false, false, false, false, true, false, false, false]);

    let sb = window.ui()["sidebar"].clone();
    let has_folder = !sb["cwd"].as_str().unwrap_or("").is_empty() && sb["global_scope"] != true;
    assert!(
        buttons.iter().filter(|b| b["id"] != "dashboard").all(|b| b["enabled"] == true && b["reason"].is_null())
            && buttons.iter().all(|b| b["rect"].is_array()),
        "the plus and the robot are not greyed: Local LLM needs no account"
    );
    let dash = buttons.iter().find(|b| b["id"] == "dashboard").unwrap();
    assert_eq!(dash["enabled"], has_folder);
    assert!(
        buttons.windows(2).all(|w| w[0]["rect"][2].as_f64().unwrap() <= w[1]["rect"][0].as_f64().unwrap()),
        "left to right, the account first"
    );
    assert!(gray_at(&window, &buttons[0]["rect"], 2) > gray_at(&window, &buttons[1]["rect"], 2), "the account icon is lit");

    window.click(centre(&buttons[0]["rect"]));
    panel_until(&window, |p| p["title"] == "Accounts");
    window.key("Escape");
    window.until(|u| u["panel"].is_null());

    account(&mut desk.conn(), "claude", "ClaudeWork");
    window.send("load");
    let after = window.when(|u| {
        let b = u["toolbar"]["buttons"].as_array()?;
        (b.first().is_some_and(|first| first["active"] == false)).then(|| b.clone())
    });
    assert_eq!(after[0]["label"], "Accounts");
    assert!(after.iter().all(|b| b["enabled"] == true), "{after:?}");
}

#[test]
fn the_plus_shows_three_icons_one_is_grey_without_an_account_and_each_step_asks_one_thing_until_the_session_starts() {
    let (desk, made) = setup_desk(&[("Work", "claude")], &[]);
    let project = desk.folder.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project_s = project.to_string_lossy().into_owned();
    let mut conn = desk.conn();
    let window = desk.open();
    ready(&window);

    window.click(centre(&button(&window, "new_session")["rect"]));
    let first = step(&window, 0);
    let form = &first["form"];
    assert_eq!(step_title(&first), "New session - step 1 of 3 - Choose");
    assert_eq!(first["text_entry"], false);
    let tiles = form["tiles"].as_array().unwrap();
    let provs: Vec<&str> = tiles.iter().map(|t| t["provider"].as_str().unwrap()).collect();
    let enabled: Vec<bool> = tiles.iter().map(|t| t["enabled"].as_bool().unwrap()).collect();
    let icons: Vec<&str> = tiles.iter().map(|t| t["icon"].as_str().unwrap()).collect();
    let words: Vec<&str> = tiles.iter().map(|t| t["word"].as_str().unwrap()).collect();
    assert_eq!(provs, vec!["claude", "agy", "codex", "local"]);
    assert_eq!(enabled, vec![true, false, false, true]);
    assert_eq!(icons, vec!["claude", "agy", "codex", "local"]);
    assert_eq!(words, vec!["Claude", "agy", "Codex", "Local LLM"]);
    let said = body_lines(&first).join("\n");
    for w in ["Provider", "Account", "Folder", "Name", "Model", "Effort", "Start session"] {
        assert!(!said.contains(w), "unexpected {w:?} in {said:?}");
    }
    assert!(said.contains("Codex needs an account first") && said.contains("agy is not installed on this machine") && !said.contains("agy needs an account"), "{said}");

    let rects: Vec<&Value> = tiles.iter().map(|t| &t["rect"]).collect();
    let dims: BTreeSet<(i64, i64)> = rects
        .iter()
        .map(|r| ((r[2].as_f64().unwrap() - r[0].as_f64().unwrap()).round() as i64, (r[3].as_f64().unwrap() - r[1].as_f64().unwrap()).round() as i64))
        .collect();
    assert_eq!(dims.len(), 1);
    assert!(rects[0][2].as_f64().unwrap() - rects[0][0].as_f64().unwrap() >= 40.0);
    assert!(rects.windows(2).all(|w| w[0][2].as_f64().unwrap() < w[1][0].as_f64().unwrap()));
    let (claude, agy, codex, local) = (rects[0], rects[1], rects[2], rects[3]);
    assert!(ink(&window, claude, 180) > 150 && ink(&window, local, 180) > 150);
    assert!(ink(&window, codex, 180) == 0 && ink(&window, codex, 90) > 100 && ink(&window, agy, 180) == 0 && ink(&window, agy, 90) > 100);
    assert_eq!(tiles[0]["focus"], true);
    assert!(gray_at(&window, claude, 4) > gray_at(&window, local, 4) && gray_at(&window, local, 4) > gray_at(&window, codex, 4));

    window.point(centre(local));
    let hovered_panel = step(&window, 0);
    let hovered: Vec<bool> = hovered_panel["form"]["tiles"].as_array().unwrap().iter().map(|t| t["hover"].as_bool().unwrap()).collect();
    assert_eq!(hovered, vec![false, false, false, true]);
    assert_eq!(gray_at(&window, local, 4), gray_at(&window, claude, 4));
    assert!(body_lines(&hovered_panel).contains(&"Local LLM"));

    window.click(centre(codex));
    let grey = step(&window, 0);
    assert_eq!(grey["form"]["focus"], "Pick(2)");
    assert!(body_lines(&grey).iter().any(|l| l.contains("Codex needs an account")));
    assert_eq!(grey["form"]["wizard"]["page"], 0);
    window.click(centre(agy));
    let grey = step(&window, 0);
    assert_eq!(grey["form"]["focus"], "Pick(1)");
    assert!(body_lines(&grey).iter().any(|l| l.contains("agy is not installed on this machine")));
    assert_eq!(grey["form"]["wizard"]["page"], 0);
    assert!(window.ui()["terminal"]["tabs"].as_array().unwrap().is_empty());

    window.key("Escape");
    window.until(|u| u["panel"].is_null());
    window.key("ctrl+n");
    assert_eq!(step(&window, 0)["form"]["focus"], "Pick(0)");
    window.key("Right");
    panel_until(&window, |p| p["form"]["focus"] == "Pick(1)");
    window.key("Left");
    panel_until(&window, |p| p["form"]["focus"] == "Pick(0)");
    window.key("shift+Return");

    let second = step(&window, 1);
    assert_eq!(step_title(&second), "New session - step 2 of 3 - Account and folder");
    assert_eq!(second["text_entry"], true);
    assert_eq!(second["form"]["focus"], "Folder");
    assert_eq!((second["form"]["provider"].as_str(), second["form"]["account"].as_str()), (Some("claude"), Some(made["Work"].as_str())));
    let first5: Vec<&str> = body_lines(&second).iter().take(5).filter(|l| !l.trim().is_empty()).map(|l| l.trim_start_matches(['>', ' ']).split_whitespace().next().unwrap()).collect();
    assert_eq!(first5, vec!["Account", "Folder", "Sign", "Back", "Next"]);
    assert!(!body_lines(&second).iter().any(|l| {
        let s = l.trim_start_matches(['>', ' ']);
        ["Name", "Model", "Effort", "Permission"].iter().any(|p| s.starts_with(p))
    }));
    window.type_text(&project_s);
    window.key("Return");

    let third = step(&window, 2);
    assert_eq!(step_title(&third), "New session - step 3 of 3 - Options and start");
    assert_eq!(third["form"]["focus"], "Name");
    assert_eq!(third["form"]["folder"], project_s.as_str());
    assert!(body_lines(&third).iter().any(|l| l.trim_start_matches(['>', ' ']).starts_with("Start session")));
    assert!(body_lines(&third).iter().any(|l| l.trim_start_matches(['>', ' ']).starts_with("Back")));
    window.key("Escape");
    let back = step(&window, 1);
    assert_eq!(back["input"], project_s.as_str());
    assert_eq!(back["form"]["focus"], "Folder");
    window.key("Escape");
    step(&window, 0);
    assert!(conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().is_empty());
    window.key("shift+Return");
    step(&window, 1);
    window.key("Return");
    step(&window, 2);
    window.type_text("api");
    window.key("Return");
    let state = window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|r| r.len() == 1));
    let entry = conn.ok(json!({"op": "status"}))["sessions"][0].clone();
    assert_eq!(
        (entry["cwd"].as_str(), entry["name"].as_str(), entry["account"].as_str(), entry["provider"].as_str()),
        (Some(project_s.as_str()), Some("api"), Some(made["Work"].as_str()), Some("claude"))
    );
    assert_eq!(state["selected"], entry["session"]);

    window.key("ctrl+shift+o");
    let plain = panel_until(&window, |p| p["form"].is_object());
    assert_eq!(plain["title"], "New session");
    assert!(plain["form"]["wizard"].is_null() && plain["form"]["tiles"].is_null());
    let rows: Vec<&str> = body_lines(&plain)
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.trim_start_matches(['>', ' ']).split_whitespace().next().unwrap())
        .filter(|r| *r != "recent")
        .take(4)
        .collect();
    assert_eq!(rows, vec!["Provider", "Account", "Folder", "Name"]);
    window.key("Escape");
    window.until(|u| u["panel"].is_null());
}

#[test]
fn local_llm_needs_no_account_and_looks_at_this_machine_as_soon_as_its_icon_is_chosen() {
    let server = ModelServer::new(openai_models(&["tiny-llama", "qwen-small"]));
    let desk = Desk::new();
    let fake_proc = desk.folder.join("fake_proc");
    processes_at(
        &fake_proc,
        &[Socket::listens("127.0.0.1", server.port, 10)],
        &[Process { pid: 7, name: "server-process", sockets: vec![10], readable: true }],
    );
    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), fake_proc.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let window = desk.open();
    ready(&window);

    window.click(centre(&button(&window, "new_session")["rect"]));
    let first = step(&window, 0);
    let enabled: Vec<bool> = first["form"]["tiles"].as_array().unwrap().iter().map(|t| t["enabled"].as_bool().unwrap()).collect();
    assert_eq!(enabled, vec![false, false, false, true]);
    assert_eq!(first["form"]["focus"], "Pick(3)");
    assert!(body_lines(&first).iter().any(|l| l.contains("Claude and Codex need an account first")));
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(server.connections(), 0, "the icons look at nothing");

    window.click(centre(&first["form"]["tiles"][3]["rect"]));
    let second = step(&window, 1);
    panel_until(&window, |p| p["form"]["scanned"] == true);
    let p_now = window.ui()["panel"].clone();
    let form = &p_now["form"];
    assert!(server.connections() > 0, "choosing the Local LLM icon looked at this machine");
    assert_eq!(step_title(&second), "New session - step 2 of 3 - Local LLM server");
    let servers = form["servers"].as_array().unwrap();
    assert_eq!(servers.len(), 1);
    assert!(servers[0].as_str().unwrap_or("").contains("openai"), "{servers:?}");
    assert_eq!(form["focus"], "Server");
    assert_eq!(form["local_model"], "tiny-llama");
    assert!(form["problem"].is_null());
    let body = body_lines(&p_now);
    assert!(body.iter().any(|l| l.starts_with("> 127.0.0.1:") && l.contains("openai")));
    assert!(body.iter().any(|l| l.contains("Found 1 server")));

    let (two_panel, two) = boxes(&window, 1);
    let srv_cards: Vec<&Value> = two_panel["form"]["cards"].as_array().unwrap().iter().filter(|c| c["items"][0]["text"].as_str().unwrap_or("").starts_with("127.0.0.1:")).collect();
    assert_eq!(srv_cards.len(), 1);
    assert_eq!(srv_cards[0]["items"][0]["chosen"], true);
    assert_eq!(srv_cards[0]["items"][0]["icon"], "local");
    assert!(srv_cards[0]["items"][0]["hint"].as_str().unwrap_or("").contains("openai"));
    assert_eq!(two["Server"]["items"][0]["text"], "Look again");
    let look = &two["Server"]["items"][0]["rect"];
    assert_eq!(
        window.shot().bright((look[2].as_f64().unwrap() as usize + 14, look[1].as_f64().unwrap() as usize, 1190, look[3].as_f64().unwrap() as usize), 90),
        0,
        "text beside Look again card must be covered"
    );

    window.click(centre(&two["Next"]["items"][0]["rect"]));
    let third = step(&window, 2);
    assert_eq!(step_title(&third), "New session - step 3 of 3 - Options and start");
    assert!(!body_lines(&third).iter().any(|l| {
        let s = l.trim_start_matches(['>', ' ']);
        s.starts_with("Folder") || s.starts_with("Account")
    }));
    let (_, three) = boxes(&window, 2);
    let model_texts: Vec<&str> = three["Model"]["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()).collect();
    assert_eq!(model_texts, vec!["tiny-llama", "qwen-small"]);
    assert!(!three.contains_key("Effort") && !three.contains_key("Permission"));
    window.click(centre(&three["Model"]["items"][1]["rect"]));
    let (p_m, three2) = boxes(&window, 2);
    assert_eq!(p_m["form"]["local_model"], "qwen-small");
    window.click(centre(&three2["Start session"]["items"][0]["rect"]));
    wait_until(|| !conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().is_empty());
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"][0]["provider"], "local");
}

#[test]
fn the_house_opens_the_same_wizard_for_a_home_session_with_no_folder_and_starts_one() {
    let (desk, made) = setup_desk(&[("Work", "claude")], &[]);
    let mut conn = desk.conn();
    let window = desk.open();
    ready(&window);

    window.menu_click(SESSION, "New Bot session");
    let first = step(&window, 0);
    assert_eq!(step_title(&first), "New Bot session - step 1 of 3 - Choose");
    assert_eq!(first["form"]["wizard"]["home"], true);
    shift_click(&window, centre(&first["form"]["tiles"][0]["rect"]));
    let second = step(&window, 1);
    assert_eq!(step_title(&second), "New Bot session - step 2 of 3 - Account");
    assert_eq!(second["form"]["focus"], "Account");
    assert_eq!(second["text_entry"], false);
    assert!(!body_lines(&second).iter().any(|l| {
        let s = l.trim_start_matches(['>', ' ']);
        s.starts_with("Folder") || s.starts_with("Recent")
    }));
    assert!(body_lines(&second).iter().any(|l| l.contains("Bot session") && l.contains("scratch workspace")));
    window.key("Return");
    step(&window, 2);
    window.key("Return");
    let home = window.until(|u| {
        u["panel"].is_null() && u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1) && u["telemetry"]["shown"] == true
    });
    let tab = &home["tabs"]["items"][0];
    assert_eq!(tab["global"], true);
    assert_eq!(tab["picture"], "bot");
    let entry = conn.ok(json!({"op": "status"}))["sessions"][0].clone();
    assert_eq!((entry["account"].as_str(), entry["provider"].as_str()), (Some(made["Work"].as_str()), Some("claude")));
}

#[test]
fn the_second_and_third_step_paint_chips_and_cards_and_a_click_on_one_chooses_it() {
    let (desk, made) = setup_desk(&[("Work", "claude"), ("Home", "claude")], &[]);
    let project = desk.folder.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project_s = project.to_string_lossy().into_owned();
    let mut conn = desk.conn();
    let window = desk.open();
    ready(&window);

    window.click(centre(&button(&window, "new_session")["rect"]));
    shift_click(&window, centre(&step(&window, 0)["form"]["tiles"][0]["rect"]));
    window.type_text(&project_s);
    let (_, two) = boxes(&window, 1);
    let acc = &two["Account"];
    let acc_items = acc["items"].as_array().unwrap();
    let names: Vec<&str> = acc_items.iter().map(|i| i["text"].as_str().unwrap()).collect();
    assert_eq!(acc["chips"], true);
    assert_eq!(*names.last().unwrap(), "+ New account");
    let mut labels: Vec<&str> = names[..names.len() - 1].iter().map(|n| n.split(' ').next().unwrap()).collect();
    labels.sort();
    assert_eq!(labels, vec!["Home", "Work"]);
    let acc_icons: Vec<&str> = acc_items.iter().map(|i| i["icon"].as_str().unwrap()).collect();
    assert_eq!(acc_icons, vec!["claude", "claude", "plus"]);
    assert_eq!(acc_items.iter().filter(|i| i["chosen"] == true).count(), 1);
    assert!(!two.contains_key("Folder"));
    assert_eq!(two["Back"]["items"][0]["icon"], "back");
    assert_eq!(two["Next"]["items"][0]["enabled"], true);
    assert_eq!(two["Next"]["items"][0]["hint"], "Enter");

    let first_chip = acc_items.iter().find(|i| i["chosen"] == true).unwrap();
    let other_chip = acc_items[..acc_items.len() - 1].iter().find(|i| i["chosen"] != true).unwrap();
    assert!(gray_at(&window, &first_chip["rect"], 2) > gray_at(&window, &other_chip["rect"], 2));

    let row_y = (first_chip["rect"][1].as_f64().unwrap() + first_chip["rect"][3].as_f64().unwrap()) / 2.0;
    let beside_x = acc_items.last().unwrap()["rect"][2].as_f64().unwrap() + 60.0;
    window.click((beside_x, row_y));
    let first_label = first_chip["text"].as_str().unwrap().split(' ').next().unwrap();
    assert_eq!(boxes(&window, 1).0["form"]["account"], made[first_label].as_str());

    window.click(centre(&other_chip["rect"]));
    let (now_panel, now) = boxes(&window, 1);
    let other_label = other_chip["text"].as_str().unwrap().split(' ').next().unwrap();
    let chosen_flags: Vec<bool> = now["Account"]["items"].as_array().unwrap().iter().map(|i| i["chosen"].as_bool().unwrap()).collect();
    let expected_flags: Vec<bool> = acc_items.iter().map(|i| i["text"] == other_chip["text"]).collect();
    assert_eq!(chosen_flags, expected_flags);
    assert_eq!(now_panel["form"]["account"], made[other_label].as_str());
    assert_eq!(now["Account"]["focus"], true);
    assert_eq!(now_panel["form"]["folder"], project_s.as_str());

    window.click(centre(&now["Next"]["items"][0]["rect"]));
    let (_, three) = boxes(&window, 2);
    assert_eq!([three["Model"]["chips"].as_bool(), three["Effort"]["chips"].as_bool(), three["Permission"]["chips"].as_bool()], [Some(true), Some(true), Some(true)]);
    assert!(!three.contains_key("Name"));
    let models: Vec<&str> = three["Model"]["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()).collect();
    let perms: Vec<&str> = three["Permission"]["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()).collect();
    assert_eq!(models, vec!["default", "fable", "opus", "sonnet", "haiku"]);
    assert_eq!(perms, vec!["Skip agent prompts", "Ask for approval"]);

    for (row, text) in [("Model", "opus"), ("Effort", "high"), ("Permission", "Ask for approval")] {
        let (_, b) = boxes(&window, 2);
        let item = b[row]["items"].as_array().unwrap().iter().find(|i| i["text"] == text).unwrap();
        window.click(centre(&item["rect"]));
    }
    let (p_done, three_done) = boxes(&window, 2);
    let form = &p_done["form"];
    assert_eq!(
        (form["model"].as_str(), form["effort"].as_str(), form["mode"].as_str(), form["focus"].as_str()),
        (Some("opus"), Some("high"), Some("default"), Some("Permission"))
    );
    assert!(conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().is_empty());
    window.click(centre(&three_done["Start session"]["items"][0]["rect"]));
    window.until(|u| u["panel"].is_null());
    wait_until(|| !conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().is_empty());
    let entry = conn.ok(json!({"op": "status"}))["sessions"][0].clone();
    assert_eq!(
        (entry["cwd"].as_str(), entry["account"].as_str(), entry["chosen_model"].as_str(), entry["chosen_effort"].as_str()),
        (Some(project_s.as_str()), Some(made[other_label].as_str()), Some("opus"), Some("high"))
    );

    window.key("ctrl+n");
    step(&window, 0);
    window.key("shift+Return");
    let (again_panel, _) = boxes(&window, 1);
    let card = again_panel["form"]["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["items"][0]["text"] == project_s.as_str())
        .unwrap()
        .clone();
    assert_eq!(card["chips"], false);
    assert_eq!(card["items"][0]["chosen"], true);
    window.key("ctrl+u");
    panel_until(&window, |p| p["input"] == "");
    window.click(centre(&card["items"][0]["rect"]));
    panel_until(&window, |p| p["input"] == project_s.as_str() && p["form"]["focus"] == "Folder");
    window.key("Escape");
    window.key("Escape");
}

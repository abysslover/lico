//! `Native` in the window: a person who used Claude Code and Codex before Lico finds those conversations without a question, goes on with them under their own login, and may turn it off.

use lico_stage::accounts::account;
use lico_stage::agy::{conversation, own};
use lico_stage::menus::VIEW;
use lico_stage::proc::{environ, Proc};
use lico_stage::{argv, centre, each, new_session, seeds, wait_until, Conn, Desk, Programs, Window};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LABELS: [&str; 2] = ["Native (~/.claude)", "Native (~/.codex)"];

/// A desk of a person who worked before Lico, and its project folder.
fn desk() -> (Desk, PathBuf) {
    let desk = Desk::new();
    desk.set("LANG", "C.UTF-8");
    desk.host(0, &Programs::new().with(&desk.folder, "claude", &[]).with(&desk.folder, "codex", &[]).args(&desk.folder));
    let project = desk.folder.folder("proj-alpha").canonicalize().unwrap();
    (desk, project)
}

fn of_claude(desk: &Desk, id: &str, project: &Path, asked: &str, at: u64) {
    seeds::claude(&desk.folder.join("home/.claude"), "p", id, project.to_str().unwrap(), asked, "an answer", at);
}

/// The window with a session of the account `who` in the project folder in front.
fn opened(desk: &Desk, who: &str, project: &Path) -> (Window, String) {
    let (here, _) = new_session(&mut desk.conn(), "claude", json!({"account": who, "mode": "auto", "cwd": project, "name": "Here"}));
    let window = desk.open();
    window.send("load");
    window.to_front(&here);
    window.until(|u| u["sidebar"]["cwd"] == project.to_str().unwrap() && u["sidebar"]["parent"].is_string());
    (window, here)
}

fn no_question(window: &Window) {
    let sidebar = window.ui()["sidebar"].take();
    assert!(sidebar.get("native_prompt").is_none(), "{}", sidebar["native_prompt"]);
    assert_eq!(each(&sidebar["native"], "label"), LABELS);
}

/// The tab Chats, once it lists `at_least` conversations.
fn chats(window: &Window, at_least: i64) -> Vec<Value> {
    window.click(centre(&window.ui()["sidebar"]["chats_tab_rect"]));
    let listed = window.when(|u| Some(u["sidebar"].clone()).filter(|s| s["tab"] == "chats" && s["chats_loading"] == false && s["chats_total"].as_i64() >= Some(at_least)));
    listed["chats_entries"].as_array().unwrap().clone()
}

fn card<'a>(cards: &'a [Value], id: &str) -> &'a Value {
    cards.iter().find(|c| c["provider_session"] == id).unwrap_or_else(|| panic!("{id} is not listed: {cards:?}"))
}

fn tabs(window: &Window) -> usize {
    window.ui()["tabs"]["items"].as_array().unwrap().len()
}

fn state(conn: &mut Conn, program: &str) -> Value {
    conn.ok(json!({"op": "account.list"}))["native"].as_array().unwrap().iter().find(|n| n["provider"] == program).unwrap()["state"].clone()
}

/// M11-P01, M22-P02.
#[test]
fn nothing_is_asked_about_the_persons_own_login_and_the_view_menu_turns_it_off_and_on() {
    let (desk, project) = desk();
    let mut conn = desk.conn();
    let who = account(&mut conn, "claude", "ClaudeWork");
    let (window, _) = opened(&desk, &who, &project);
    assert_eq!([state(&mut conn, "claude"), state(&mut conn, "codex")], ["on", "on"]);
    std::thread::sleep(Duration::from_millis(2500)); // no question comes later either
    no_question(&window);
    for (now, next) in [("on", "off"), ("off", "on")] {
        let line = window.menu_entry(VIEW, "Use existing Claude Code login");
        assert!(line["label"].as_str().unwrap().ends_with(&format!(": {now}")), "{line}");
        window.click(centre(&line["rect"]));
        wait_until(|| state(&mut conn, "claude") == next);
        window.until(|u| u["sidebar"]["native"].as_array().unwrap().iter().any(|n| n["provider"] == "claude" && n["state"] == next));
        assert_eq!(state(&mut conn, "codex"), "on", "the other program is not touched");
    }
}

#[test]
fn the_conversations_of_before_are_in_chats_and_a_click_goes_on_with_one_in_the_persons_own_home() {
    let (desk, project) = desk();
    let mut conn = desk.conn();
    let who = account(&mut conn, "claude", "ClaudeWork");
    account(&mut conn, "codex", "CodexWork");
    of_claude(&desk, own("cl-nat-old"), &project, "native old task", 1_760_000_100);
    of_claude(&desk, own("cl-nat-new"), &project, "native new task", 1_760_000_500);
    seeds::codex(&desk.folder.join("home/.codex"), conversation(), project.to_str().unwrap(), "codex native task", "codex native answer", 1_760_000_600);
    let (window, _) = opened(&desk, &who, &project);
    no_question(&window);
    let cards = chats(&window, 3);
    for (id, label) in [(own("cl-nat-old"), LABELS[0]), (own("cl-nat-new"), LABELS[0]), (conversation(), LABELS[1])] {
        assert_eq!(card(&cards, id)["account_label"], label);
    }
    window.click(centre(&window.ui()["sidebar"]["dir_tab_rect"]));
    window.until(|u| u["sidebar"]["tab"] == "directories");
    let cards = chats(&window, 3);
    let newest = card(&cards, own("cl-nat-new"));
    assert!(newest["title"].as_str().unwrap().contains("native new task"), "{newest}");
    let before = argv(&desk.folder, "claude").len();
    window.click(centre(&newest["rect"]));
    window.until(|u| u["tabs"]["items"].as_array().unwrap().len() == 2 && u["header"].as_str().is_some_and(|h| h.contains(LABELS[0])));
    wait_until(|| argv(&desk.folder, "claude").len() == before + 1);
    assert!(argv(&desk.folder, "claude")[before].iter().any(|word| word == own("cl-nat-new")));
}

/// M11-P03.
#[test]
fn a_conversation_that_another_terminal_writes_is_refused_and_a_closed_one_goes_on_with_nothing_of_an_account() {
    let (desk, project) = desk();
    let mut conn = desk.conn();
    let [work, empty] = ["ClaudeWork", "EmptyOne"].map(|label| account(&mut conn, "claude", label));
    // Claude Code in another terminal, in the folder of the project
    let elsewhere = desk.folder.folder("fakebin").join("claude");
    lico_testkit::stand_in(&elsewhere, "#!/bin/sh\ni=0\nwhile [ $i -lt 600 ]; do sleep 1; i=$((i+1)); done\n");
    let mut command = Command::new(&elsewhere);
    command.current_dir(&project);
    let _terminal = Proc::start(command);
    of_claude(&desk, own("cl-before-lico"), &project, "work I did before Lico", 1_760_000_100);
    of_claude(&desk, own("cl-open-terminal"), &project, "work the other terminal writes", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs());
    let (window, here) = opened(&desk, &work, &project);
    no_question(&window);
    let cards = chats(&window, 2);
    let (closed, live) = (card(&cards, own("cl-before-lico")), card(&cards, own("cl-open-terminal")));
    assert!(closed["running_elsewhere"] == false && live["running_elsewhere"] == true, "{cards:?}");
    assert_eq!(closed["account_label"], LABELS[0]);
    assert!(live["title"].as_str().unwrap().contains("work the other terminal writes"), "{live}");

    let before = (tabs(&window), argv(&desk.folder, "claude").len());
    window.click(centre(&live["rect"]));
    window.until(|u| u["header"].as_str().is_some_and(|h| h.contains("running in another terminal; it cannot be resumed from here")));
    let native = window.ui()["sidebar"]["native"].as_array().unwrap().iter().find(|n| n["provider"] == "claude").unwrap()["account"].clone();
    let latest = |who: &Value| json!({"op": "session.create", "kind": "claude", "account": who, "cwd": project, "mode": "auto", "resume_latest": true});
    assert_eq!(conn.refused(latest(&native)), "chat_running_elsewhere", "the host decides it again, now");
    assert_eq!((tabs(&window), argv(&desk.folder, "claude").len()), before, "nothing was started");

    let cards = chats(&window, 2);
    window.click(centre(&card(&cards, own("cl-before-lico"))["rect"]));
    wait_until(|| (tabs(&window), argv(&desk.folder, "claude").len()) == (before.0 + 1, before.1 + 1));
    let started = argv(&desk.folder, "claude")[before.1].clone();
    assert!(["--resume", own("cl-before-lico")].iter().all(|word| started.iter().any(|w| w == word)), "{started:?}");
    window.until(|u| u["header"].as_str().is_some_and(|h| h.contains(LABELS[0])));
    let own = each(&window.ui()["tabs"]["items"], "session").into_iter().find(|sid| *sid != here.as_str()).unwrap();
    let env = environ(conn.agent_pid(own.as_str().unwrap()));
    let home = desk.folder.join("home");
    assert_eq!(env["HOME"], home.to_str().unwrap());
    assert!(env.get("CLAUDE_CONFIG_DIR").is_none_or(|folder| *folder == home.join(".claude").to_str().unwrap()), "{:?}", env.get("CLAUDE_CONFIG_DIR"));
    assert!(!env.values().any(|value| value.contains(&work) || value.contains(&empty)), "nothing of an account reaches it");

    let new = conn.ok(latest(&json!(empty)));
    assert_eq!(new["resumed"], false);
    assert!(new["note"].as_str().unwrap().contains("2 chats of this folder exist under other accounts or homes (Native (~/.claude): 2)"), "{}", new["note"]);
}

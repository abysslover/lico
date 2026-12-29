//! Claude and Codex on another computer: their turns, questions, modes and limits as at home, in a closed folder there, and the conversation goes on after the program broke.

use super::{account_there, bench, has, mode, text, BOX};
use lico_stage::{host, new_session, wait_for, wait_until, Folder, Start};
use serde_json::{json, Value};

fn after<'a>(run: &'a Value, option: &str) -> Option<&'a str> {
    let argv = run["argv"].as_array().unwrap();
    argv.iter().position(|a| a == option).map(|at| argv[at + 1].as_str().unwrap())
}

#[test]
fn claude_works_on_another_computer_asks_there_changes_its_mode_and_goes_on_after_it_broke() {
    let folder = Folder::new();
    let bench = bench(&folder);
    let own = folder.folder("own-claude");
    std::fs::write(own.join("settings.json"), json!({"autoCompactWindow": 300_000, "cleanupPeriodDays": 3650, "model": "canary"}).to_string()).unwrap();
    let host = host(&folder, Start::default().args(bench.computers.args()).env("CLAUDE_CONFIG_DIR", &own));
    let mut conn = host.conn();
    let account = account_there(&mut conn, "claude", "GPUClaude", BOX);
    let (session, mut generation) = new_session(&mut conn, "claude", json!({"account": account, "cwd": "~/projects/experiment", "mode": "default"}));
    let now = conn.session(&session);
    assert!(now["ssh_host"] == BOX && now["cwd"] == text(&bench.project), "{now}");
    assert_eq!(conn.ok(json!({"op": "session.options"}))["recent"], json!([]), "a folder there is no recent folder of this computer");
    let input = |generation: i64, id: &str, text: &str| json!({"op": "input", "session": session, "generation": generation, "request_id": id, "text": text});
    conn.ok(input(generation, "one", "hello there"));
    has(&host.log, &session, "echo: hello there");
    let runs = bench.computers.runs(BOX, "claude");
    assert!(runs.len() == 1 && runs[0]["cwd"] == text(&bench.project) && !runs[0]["env_keys"].as_array().unwrap().contains(&json!("DISPLAY")), "{runs:?}");
    let settings: Value = serde_json::from_str(after(&runs[0], "--settings").unwrap()).unwrap();
    assert_eq!(settings, json!({"autoCompactWindow": 300_000, "cleanupPeriodDays": 3650, "disableClaudeAiConnectors": true}), "the length of a conversation the person chose goes with it, how long it is kept and what stays out of it, and nothing else of the settings here");
    let there = bench.home.join(".local/state/lico/accounts").join(&account);
    assert_eq!([&there, &there.join("home"), &there.join("claude")].map(|at| mode(at)), [0o700; 3]);

    conn.ok(input(generation, "two", "fixture"));
    let mut answered = Vec::new();
    for _ in 0..2 {
        let asked = wait_for(|| conn.session(&session)["approvals"][0]["approval_id"].as_i64().filter(|id| !answered.contains(id)));
        conn.ok(json!({"op": "approval.answer", "session": session, "generation": generation, "approval_id": asked, "answer": "allow"}));
        answered.push(asked);
    }
    wait_until(|| lico_stage::lines(&host.log, &session).iter().filter(|line| *line == "[turn completed]").count() >= 2);

    // another mode starts the program again, in the same conversation
    let received = std::fs::read_to_string(bench.computers.received(BOX, "claude")).unwrap();
    let conversation = received.lines().find_map(|line| line.strip_prefix("SESSION ")).unwrap().split(' ').next().unwrap().to_string();
    generation = conn.ok(json!({"op": "session.mode", "session": session, "generation": generation, "mode": "auto"}))["generation"].as_i64().unwrap();
    let runs = wait_for(|| Some(bench.computers.runs(BOX, "claude")).filter(|runs| runs.len() >= 2));
    assert_eq!((after(&runs[1], "--resume"), after(&runs[1], "--permission-mode")), (Some(conversation.as_str()), Some("bypassPermissions")));

    conn.ok(input(generation, "three", "crash"));
    wait_until(|| conn.session(&session)["state"] == "disconnected");
    generation = conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}))["generation"].as_i64().unwrap();
    conn.ok(input(generation, "four", "back online"));
    has(&host.log, &session, "echo: back online");
    assert_eq!(after(bench.computers.runs(BOX, "claude").last().unwrap(), "--resume"), Some(conversation.as_str()));
}

#[test]
fn codex_works_on_another_computer_in_a_folder_of_its_own_and_says_how_much_is_left() {
    let folder = Folder::new();
    let bench = bench(&folder);
    let host = host(&folder, Start::default().args(bench.computers.args()));
    let mut conn = host.conn();
    let account = account_there(&mut conn, "codex", "GPUCodex", BOX);
    let (session, generation) = new_session(&mut conn, "codex", json!({"account": account}));
    assert_eq!(conn.session(&session)["ssh_host"], BOX);
    let input = |generation: &Value, id: &str, text: &str| json!({"op": "input", "session": session, "generation": generation, "request_id": id, "text": text});
    conn.ok(input(&json!(generation), "one", "ratelimit:28:12"));
    has(&host.log, &session, "quota updated: 7d used 28%");
    let used = wait_for(|| Some(conn.session(&session)["account_usage"].clone()).filter(Value::is_object));
    assert_eq!(used["weekly_remaining_pct"], 72);
    assert_eq!(mode(&bench.home.join(".local/state/lico/workspaces").join(&session)), 0o700);
    conn.ok(input(&json!(generation), "two", "crash"));
    wait_until(|| conn.session(&session)["state"] == "disconnected");
    let again = conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}))["generation"].take();
    conn.ok(input(&again, "three", "resumed codex"));
    has(&host.log, &session, "echo: resumed codex");
}

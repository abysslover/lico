//! A host or a command of another build says so in one sentence, and the name the chats once had is gone without a trace (M10-P01).

use lico_stage::{build, host, repo, Folder, Start};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::process::Command;

#[test]
fn the_old_operation_is_unknown_and_the_new_one_is_listed_and_answered() {
    let folder = Folder::new();
    let host = host(&folder, Start::default());
    let mut conn = host.conn();
    assert_eq!(conn.refused(json!({"op": "session.past", "global": true})), "unknown_op");
    let chats = conn.ok(json!({"op": "session.chats", "global": true}));
    assert!(chats["items"] == json!([]) && chats["total"] == 0, "{chats}");
    let hello = conn.ok(json!({"op": "hello"}));
    let has = |name: &str| hello["ops"].as_array().unwrap().iter().any(|op| op == name);
    assert!(has("session.chats") && !has("session.past"), "{hello}");
    let can = String::from_utf8(host.cli(&["capabilities"]).stdout).unwrap();
    assert!(can.contains("session.chats") && can.contains("/v1/sessions/chats") && !can.replace("pasted", "").contains("past"), "{can}");
}

#[test]
fn the_old_command_is_gone_and_the_new_one_lists_chats() {
    let folder = Folder::new();
    let host = host(&folder, Start::default());
    let gone = host.cli(&["session", "past", "--global"]);
    assert!(!gone.status.success() && String::from_utf8_lossy(&[gone.stdout, gone.stderr].concat()).to_lowercase().contains("usage"));
    let answer = |args: &[&str]| {
        let done = host.cli(args);
        assert!(done.status.success(), "{done:?}");
        serde_json::from_slice::<Value>(&done.stdout).unwrap()
    };
    assert_eq!(answer(&["chat", "list", "--global"])["total"], 0);
    assert_eq!(answer(&["chat"])["scope"], "global");
}

#[test]
fn a_command_explains_a_host_of_another_build_in_one_sentence() {
    let folder = Folder::new();
    let socket = folder.join("old.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    // it answers `status` with its build and everything else with `unknown_op`
    let old = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut out = stream.try_clone().unwrap();
        let mut seen = Vec::new();
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            let request: Value = serde_json::from_str(&line).unwrap();
            let reply = match request["op"].as_str().unwrap() {
                "status" => json!({"v": 1, "ok": 1, "build": "oldbuild0123456789", "sessions": []}),
                _ => json!({"v": 1, "ok": 0, "error": "unknown_op", "id": request["id"]}),
            };
            seen.push(request["op"].as_str().unwrap().to_string());
            writeln!(out, "{reply}").unwrap();
        }
        seen
    });
    let done = lico_stage::proc::run(Command::new(build().join("lico")).arg("--socket").arg(&socket).args(["chat", "list", "--global"]).stdin(std::process::Stdio::null()), lico_stage::COMMAND);
    assert!(old.join().unwrap().contains(&"session.chats".to_string()));
    assert_eq!(done.status.code(), Some(2), "{done:?}");
    let said = String::from_utf8(done.stderr).unwrap();
    assert_eq!(said.trim().lines().count(), 1, "{said}");
    assert!(["session.chats", "oldbuild0123456789", "lico host stop"].iter().all(|part| said.contains(part)), "{said}");
    assert_eq!(serde_json::from_slice::<Value>(&done.stdout).unwrap()["error"], "unknown_op");
}

/// What the chats were called before. Prose (`past the end`, `in the past`) and `paste` are no names.
const RETIRED: [&str; 45] = [
    "session.past", "sessions/past", "/v1/past", "session past", "lico past", "session_past", "scan_ssh_past", "sidebar_past", "PastItem", "PastEntry", "PastSidebar", "PastResume", "SidebarPast",
    "past_tab_rect", "past_total", "past_page", "past_entries", "past_loading", "past_error", "past_load_count", "past_start_fetch", "past_sync", "past_step", "past_activate", "draw_past",
    "insert_past", "on_past_async", "parse_past", "calc_past", "past_target", "[Past]", "[ Past ]", "[ Past]", "[Past ]", "\"Past\"", "Past /", "ui.sidebar.past", "\"tab\"] == \"past\"",
    "past::", "test_past_", "past/mod", "past/seed", "mod past;", "mod past {", "sidebar.past",
];

fn is_retired(line: &str) -> bool {
    // `Past tab`, `in Past` and `.past` count as whole words
    let word = |text: &str| line.match_indices(text).any(|(at, _)| !line[at + text.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'));
    RETIRED.iter().any(|name| line.contains(name)) || word("Past tab") || word("in Past") || word(".past")
}

#[test]
fn no_retired_name_is_left_in_the_source_the_tests_or_the_living_documents() {
    assert!(is_retired("let x = view.past;") && !is_retired("it read past the end") && !is_retired("self.pasted"));
    let roots = ["src", "components", "tests", "README.md", "CONTRIBUTING.md", "doc/manual_end_to_end.md", "doc/design", "doc/README.md"];
    let listed = Command::new("git").args(["ls-files", "-z", "--"]).args(roots).current_dir(repo()).output().unwrap();
    let names = String::from_utf8(listed.stdout).unwrap();
    // this file names the words it looks for, and two tests say that the old operation is refused
    let meant = ["tests/stage/tests/all/host/other_build.rs", "tests/stage/tests/all/talks/chats/chats_end_to_end.rs"];
    let text = |name: &&str| [".rs", ".py", ".md", ".toml", ".json", ".sh"].iter().any(|end| name.ends_with(end)) && !meant.contains(name);
    let mut looked = 0;
    let mut left = Vec::new();
    for name in names.split('\0').filter(text) {
        let Ok(data) = std::fs::read(repo().join(name)) else { continue };
        looked += 1;
        let data = String::from_utf8_lossy(&data);
        left.extend(data.lines().zip(1..).filter(|(line, _)| is_retired(line)).map(|(line, number)| format!("{name}:{number}: {}", line.trim())));
    }
    assert!(looked > 300, "only {looked} files were found");
    assert!(left.is_empty(), "{}", left.join("\n"));
}

//! `lico project …` and `lico board …` (M27-P01): the command builds what the socket takes, the HTTP door takes none of it, no command answers a card,
//! a purge is asked for at a terminal only, and what was written
//! outlives the host. The rules inside the board have their own tests beside it.

use super::{alone, ended};
use lico_stage::flows::project;
use lico_stage::{host, http, Folder, Host, Start};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

/// The command against a host, in the folder `at`.
pub fn command(host: &Host, at: &Path, args: &[&str]) -> Command {
    let mut command = alone(&["--socket", host.socket.to_str().unwrap()]);
    command.args(args).current_dir(at);
    command
}

#[track_caller]
pub fn ran(host: &Host, at: &Path, args: &[&str]) -> (i32, String, String) {
    ended(&mut command(host, at, args))
}

/// What a command that is taken printed.
#[track_caller]
pub fn ok(host: &Host, at: &Path, args: &[&str]) -> Value {
    let (end, printed, said) = ran(host, at, args);
    assert_eq!(end, 0, "{args:?}: {printed}{said}");
    serde_json::from_str(&printed).unwrap()
}

/// The word a command is refused with by the host.
#[track_caller]
pub fn refused(host: &Host, at: &Path, args: &[&str]) -> String {
    let (end, printed, said) = ran(host, at, args);
    assert_eq!(end, 2, "{args:?}: {printed}{said}");
    serde_json::from_str::<Value>(&printed).unwrap()["error"].as_str().unwrap().into()
}

/// A host whose HTTP door is open, and the token of it.
pub fn with_a_door(folder: &Folder) -> (Host, String) {
    with_a_door_and(folder, Start { retain: 1000, ..Start::default() })
}

#[track_caller]
pub fn with_a_door_and(folder: &Folder, start: Start) -> (Host, String) {
    let token = folder.join("http.token");
    let host = host(folder, start.args(["--http-port", "auto", "--http-token-file"]).arg(&token));
    let token = std::fs::read_to_string(token).unwrap().trim().to_string();
    (host, token)
}

/// Each of the requests is one the host lists as taken over the socket alone, and its HTTP door refuses it.
#[track_caller]
pub fn only_over_the_socket(host: &Host, token: &str, requests: impl IntoIterator<Item = Value>) {
    let takes = host.conn().ok(json!({"op": "capabilities"}));
    let has = |list: &str, op: &str| takes[list].as_array().unwrap().iter().any(|o| o == op);
    for request in requests {
        let op = request["op"].as_str().unwrap().to_string();
        assert!(has("ops", &op) && has("socket_only_ops", &op), "{op}");
        let (status, answer) = http::api(host.http_port.unwrap(), token, "POST", "/v1", Some(request));
        assert!(status == 400 && answer["ok"] != 1 && answer["error"] == "bad_request", "{op}: {status} {answer}");
    }
}

fn names_in(at: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(at).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

fn hits(found: &Value) -> usize {
    found["hits"].as_array().unwrap().len()
}

#[test]
fn a_card_and_a_note_are_made_read_and_searched_and_a_change_of_an_older_version_is_refused() {
    let folder = Folder::new();
    let (host, _) = with_a_door(&folder);
    let work = project(folder.path(), "repo");
    std::fs::create_dir(work.join("src")).unwrap();
    let before = names_in(&work);

    let shown = ok(&host, &work.join("src"), &["project", "show"]);
    assert!(shown["ok"] == 1 && shown["dir"] == json!(work.canonicalize().unwrap()) && shown["dir_missing"] == false, "the root of the repository is the project: {shown}");
    let id = shown["project"].as_str().unwrap();
    assert_eq!(ok(&host, &work, &["project", "show"])["project"], id);

    let made = ok(&host, &work, &["board", "card", "put", "Deploy the staging build?", "--body", "결정을 기다립니다", "--options", r#"["yes","no"]"#, "--asker", "s1"]);
    assert!(made["card"] == 1 && made["ver"] == 1 && made["state"] == "open" && made["options"] == json!(["yes", "no"]), "{made}");
    let changed = ok(&host, &work, &["board", "card", "put", "Deploy the staging build now?", "--body", "결정을 기다립니다", "--card", "1", "--ver", "1"]);
    assert_eq!(changed["ver"], 2);
    assert_eq!(refused(&host, &work, &["board", "card", "put", "late", "--card", "1", "--ver", "1"]), "stale");
    assert_eq!(ok(&host, &work, &["board", "card", "1"])["title"], "Deploy the staging build now?");

    let first = ok(&host, &work, &["board", "search", "staging"])["hits"][0].take();
    assert!(first["kind"] == "card" && first["reference"] == "1", "{first}");
    assert_eq!(hits(&ok(&host, &work, &["board", "search", "결정"])), 1, "a Korean word with an ending joined to it");

    assert_eq!(ok(&host, &work, &["board", "note", "put", "plan", "first"])["ver"], 1);
    assert_eq!(ok(&host, folder.path(), &["board", "note", "plan", "--project", id])["text"], "first", "the project is named and not taken from the folder");
    assert_eq!(ok(&host, &work, &["board", "check"])["result"], json!(["ok"]));
    let counts = ok(&host, &work, &["board", "show"]);
    assert!(counts["cards"] == 1 && counts["open"] == 1 && counts["answers"] == 0 && counts["notes"] == 1, "{counts}");
    assert_eq!(names_in(&work), before, "something of the board was written into the folder of the project");
}

#[test]
fn no_command_answers_a_card_and_an_end_of_1_is_a_wrong_command_and_of_2_a_refusal() {
    let folder = Folder::new();
    let (host, _) = with_a_door(&folder);
    let work = project(folder.path(), "repo");
    ok(&host, &work, &["board", "card", "put", "Which?"]);
    let wrong = [
        &["board", "answer", "1", "A"][..], &["board", "decide", "1"], &["board", "card", "answer", "1"], &["board"], &["board", "cards", "--limit", "x"], &["project", "move", "x"], &["project"],
    ];
    for args in wrong {
        let (end, printed, said) = ran(&host, &work, args);
        assert!(end == 1 && printed.is_empty() && said.contains("board") && said.contains("project"), "{args:?}: {end} {printed}{said}");
    }
    assert_eq!(refused(&host, &work, &["board", "card", "9"]), "unknown_project_or_card");
    assert_eq!(ok(&host, &work, &["board", "show"])["answers"], 0);
    let takes = host.conn().ok(json!({"op": "capabilities"}));
    let answers: Vec<&str> = takes["ops"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|op| op.starts_with("board.") || op.starts_with("project.")).collect();
    assert!(!answers.is_empty() && !answers.iter().any(|op| op.contains("answer") || op.contains("decide")), "{answers:?}");
}

#[test]
fn the_http_door_takes_nothing_of_the_board_and_the_socket_takes_all_of_it() {
    let folder = Folder::new();
    let (host, token) = with_a_door(&folder);
    let work = project(folder.path(), "repo");
    let id = ok(&host, &work, &["project", "show"])["project"].take();
    let requests = [
        json!({"op": "project.show", "dir": work}),
        json!({"op": "project.move", "project": id, "dir": work}),
        json!({"op": "board.show", "project": id}),
        json!({"op": "board.cards", "project": id}),
        json!({"op": "board.card.get", "project": id, "card": 1}),
        json!({"op": "board.card.put", "project": id, "title": "t"}),
        json!({"op": "board.card.withdraw", "project": id, "card": 1, "ver": 1}),
        json!({"op": "board.note.get", "project": id, "key": "k"}),
        json!({"op": "board.note.put", "project": id, "key": "k", "text": "t"}),
        json!({"op": "board.search", "project": id, "query": "t"}),
        json!({"op": "board.check", "project": id}),
        json!({"op": "board.aside", "project": id, "confirm": id}),
        json!({"op": "board.purge", "project": id, "confirm": id}),
    ];
    only_over_the_socket(&host, &token, requests);
    assert_eq!(ok(&host, &work, &["board", "show"])["cards"], 0);
}

#[test]
fn a_board_is_not_thrown_away_by_a_script_and_its_name_is_said_twice() {
    let folder = Folder::new();
    let (host, _) = with_a_door(&folder);
    let work = project(folder.path(), "repo");
    let shown = ok(&host, &work, &["project", "show"]);
    let id = shown["project"].as_str().unwrap();
    ok(&host, &work, &["board", "card", "put", "kept"]);
    for verb in ["purge", "aside"] {
        let (end, printed, said) = ran(&host, &work, &["board", verb, "--project", id]);
        assert!(end == 1 && printed.is_empty() && said.contains("terminal"), "{verb}: {end} {printed}{said}");
    }
    assert_eq!(ok(&host, &work, &["board", "show"])["cards"], 1);
    let mut conn = host.conn();
    conn.refused(json!({"op": "board.purge", "project": id, "confirm": "ba9876543210"}));
    assert_eq!(ok(&host, &work, &["board", "show"])["cards"], 1);
    assert_eq!(conn.ok(json!({"op": "board.purge", "project": id, "confirm": id}))["purged"], true);
    assert_eq!(refused(&host, &work, &["board", "show", "--project", id]), "unknown_project_or_card");
}

#[test]
fn a_board_outlives_a_host_that_is_killed_and_goes_with_its_project_to_another_folder() {
    let folder = Folder::new();
    let work = project(folder.path(), "repo");
    let (mut first, _) = with_a_door(&folder);
    let shown = ok(&first, &work, &["project", "show"]);
    let id = shown["project"].as_str().unwrap();
    for n in 0..25 {
        ok(&first, &work, &["board", "card", "put", &format!("card number {n}")]);
    }
    ok(&first, &work, &["board", "note", "put", "plan", "kept"]);
    first.stop();

    let (host, _) = with_a_door(&folder);
    assert_eq!(ok(&host, &work, &["board", "check"])["result"], json!(["ok"]));
    let counts = ok(&host, &work, &["board", "show"]);
    assert!(counts["cards"] == 25 && counts["events"] == 25, "every card that was taken is there with its event: {counts}");
    assert_eq!(hits(&ok(&host, &work, &["board", "search", "number", "--limit", "100"])), 25);

    let moved = work.with_file_name("renamed");
    std::fs::rename(&work, &moved).unwrap();
    let same = ok(&host, &moved, &["project", "move", id, moved.to_str().unwrap()]);
    assert!(same["project"] == id && same["from"] == shown["dir"] && same["already"] == false, "{same}");
    assert_eq!(ok(&host, &moved, &["project", "show"])["former"], json!([shown["dir"]]));
    assert_eq!(ok(&host, &moved, &["board", "show"])["cards"], 25);
    let other = project(folder.path(), "other");
    ok(&host, &other, &["project", "show"]);
    assert_eq!(refused(&host, &moved, &["project", "move", id, other.to_str().unwrap()]), "project_exists");
    assert_eq!(ok(&host, &moved, &["project", "show"])["project"], id);
}

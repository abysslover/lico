//! What agy asks before it does something: put to the person in the mode `default`, answered by the host in `auto`, and never wider than the one request.

use lico_stage::agy::{agy_host, answers, disconnected, idle, say};
use lico_stage::proc::signal;
use lico_stage::{lines, new_session, texts_of, wait_for, wait_until, Conn, Folder};
use serde_json::{json, Value};
use std::time::Duration;

fn waiting(conn: &mut Conn, session: &str) -> Vec<Value> {
    conn.session(session)["approvals"].as_array().cloned().unwrap_or_default()
}

/// The number of the request that waits for the person.
fn asked(conn: &mut Conn, session: &str) -> i64 {
    let first = wait_for(|| waiting(conn, session).into_iter().next());
    assert_eq!(first["prompt"], "run: ls -la");
    first["approval_id"].as_i64().unwrap()
}

fn answer(conn: &mut Conn, session: &str, generation: i64, number: i64, what: &str) -> Value {
    conn.call(json!({"op": "approval.answer", "session": session, "generation": generation, "approval_id": number, "answer": what}))
}

/// A view that is told what happens in a session.
fn watcher(host: &lico_stage::Host, session: &str) -> Conn {
    let mut view = host.conn();
    view.ok(json!({"op": "subscribe", "session": session, "after": -1, "snapshot": true}));
    view
}

/// How many approvals the view was told of; what is on its way is waited for.
fn told(view: &mut Conn) -> usize {
    view.patience(Duration::from_millis(500));
    std::iter::from_fn(|| view.try_read().ok()).filter(|m| m["ev"] == "approval").count()
}

#[test]
fn in_default_the_person_is_asked_and_the_answer_is_the_one_shot_option_of_that_one_request() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work"), "mode": "default"}));
    let mut view = watcher(&host, &sid);
    say(&mut conn, &sid, generation, "fx", "fixture");
    let number = asked(&mut conn, &sid);
    // one that is made up or comes too late reaches the program as little as none
    assert_eq!(answer(&mut conn, &sid, generation, number + 50, "allow")["error"], "unknown_approval");
    assert_eq!(answer(&mut conn, &sid, generation + 1, number, "allow")["error"], "stale_generation");
    assert_eq!(answers(&folder), [Value::Null; 0], "nothing is answered before the person does");
    let done = answer(&mut conn, &sid, generation, number, "allow");
    assert!(done["ok"] == 1 && done["state"] == "answered", "{done}");
    assert!(waiting(&mut conn, &sid).is_empty(), "it is gone with its answer and not with its turn");
    assert_eq!(answer(&mut conn, &sid, generation, number, "allow")["error"], "unknown_approval");
    let all = texts_of(&host.log, &sid, "[turn completed]");
    assert!(all.iter().any(|l| l == "Done: a.txt and b.txt."), "{all:?}");
    let outcome = |option: &str| json!({"outcome": "selected", "optionId": option});
    let given = answers(&folder);
    assert!(given.len() == 1 && given[0]["id"] == 100 && given[0]["result"]["outcome"] == outcome("allow"), "never an option that allows for ever: {given:?}");
    idle(&mut conn, &sid);
    assert!(waiting(&mut conn, &sid).is_empty());

    say(&mut conn, &sid, generation, "fx2", "fixture");
    let second = asked(&mut conn, &sid);
    assert!(second > number);
    assert_eq!(answer(&mut conn, &sid, generation, second, "deny")["ok"], 1);
    texts_of(&host.log, &sid, "The command was not run.");
    idle(&mut conn, &sid);
    assert_eq!(lines(&host.log, &sid).iter().filter(|l| *l == "The command was not run.").count(), 1);
    assert_eq!(answers(&folder).last().unwrap()["result"]["outcome"], outcome("reject"));
    assert_eq!(told(&mut view), 2, "the views were told of both");
}

#[test]
fn in_auto_the_host_says_yes_once_and_writes_it_down_and_a_switch_to_default_makes_it_ask() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work"), "mode": "auto"}));
    let mut view = watcher(&host, &sid);
    say(&mut conn, &sid, generation, "fx", "fixture");
    let all = texts_of(&host.log, &sid, "[turn completed]");
    let place = |line: &str| all.iter().position(|l| l == line).unwrap_or_else(|| panic!("no {line:?} in {all:?}"));
    assert!(place("[auto-allowed] run: ls -la") < place("Done: a.txt and b.txt."), "{all:?}");
    let given = answers(&folder);
    assert!(given.len() == 1 && given[0]["result"]["outcome"] == json!({"outcome": "selected", "optionId": "allow"}), "{given:?}");
    idle(&mut conn, &sid);
    assert!(waiting(&mut conn, &sid).is_empty() && told(&mut view) == 0, "nobody was asked");

    let switched = conn.ok(json!({"op": "session.mode", "session": sid, "generation": generation, "mode": "default"}));
    assert!(switched["mode"] == "default" && switched["generation"] == generation, "the program is not started again: {switched}");
    say(&mut conn, &sid, generation, "fx2", "fixture");
    let number = asked(&mut conn, &sid);
    assert_eq!(conn.refused(json!({"op": "session.mode", "session": sid, "generation": generation, "mode": "auto"})), "busy");
    assert_eq!(answer(&mut conn, &sid, generation, number, "allow")["ok"], 1);
    wait_until(|| lines(&host.log, &sid).iter().filter(|l| *l == "[turn completed]").count() == 2);
    assert_eq!(lines(&host.log, &sid).iter().filter(|l| *l == "[auto-allowed] run: ls -la").count(), 1);
}

#[test]
fn a_request_is_one_approval_however_often_it_comes_and_goes_with_its_turn_and_with_its_program() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work"), "mode": "default"}));
    let mut view = watcher(&host, &sid);
    say(&mut conn, &sid, generation, "bad", "hostile"); // 20 requests of one id, one with a boolean as its id, the read of a file, 300 tool calls, and the turn ends at once
    texts_of(&host.log, &sid, "[turn completed]");
    idle(&mut conn, &sid);
    assert_eq!(told(&mut view), 1);
    assert!(waiting(&mut conn, &sid).is_empty(), "the turn left it unanswered: it is over");
    assert_eq!(answer(&mut conn, &sid, generation, 1, "allow")["error"], "unknown_approval");
    let given = answers(&folder);
    assert!(given.len() == 1 && given[0]["id"] == 7 && given[0]["error"]["code"] == -32601, "only the read of a file was answered, and refused: {given:?}");

    say(&mut conn, &sid, generation, "fx", "fixture");
    let number = asked(&mut conn, &sid);
    signal(conn.agent_pid(&sid), libc::SIGKILL);
    disconnected(&mut conn, &sid);
    assert!(waiting(&mut conn, &sid).is_empty());
    assert!(answer(&mut conn, &sid, generation, number, "allow")["error"].is_string());
}

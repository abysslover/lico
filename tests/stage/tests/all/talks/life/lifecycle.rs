//! Closing a session ends its program and keeps the session, deleting it removes it, each while a turn runs; neither touches the folder the person chose.

use lico_stage::flows::says;
use lico_stage::{claude_args, host, lines, new_session, protocol, registered, wait_until, Conn, Folder, Host, Start};
use serde_json::json;
use std::path::{Path, PathBuf};

use crate::talks::common::{known, listed, place};

fn claude_host(folder: &Folder) -> Host {
    host(folder, Start::default().args(claude_args(folder)))
}

struct Working {
    project: PathBuf,
    session: String,
    generation: i64,
    pid: i32,
}

/// A session in a folder of its own, with a file of the person in it, in the middle of a turn.
fn working(folder: &Folder, conn: &mut Conn) -> Working {
    let project = place(folder, "project");
    std::fs::write(project.join("sentinel.txt"), "mine").unwrap();
    let (session, generation) = new_session(conn, "claude", json!({"cwd": project}));
    says(conn, &session, generation, "slow:80"); // eight seconds
    wait_until(|| conn.session(&session)["activity"] == "working");
    Working { pid: conn.agent_pid(&session), project, session, generation }
}

fn gone(pid: i32) {
    wait_until(|| !Path::new(&format!("/proc/{pid}")).exists());
}

fn untouched(project: &Path) {
    assert_eq!(std::fs::read_to_string(project.join("sentinel.txt")).unwrap(), "mine");
}

#[test]
fn closing_a_session_in_the_middle_of_a_turn_ends_its_program_keeps_the_session_and_it_can_be_resumed() {
    let folder = Folder::new();
    let run = claude_host(&folder);
    let mut conn = run.conn();
    let Working { project, session, generation, pid } = working(&folder, &mut conn);
    let (other, _) = new_session(&mut conn, "claude", json!({}));
    let close = json!({"op": "session.close", "session": session, "generation": generation});
    assert_eq!(conn.refused(json!({"op": "session.close", "session": session, "generation": generation + 1})), "stale_generation");
    assert_eq!(conn.session(&session)["state"], "running");
    known(&folder, &session); // (before its program has told the number of the conversation a close is refused: the next test)
    let closed = run.cli(&["session", "close", &session]);
    assert!(closed.status.success(), "{closed:?}");
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&closed.stdout).unwrap()["generation"], generation);
    gone(pid);
    let entry = conn.session(&session);
    assert_eq!(json!([entry["state"], entry["generation"], entry["cwd"], entry.get("activity")]), json!(["disconnected", generation, project, null]));
    assert_eq!(lines(&run.log, &session).last().unwrap(), "[session closed]");
    untouched(&project);
    assert_eq!(registered(&folder, &session).unwrap()["generation"], generation);
    conn.ok(close); // closing it again changes nothing
    assert_eq!(conn.session(&other)["state"], "running");
    assert_eq!(conn.refused(json!({"op": "session.close", "session": "s0000000000000000", "generation": 1})), "unknown_session");
    let resumed = conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
    assert_eq!(resumed["generation"], generation + 1);
    assert_eq!(conn.session(&session)["state"], "running");
}

#[test]
fn a_session_with_no_conversation_yet_is_not_closed_which_is_said_in_a_word_of_its_own_and_it_closes_after_its_first_turn() {
    let folder = Folder::new();
    let run = claude_host(&folder);
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "claude", json!({}));
    let close = json!({"op": "session.close", "session": session, "generation": generation});
    let refused = conn.call(close.clone());
    assert_eq!(json!([refused["ok"], refused["error"]]), json!([0, "no_conversation_yet"]));
    assert_eq!(protocol::refusal(&refused), [""; 0]);
    assert_eq!(conn.session(&session)["state"], "running");
    let said = run.cli(&["session", "close", &session]);
    let words = [said.stdout, said.stderr].concat();
    assert!(!said.status.success() && String::from_utf8_lossy(&words).contains("no_conversation_yet"), "{}", String::from_utf8_lossy(&words));
    says(&mut conn, &session, generation, "hi");
    known(&folder, &session);
    conn.ok(close);
}

#[test]
fn deleting_a_session_in_the_middle_of_a_turn_ends_its_program_removes_its_record_and_leaves_the_folder_of_the_person_alone() {
    let folder = Folder::new();
    let run = claude_host(&folder);
    let mut conn = run.conn();
    let Working { project, session, generation, pid } = working(&folder, &mut conn);
    let (other, _) = new_session(&mut conn, "claude", json!({}));
    let done = run.cli(&["session", "delete", &session]);
    assert!(done.status.success(), "{done:?}");
    gone(pid);
    assert!(!listed(&mut conn).contains(&session) && registered(&folder, &session).is_none());
    assert!(lines(&run.log, &session).is_empty());
    untouched(&project);
    assert_eq!(conn.session(&other)["state"], "running");
    assert_eq!(conn.refused(json!({"op": "session.purge", "session": session, "generation": generation})), "unknown_session");
}

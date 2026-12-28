//! What the person says reaches Claude once, whatever becomes of the answer to it, and an answer to a question reaches only the question it was given to.

use lico_stage::{argv, claude_args, host, lines, new_session, received, said_by_the_person, texts_of, wait_for, wait_until, Folder, Start};
use serde_json::json;
use std::time::Duration;

use super::{claude_adapter::answers, with_lost_replies};
use crate::talks::common::{after, answer, asked, became, input};

#[test]
fn each_input_reaches_claude_once_and_an_answer_only_the_request_it_was_given_to_also_after_the_program_was_lost() {
    let folder = Folder::new();
    let run = host(&folder, Start::default().args(claude_args(&folder)));
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    with_lost_replies(&run, &session, generation, 30);
    let count = |all: &[String], what: String| all.iter().filter(|one| **one == what).count();
    wait_until(|| (0..30).all(|k| count(&lines(&run.log, &session), format!("echo: t{k}")) > 0));
    std::thread::sleep(Duration::from_millis(500)); // one that is said a second time would come now
    let (heard, record) = (said_by_the_person(&folder), lines(&run.log, &session));
    for k in 0..30 {
        assert_eq!((count(&heard, format!("t{k}")), count(&record, format!("echo: t{k}"))), (1, 1), "t{k}");
    }
    wait_until(|| became(&mut conn, &session, "x-29") == "observed");

    conn.ok(input(&session, generation, "fx", "fixture"));
    let number = asked(&mut conn, &session)[0]["approval_id"].clone();
    let other = json!(number.as_i64().unwrap() + 50);
    assert_eq!(conn.refused(answer(&session, generation, &other, "allow")), "unknown_approval");
    assert_eq!(conn.refused(answer(&session, generation + 1, &number, "allow")), "stale_generation");
    assert_eq!(answers(&folder).len(), 0);
    conn.ok(answer(&session, generation, &number, "deny"));
    assert_eq!(conn.refused(answer(&session, generation, &number, "allow")), "unknown_approval", "it was answered");
    let given = wait_for(|| Some(answers(&folder)).filter(|all| !all.is_empty()));
    assert_eq!(given.len(), 1, "{given:?}");
    assert_eq!((&given[0]["request_id"], &given[0]["response"]["behavior"]), (&json!("req-7"), &json!("deny")));
    let second = asked(&mut conn, &session)[0]["approval_id"].clone();
    conn.ok(answer(&session, generation, &second, "allow"));
    texts_of(&run.log, &session, "[turn completed]");

    // a program that is lost is not one that waits
    let file = std::fs::read_to_string(received(&folder, "claude")).unwrap();
    let talk = file.lines().find_map(|line| line.strip_prefix("SESSION ")).unwrap();
    conn.ok(input(&session, generation, "boom", "crash"));
    wait_until(|| conn.session(&session)["state"] == "disconnected");
    assert_eq!(conn.refused(input(&session, generation, "after", "x")), "session_disconnected");
    assert_eq!(conn.refused(json!({"op": "settings.set", "claude_chrome": "yes"})), "bad_request");
    conn.ok(json!({"op": "settings.set", "claude_chrome": true}));
    let resumed = conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
    assert_eq!(resumed["generation"], generation + 1);
    let starts = wait_for(|| Some(argv(&folder, "claude")).filter(|all| all.len() == 2));
    let has = |n: usize, option: &str| starts[n].iter().any(|arg| arg == option);
    assert!(!has(0, "--chrome") && has(1, "--chrome"), "only after the person said so: {starts:?}");
    assert_eq!((has(0, "--resume"), after(&starts[1], "--resume")), (false, Some(talk)), "the same conversation: {starts:?}");
    assert_eq!(conn.refused(input(&session, generation, "old", "x")), "stale_generation");
    assert_eq!(count(&said_by_the_person(&folder), "crash".into()), 1);
}

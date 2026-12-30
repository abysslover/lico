//! What the host says of a session in its status, and the tab of a session that is opened again.

use super::test_support::{add, scratch, shared};
use super::*;
use crate::hooks::{with_parts, Part};

const ID: &str = "s00000000000000b1";

fn entry(shared: &Shared, parts: Vec<Arc<dyn Part>>) -> Value {
    with_parts(parts, || Value::Object(session_one(shared, ID).unwrap()))
}

#[test]
fn a_session_of_no_program_says_its_place_in_the_record_and_nothing_of_a_program() {
    let dir = scratch("plain");
    let shared = shared(&dir);
    let session = add(&shared, ID, 3, 100);
    let said = entry(&shared, Vec::new());
    assert_eq!((said["session"].clone(), said["generation"].clone(), said["seq"].clone(), said["oldest"].clone(), said["state"].clone()), (json!(ID), json!(1), json!(2), json!(0), json!("running")));
    assert_eq!((said["producing"].clone(), said["subscribers"].clone(), said["bytes_total"].clone()), (json!(false), json!(0), json!(18)));
    for absent in ["provider", "mode", "tab_closed", "activity", "finished_seq", "model", "account", "account_issue", "stalled"] {
        assert!(said.get(absent).is_none(), "`{absent}` is said of a session that has none: {said}");
    }
    session.lock().unwrap().mark_finished();
    assert_eq!(entry(&shared, Vec::new())["finished_seq"], json!(2));
    session.lock().unwrap().finished_seq = 0;
    assert_eq!(entry(&shared, Vec::new())["finished_seq"], json!(0), "the first line is a line a turn can end on");
    assert_eq!(with_parts(Vec::new(), || session_one(&shared, "s0000000000000000")).unwrap_err(), "unknown_session");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_session_of_a_program_says_its_program_and_whether_it_works_only_while_it_runs() {
    let dir = scratch("program");
    let shared = shared(&dir);
    let session = add(&shared, ID, 3, 100);
    session.lock().unwrap().provider = "claude";
    let said = entry(&shared, Vec::new());
    assert_eq!((said["provider"].clone(), said["mode"].clone(), said["activity"].clone()), (json!("claude"), json!("auto"), json!("idle")));
    assert!(said.get("tab_closed").is_none() && said.get("stalled").is_none() && said.get("busy_since").is_none());
    assert!(said.get("background").is_none(), "no background task: nothing is said of them");
    session.lock().unwrap().background = 2;
    let said = entry(&shared, Vec::new());
    assert_eq!((said["activity"].clone(), said["background"].clone()), (json!("idle"), json!(2)), "an idle session with two tasks in the background");
    assert_eq!(said["waiting"], true, "it goes on by itself when they end");
    session.lock().unwrap().set_busy(true);
    assert!(entry(&shared, Vec::new()).get("waiting").is_none(), "it works, and has two more beside it");
    session.lock().unwrap().resting = true;
    let said = entry(&shared, Vec::new());
    assert_eq!((said["activity"].clone(), said["waiting"].clone(), said["stalled"].clone()), (json!("working"), json!(true), json!(false)), "the turn is open and the agent only waits");
    session.lock().unwrap().set_busy(false);
    assert!(!session.lock().unwrap().resting, "over with the turn");
    session.lock().unwrap().tab_closed = true;
    assert_eq!(entry(&shared, Vec::new())["tab_closed"], json!(true));
    session.lock().unwrap().set_state(State::Disconnected);
    let said = entry(&shared, Vec::new());
    assert_eq!((said["state"].clone(), said["provider"].clone()), (json!("disconnected"), json!("claude")));
    assert!(said.get("activity").is_none(), "a program that is gone neither works nor idles");
    assert_eq!((said.get("background"), session.lock().unwrap().background), (None, 0), "its background tasks ended with it");
    let _ = std::fs::remove_dir_all(&dir);
}

struct Asks;

impl Part for Asks {
    fn waits(&self, _: &Session) -> bool {
        true
    }
}

#[test]
fn a_turn_that_says_nothing_for_long_is_stalled_unless_it_waits_for_a_person() {
    let dir = scratch("stalled");
    let shared = shared(&dir);
    let session = add(&shared, ID, 3, 100);
    {
        let mut s = session.lock().unwrap();
        s.provider = "codex";
        s.set_busy(true);
    }
    let said = entry(&shared, Vec::new());
    assert_eq!((said["activity"].clone(), said["stalled"].clone()), (json!("working"), json!(false)), "a turn that just spoke");
    let (since, heard) = {
        let s = session.lock().unwrap();
        (s.busy_since, s.last_event_at)
    };
    assert_eq!((said["busy_since"].clone(), said["last_event_at"].clone()), (json!(since), json!(heard)));
    session.lock().unwrap().last_event_at = crate::session::now_secs() - 3600;
    assert_eq!(entry(&shared, Vec::new())["stalled"], json!(true), "an hour of silence in an open turn");
    assert_eq!(entry(&shared, vec![Arc::new(Asks)])["stalled"], json!(false), "a turn that waits for the answer of a person is not a hang");
    session.lock().unwrap().last_event_at = crate::session::now_secs();
    assert_eq!(entry(&shared, vec![Arc::new(Asks)])["stalled"], json!(false));
    let _ = std::fs::remove_dir_all(&dir);
}

fn order(shared: &Shared) -> Vec<String> {
    shared.sessions.read().unwrap().iter().map(|s| s.lock().unwrap().id.clone()).collect()
}

#[test]
fn a_tab_opened_again_stands_last_and_a_tab_that_is_open_stays_where_it_is() {
    let dir = scratch("tab");
    let shared = shared(&dir);
    let (first, second, _third) = (add(&shared, "s1", 0, 100), add(&shared, "s2", 0, 100), add(&shared, "s3", 0, 100));
    open_tab(&shared, &first);
    assert_eq!(order(&shared), ["s1", "s2", "s3"], "an open tab is not moved");
    second.lock().unwrap().tab_closed = true;
    open_tab(&shared, &second);
    assert_eq!(order(&shared), ["s1", "s3", "s2"]);
    assert!(!second.lock().unwrap().tab_closed, "and it is open");
    open_tab(&shared, &second);
    open_tab(&shared, &first);
    assert_eq!(order(&shared), ["s1", "s3", "s2"], "opening it once more moves nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

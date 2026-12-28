//! A window that is killed, hidden, or left alone.

use lico_stage::{host, proc::ended, records, wait_until, wait_upto, Desk, Folder, Host, Start, Window};
use serde_json::{json, Value};
use std::time::Duration;

fn resources(host: &Host) -> Value {
    host.conn().ok(json!({"op": "resources"}))
}

fn seq(host: &Host, session: &str) -> i64 {
    host.conn().session(session)["seq"].as_i64().unwrap_or(-1)
}

fn shows(window: &Window, session: &str) {
    window.send(&format!("show {session}"));
    window.expect("state", Some("subscribed"));
}

#[test]
fn a_window_that_is_killed_leaves_the_agent_at_work_and_the_next_one_goes_on_without_a_gap() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 1, producing: 1, ..Start::default() });
    let session = &host.sessions[0];
    let desk = Desk::beside(&host);
    let agent = host.conn().agent_pid(session);
    let first = desk.candidate(&[]);
    shows(&first, session);
    wait_until(|| {
        let r = resources(&host);
        r["views"] == 1 && r["subscribers"] == 1 && first.status()["view_resident"] == true
    });
    let before = seq(&host, session);
    first.kill();
    // the view of the dead window is gone, and the output went on without any window
    wait_until(|| resources(&host)["views"] == 0 && seq(&host, session) - before >= 420);
    let alone = resources(&host);
    assert!(alone["subscribers"] == 0 && alone["agents"].as_array().unwrap().iter().map(|a| a["pid"].as_i64().unwrap() as i32).eq([agent]) && !ended(agent), "{alone}");
    let seqs: Vec<u64> = records(&host.log, session).into_iter().map(|(seq, _)| seq).collect();
    assert!(seqs.iter().copied().eq(0..seqs.len() as u64), "the record has a gap");

    let second = desk.candidate(&[]);
    shows(&second, session);
    let state = wait_upto(Duration::from_secs(10), || {
        let state = second.status();
        (state["view_resident"] == true && resources(&host)["views"] == 1 && state["cursor"].as_i64()? >= seq(&host, session) - 3).then_some(state)
    });
    assert!(state["gaps"] == 0 && state["dups"] == 0, "{state}");
}

/// The square a measured window draws at its corner has the colour of the session it shows.
fn colour(session: &str) -> u32 {
    u32::from_str_radix(&session[1..7], 16).unwrap()
}

#[test]
fn a_hidden_view_lets_go_of_what_it_drew_and_is_fed_no_more() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 3, producing: 1, history: 5000, retain: 2048, ..Start::default() });
    let session = &host.sessions[0];
    let desk = Desk::beside(&host);
    let window = desk.candidate(&[]);
    shows(&window, session);
    wait_until(|| desk.display.pixel(8, 8) == colour(session));
    let seen = wait_upto(Duration::from_secs(10), || Some(window.status()).filter(|s| s["line_buffer_lines"].as_i64() >= Some(40)));
    assert!(seen["view_resident"] == true && seen["subscribed"] == true && seen["line_buffer_lines"] == 40, "{seen}");

    window.send("hide");
    let hidden = window.expect("state", Some("hidden"));
    assert!(hidden["view_resident"] == false && hidden["subscribed"] == false && hidden["line_buffer_lines"] == 0, "{hidden}");
    assert!(hidden["cursor"].as_i64() >= seen["cursor"].as_i64(), "where it was is kept: {hidden}");
    wait_until(|| desk.display.pixel(8, 8) != colour(session));
    let before = seq(&host, session);
    std::thread::sleep(Duration::from_secs(1));
    let after = host.conn().session(session);
    assert!(after["subscribers"] == 0 && after["seq"].as_i64() > Some(before), "the host goes on: {after}");
    assert_eq!(window.status()["cursor"], hidden["cursor"], "something came while it was hidden");
}

/// What the window says of itself, and in `kept` every line it wrote before that.
fn dump(window: &Window, kept: &mut Vec<Value>) -> Value {
    window.send("ui");
    loop {
        let said = window.event(Duration::from_secs(20)).expect("the window answers");
        if said["ev"] == "ui" {
            return said;
        }
        kept.push(said);
    }
}

/// Waits until it has formed `more` further state lines: one follows each answer of the host, once a second.
fn after_answers(window: &Window, kept: &mut Vec<Value>, more: i64) -> Value {
    let formed = |said: &Value| said["state_line"]["formed"].as_i64().unwrap();
    let start = formed(&dump(window, kept));
    wait_upto(Duration::from_secs(20), || Some(dump(window, kept)).filter(|said| formed(said) >= start + more))
}

fn states(kept: &[Value]) -> Vec<(&Value, &Value)> {
    kept.iter().filter(|m| m["ev"] == "state").map(|m| (&m["why"], &m["subscribed"])).collect()
}

/// A window asks the host for its state once a second. A line for every answer filled the terminal it was started from while nothing changed (the owner's report of 2026-12-23).
#[test]
fn the_state_line_is_written_when_it_says_something_new_or_was_asked_for() {
    let folder = Folder::new();
    let host = host(&folder, Start { sessions: 3, producing: 1, history: 5000, retain: 2048, ..Start::default() });
    let quiet = &host.sessions[1];
    let desk = Desk::beside(&host);
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let window = desk.candidate(&["--ui"]);
    shows(&window, quiet);
    let mut kept = Vec::new();
    let first = wait_upto(Duration::from_secs(20), || Some(dump(&window, &mut kept)["state_line"].clone()).filter(|line| line["formed"] != line["written"]));
    kept.clear();
    let still = after_answers(&window, &mut kept, 3)["state_line"].clone();
    assert!(states(&kept).is_empty(), "three more answers with nothing new: {kept:?}");
    assert_eq!(still["written"], first["written"]);

    window.send("load"); // it is asked for: the line comes though it says what the last one said
    let asked = window.expect("state", Some("loaded"));
    assert!(asked["session"] == quiet.as_str() && asked["subscribed"] == true, "{asked}");

    window.send("hide");
    assert_eq!(window.expect("state", Some("hidden"))["subscribed"], false);
    kept.clear();
    after_answers(&window, &mut kept, 3);
    assert_eq!(states(&kept), [(&json!("loaded"), &json!(false))], "the change is told once and not again");
}

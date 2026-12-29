//! What a person, another session or the end of the host does while the program that is to go on is opened and has said nothing yet (M36-P01): the session that is changed stays one, what is written is
//! written to it, what is closed or deleted stays so, and a host that starts again finds it in the conversation it was in.

use lico_stage::flows::session_with_a_turn;
use lico_stage::http::ToolDoor;
use lico_stage::{lines, registered, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};
use std::time::Duration;

use crate::talks::common::{begins_anew, echoed, generation_of, host_that_goes_on, input, kept_of, known, laden, listed, place, refused_at_both_doors, said, tells, text, three_with_http, until_idle, until_said};

/// How long the program that is held back may be waited for: longer than the host waits.
const PATIENCE: Duration = Duration::from_secs(45);

fn to(session: &str, generation: i64, kind: &str) -> Value {
    json!({"op": "session.renew", "session": session, "generation": generation, "kind": kind})
}

/// How often the stand-in of `kind` was started.
fn starts(folder: &Folder, kind: &str) -> usize {
    let received = std::fs::read_to_string(folder.join(&format!("{kind}_received.txt"))).unwrap_or_default();
    received.lines().filter(|line| line.starts_with("ARGV ") || line.starts_with(r#"{"argv""#)).count()
}

/// Asks for `request`, does `meanwhile` while the program of `kind` was started and says nothing, and gives the answer to the request.
#[track_caller]
fn while_it_opens(folder: &Folder, run: &Host, request: Value, kind: &str, meanwhile: impl FnOnce(&mut Conn)) -> Value {
    let hold = folder.join(&format!("{kind}_received.txt.hold"));
    std::fs::write(&hold, "").unwrap();
    let before = starts(folder, kind);
    let mut asks = run.conn();
    asks.patience(PATIENCE);
    asks.send(&request);
    wait_until(|| starts(folder, kind) > before);
    std::thread::sleep(Duration::from_millis(300)); // (the request that is made for it is over in every way but the answer of the program)
    meanwhile(&mut run.conn());
    std::fs::remove_file(&hold).unwrap();
    asks.read()
}

/// The sessions of that name that run, or are said to.
fn running(conn: &mut Conn, name: &str) -> Vec<String> {
    let all = conn.ok(json!({"op": "status"}))["sessions"].take();
    all.as_array().unwrap().iter().filter(|s| s["name"] == name && s["state"] == "running").map(|s| text(&s["session"]).to_string()).collect()
}

#[test]
fn asked_for_twice_it_goes_on_once_and_the_session_stays_one() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let (run, token) = three_with_http(&folder);
    let mut conn = run.conn();
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "writer");
    until_idle(&mut conn, &session);
    let answer = while_it_opens(&folder, &run, to(&session, generation, "agy"), "agy", |conn| {
        // (Claude would be there at once, before the one that was asked for first)
        for again in [to(&session, generation, "agy"), to(&session, generation, "claude"), json!({"op": "session.renew", "session": session, "generation": generation})] {
            refused_at_both_doors(conn, &run, &token, &again, "busy");
        }
    });
    assert_eq!(answer["ok"], 1, "{answer}");
    assert_eq!(running(&mut conn, "writer"), [text(&answer["session"])], "one session goes on");
    assert_eq!(listed(&mut conn).len(), 2, "and the one it went on from is the only other one");
}

#[test]
fn a_session_that_is_closed_or_deleted_meanwhile_stays_so_and_nothing_goes_on_elsewhere() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let all = laden(&mut conn, &run.log, &project);
    let (painter, _) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "painter");
    tells(&mut conn, &painter, "/goal a better picture");
    wait_until(|| conn.session(&painter)["goal"]["state"] == "active");
    let (deleted, _) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "deleted");
    for (session, delete) in [(&all.works, false), (&painter, false), (&deleted, true)] {
        let (before, generation) = (listed(&mut conn), generation_of(&mut conn, session));
        let answer = while_it_opens(&folder, &run, to(session, generation, "agy"), "agy", |conn| {
            let ends = if delete { json!({"op": "session.purge", "session": session, "generation": generation}) } else { json!({"op": "session.close", "session": session, "generation": generation, "hide_tab": true}) };
            conn.ok(ends);
            if !delete { assert_eq!(conn.session(session)["state"], "disconnected", "at once"); }
        });
        assert_eq!(answer["error"], if delete { "unknown_session" } else { "session_disconnected" }, "{answer}");
        let left: Vec<String> = before.into_iter().filter(|id| !(delete && id == session)).collect();
        assert_eq!(listed(&mut conn), left, "no session is there that was not");
        if !delete {
            let now = conn.session(session);
            assert!(now["state"] == "disconnected" && now["tab_closed"] == true && now["generation"] == generation, "{now}");
        }
    }
    let received = std::fs::read_to_string(folder.join("agy_received.txt")).unwrap();
    assert!(!received.contains("session/prompt"), "no work begins that the person ended: {received}");
    // it is opened again as any other that was closed
    let generation = generation_of(&mut conn, &all.works);
    conn.ok(json!({"op": "session.resume", "session": all.works, "generation": generation}));
    tells(&mut conn, &all.works, "still here");
    until_said(&run.log, &all.works, "echo: still here");
    assert!(!said(&run.log, &all.works, "echo: the first that waits"));
}

#[test]
fn the_new_session_is_offered_to_nobody_before_it_is_the_one_that_goes_on() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (asks, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "asks");
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "writer");
    until_idle(&mut conn, &session);
    let before = listed(&mut conn);
    for comes in [false, true] {
        let words = format!("by its name, {comes}");
        let refuses = folder.join("agy_received.txt.refuse_new");
        if !comes { std::fs::write(&refuses, "").unwrap(); }
        let answer = while_it_opens(&folder, &run, to(&session, generation, "agy"), "agy", |conn| {
            assert_eq!(listed(conn), before, "there is one session of that name");
            let sent = ToolDoor::of(folder.path(), &asks).tool("send", json!({"to": "writer", "text": words}));
            assert_ne!(sent["isError"], true, "{sent}");
            wait_until(|| !echoed(&lines(&run.log, &session), &words).is_empty()); // (the one that is at work still answers)
            conn.ok(input(&session, generation, &format!("m-{comes}"), &format!("by the person, {comes}")));
        });
        assert_eq!(answer["ok"] == 1, comes, "{answer}");
        if !comes {
            std::fs::remove_file(&refuses).unwrap();
            assert_eq!(listed(&mut conn), before);
            until_said(&run.log, &session, "echo: by the person, false");
            continue;
        }
        let new = text(&answer["session"]);
        assert_eq!(running(&mut conn, "writer"), [new]);
        assert_eq!(listed(&mut conn).iter().position(|id| id == new), before.iter().position(|id| *id == session), "it stands where the earlier one stood");
        wait_until(|| said(&run.log, new, "by the person, true"));
    }
}

#[test]
fn a_host_that_ends_in_the_middle_of_a_reset_finds_the_session_with_what_waited() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let mut run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let mut all = Vec::new();
    for kind in ["agy", "codex", "claude"] {
        for waits in [true, false] {
            let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("{kind}-{waits}"));
            until_idle(&mut conn, &session);
            all.push((known(&folder, &session), session, generation, waits));
        }
    }
    let holds = ["agy", "codex", "claude"].map(|kind| folder.join(&format!("{kind}_received.txt.hold")));
    holds.iter().for_each(|hold| std::fs::write(hold, "").unwrap());
    let mut asked = Vec::new();
    for (_, session, generation, waits) in &all {
        let mut asks = run.conn();
        asks.send(&json!({"op": "session.renew", "session": session, "generation": generation}));
        asked.push(asks);
        wait_until(|| generation_of(&mut conn, session) == generation + 1); // (one after another: the record of each is read first)
        if *waits { conn.ok(input(session, *generation, "m1", "written meanwhile")); }
    }
    // (the registry is written once a second)
    wait_until(|| all.iter().all(|(_, session, generation, waits)| registered(&folder, session).is_some_and(|kept| kept["generation"] == generation + 1 && (!waits || kept["waiting"][0][1] == "written meanwhile"))));
    run.stop();
    holds.iter().for_each(|hold| std::fs::remove_file(hold).unwrap());
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    for (first, session, _, waits) in &all {
        let generation = generation_of(&mut conn, session);
        conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
        // the words for Claude stood on the disk already (M36-P02): its next start begins the new conversation with them, before the first message
        let anew = conn.session(session)["provider"] == "claude";
        let back = |words: &str| wait_until(|| lines(&run.log, session).iter().any(|line| line.strip_prefix("echo: ").unwrap_or(line) == words));
        if *waits { back("written meanwhile"); }
        tells(&mut conn, session, "still here");
        back("still here");
        let record = lines(&run.log, session);
        assert_eq!(record.iter().filter(|line| begins_anew(line)).count(), usize::from(anew), "{record:?}");
        if anew { wait_until(|| known(&folder, session) != *first); } else { assert_eq!(known(&folder, session), *first, "it is in the conversation it was in"); }
        assert_eq!(kept_of(&folder, session).1.iter().filter(|(_, number)| number == first).count(), usize::from(anew));
        assert!(!anew || record.iter().any(|line| line == "[end of the hand-over]"), "{record:?}");
        assert_eq!(record.iter().filter(|line| line.strip_prefix("echo: ").unwrap_or(line) == "written meanwhile").count(), usize::from(*waits), "{record:?}");
    }
}

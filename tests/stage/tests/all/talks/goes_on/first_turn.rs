//! The first turn of a new conversation that does not come to its end (M36-P02): the conversation knows the hand-over and what was said to it from the moment the turn began, so a later start takes up that one,
//! and no work of it is forgotten. A start before that moment begins the new conversation again, and is told that what ran in the background ended with the program.

use lico_stage::flows::session_with_a_turn;
use lico_stage::{lines, wait_until, Folder};
use serde_json::{json, Value};

use crate::talks::common::{begins_anew, generation_of, host_that_goes_on, known, place, tells, until_idle, until_said};
use super::stays::{words_of, Stays, LONG};

/// How the first turn is cut short.
type Cut = fn(&mut Stays);

/// The words begin a turn that lasts, and `cut` ends it; the session is started again and goes on in the conversation of that turn.
#[track_caller]
fn is_taken_up(held: &str, words: &str, cut: Cut) {
    let mut all = Stays::with(held, LONG);
    all.press();
    all.says(words);
    cut(&mut all);
    let second = known(&all.folder, &all.session);
    assert_ne!(second, all.first, "the number of the new conversation is kept from the beginning of its first turn");
    all.asks("session.resume");
    all.says("what do you know");
    wait_until(|| all.answered("what do you know").len() == 1);
    until_idle(&mut all.conn, &all.session);
    let start = all.received().into_iter().rfind(|line| line.starts_with("ARGV ")).unwrap();
    assert!(start.contains("--resume") && start.contains(&second), "{held}/{words}: {start}");
    assert_eq!(known(&all.folder, &all.session), second);
    assert_eq!(all.messages().iter().filter(|m| words_of(m).contains("| new context]")).count(), 1, "the hand-over is given once");
    assert_eq!((all.record().iter().filter(|line| begins_anew(line)).count(), all.waits_on_the_disk()), (1, false), "{:?}", all.record());
}

fn ticks(all: &mut Stays) { all.new_says("tick 1"); }

#[test]
fn a_first_turn_that_is_cut_by_a_close_is_taken_up_again() {
    for held in ["bg:2", ""] {
        is_taken_up(held, "slow:40", |all| { ticks(all); all.asks("session.close"); });
    }
}

#[test]
fn a_first_turn_that_is_cut_by_the_end_of_the_host_is_taken_up_again() {
    for held in ["bg:2", ""] {
        is_taken_up(held, "slow:40", |all| { ticks(all); all.host_ends(); });
    }
}

#[test]
fn a_first_turn_that_is_cut_by_the_end_of_the_program_is_taken_up_again() {
    is_taken_up("bg:2", "crash", |all| wait_until(|| all.now()["state"] == "disconnected"));
}

/// The same for the programs that begin the new conversation with their next message.
#[test]
fn a_first_turn_of_codex_and_of_agy_that_is_cut_is_taken_up_again() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    for (kind, full, lasts, says) in [("codex", "tokens:301000:10:301000:1050000", "slow:40", "tick 1"), ("agy", "fill:301000", "stall", "stalling")] {
        let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("writer-{kind}"));
        until_idle(&mut conn, &session);
        let first = known(&folder, &session);
        tells(&mut conn, &session, full);
        wait_until(|| lines(&run.log, &session).iter().any(begins_anew));
        until_idle(&mut conn, &session);
        tells(&mut conn, &session, lasts);
        until_said(&run.log, &session, says);
        wait_until(|| !folder.join("openings").join(&session).exists()); // (the beginning of the turn is on the disk a moment after its first words)
        wait_until(|| known(&folder, &session) != first); // (the host writes it with its next tick)
        let second = known(&folder, &session);
        for op in ["session.close", "session.resume"] {
            let generation = generation_of(&mut conn, &session);
            conn.ok(json!({"op": op, "session": session, "generation": generation}));
        }
        tells(&mut conn, &session, "what do you know");
        until_said(&run.log, &session, "echo: what do you know");
        assert_eq!(known(&folder, &session), second, "{kind}");
        let record = lines(&run.log, &session);
        assert_eq!(record.iter().filter(|line| begins_anew(line)).count(), 1, "{kind}: {record:?}");
        let received = std::fs::read_to_string(folder.join(&format!("{kind}_received.txt"))).unwrap();
        assert_eq!(received.matches("| new context]").count(), 1, "{kind}: the hand-over is given once");
        assert!(!folder.join("openings").join(&session).exists(), "{kind}");
    }
}

/// What the new conversation is told of the work of a program that ended.
#[track_caller]
fn says_that_it_ended(told: &str, task: &str) {
    assert!(told.contains(&format!("{task} (command, since ")) && told.contains("Look at each first") && !told.contains("comes to you as always"), "{told}");
}

#[test]
fn a_later_program_is_told_that_what_ran_in_the_background_ended_with_the_one_before_it() {
    let ways: [(&str, Cut); 3] = [
        ("closed", |all| { all.asks("session.close"); all.asks("session.resume"); }),
        ("another mode", |all| {
            let generation = all.generation();
            all.conn.ok(json!({"op": "session.mode", "session": all.session, "generation": generation, "mode": "default"}));
        }),
        ("the host ends", |all| { all.host_ends(); all.asks("session.resume"); }),
    ];
    for (what, way) in ways {
        let mut all = Stays::with("bg:2", LONG);
        assert_eq!(all.press(), 0);
        way(&mut all);
        all.says("is the build over");
        wait_until(|| !all.answered("is the build over").is_empty());
        until_idle(&mut all.conn, &all.session);
        assert_eq!((all.starts(), all.now()["background"].as_i64().unwrap_or(0)), (2, 0), "{what}");
        says_that_it_ended(&all.new().join("\n"), "b1");
        assert_eq!(all.record().iter().filter(|line| begins_anew(line)).count(), 1, "{what}: {:?}", all.record());
    }
}

/// Codex goes on in the program that runs by itself only, and its words are given with the next message.
#[test]
fn a_later_program_of_codex_is_told_so_too() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "writer");
    tells(&mut conn, &session, "left");
    wait_until(|| conn.session(&session)["background"] == 1);
    until_idle(&mut conn, &session);
    tells(&mut conn, &session, "tokens:301000:10:301000:1050000");
    wait_until(|| lines(&run.log, &session).iter().any(begins_anew));
    until_idle(&mut conn, &session);
    for op in ["session.close", "session.resume"] {
        let generation = generation_of(&mut conn, &session);
        conn.ok(json!({"op": op, "session": session, "generation": generation}));
    }
    tells(&mut conn, &session, "is the build over");
    until_said(&run.log, &session, "is the build over");
    until_idle(&mut conn, &session);
    let record = lines(&run.log, &session);
    let told = record[record.iter().position(begins_anew).unwrap()..].join("\n");
    assert!(told.contains("(command, since ") && told.contains("were ended by this, not by the person") && !told.contains("comes to you as always"), "{told}");
    assert_eq!(conn.session(&session)["background"].as_i64().unwrap_or(0), 0, "{}", Value::from(told));
}

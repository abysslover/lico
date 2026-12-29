//! What is done to a session of Claude while its program empties the conversation, or has not said yet that it did (M36-P02): the order of the messages, a stop, a new name, another mode, a close.

use lico_stage::{wait_until, Conn};
use serde_json::json;
use std::time::Duration;

use crate::talks::common::{begins_anew, kept_of, known, until_idle, until_said};
use super::stays::{words_of, Stays, LONG, SHORT};

const THREE: [&str; 3] = ["the first", "the second", "the third"];

/// In a turn that runs, with three messages that wait.
fn with_three(patience: &str) -> Stays {
    let mut all = Stays::with("slow:900", patience);
    until_said(&all.run.log, &all.session, "tick 0");
    THREE.iter().enumerate().for_each(|(at, words)| all.gives(&format!("w{at}"), words));
    all
}

#[test]
fn a_message_that_was_taken_up_just_before_the_emptying_stays_the_first() {
    let mut all = with_three(LONG);
    all.sets("first", "input");
    assert_eq!(all.press(), 0);
    all.answered_in_order(&THREE);
    all.is_well();
    // and when the sign comes late
    let mut all = with_three(SHORT);
    all.sets("first", "input");
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    all.takes_away("deaf");
    all.answered_in_order(&THREE);
    all.is_well();
}

#[test]
fn no_message_is_answered_before_the_new_conversation_has_the_hand_over() {
    let mut all = with_three(LONG);
    all.sets("apart", "");
    assert_eq!(all.press(), 0);
    all.answered_in_order(&THREE);
    all.is_well();
}

#[test]
fn a_program_that_is_changed_while_the_sign_is_late_begins_the_new_conversation_below_its_line() {
    let mut all = Stays::with("bg:2", SHORT);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    all.says("said while late");
    until_said(&all.run.log, &all.session, "echo: said while late");
    until_idle(&mut all.conn, &all.session);
    changes_its_mode(&mut all);
    all.takes_away("deaf");
    all.says("what do you know");
    wait_until(|| !all.answered("what do you know").is_empty());
    until_idle(&mut all.conn, &all.session);
    let (record, new) = (all.record(), all.new().join("\n"));
    assert_eq!(record.iter().filter(|line| begins_anew(line)).count(), 1, "{record:?}");
    for part in ["| since then]", "  echo: said while late", "b1 (command, since ", "Look at each first"] { assert!(new.contains(part), "{part} in {new}"); }
    wait_until(|| known(&all.folder, &all.session) != all.first);
    assert_eq!(kept_of(&all.folder, &all.session).1, [("claude".to_string(), all.first.clone())], "the conversation before it is still the session's");
}

#[test]
fn a_compact_that_waits_while_the_sign_is_late_is_not_run_when_it_is_said_not_to_be() {
    let mut all = Stays::with("slow:900", SHORT);
    until_said(&all.run.log, &all.session, "tick 0");
    all.gives("w1", "/compact");
    all.gives("w2", "the first");
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    all.takes_away("deaf");
    all.answered_in_order(&["the first"]);
    is_not_run(&all);
    all.is_well();
    // one that is written in the late state while the program rests, and stays unsent also when a new program is started
    for changes in [false, true] {
        let mut all = Stays::with("bg:2", SHORT);
        assert_eq!(all.press_meanwhile(|_| ())["late"], true);
        all.gives("w1", "/compact");
        all.says("the first");
        until_said(&all.run.log, &all.session, "echo: the first");
        until_idle(&mut all.conn, &all.session);
        assert!(!all.messages().iter().any(|m| words_of(m) == "/compact"), "it waits, and what is written after it does not");
        if changes { changes_its_mode(&mut all); }
        all.takes_away("deaf");
        all.says("what is next");
        wait_until(|| !all.answered("what is next").is_empty());
        until_idle(&mut all.conn, &all.session);
        is_not_run(&all);
    }
}

fn is_not_run(all: &Stays) {
    let record = all.record();
    assert_eq!((record.iter().filter(|line| line.starts_with("[not sent] /compact")).count(), record.iter().filter(|line| line.starts_with("[compacted]")).count()), (1, 0), "{record:?}");
}

fn changes_its_mode(all: &mut Stays) {
    let generation = all.generation();
    all.conn.ok(json!({"op": "session.mode", "session": all.session, "generation": generation, "mode": "default"}));
}

#[test]
fn work_that_was_cut_between_two_steps_is_taken_up_again_when_no_sign_comes() {
    let mut all = Stays::with("bg:2", SHORT);
    all.sets("deaf", "");
    all.says("steps:9:301000");
    until_said(&all.run.log, &all.session, "Go on with the work from where it stopped.");
    until_idle(&mut all.conn, &all.session);
    assert_eq!((all.renewal(), all.new().len(), all.starts()), (json!("late"), 0, 1), "in the conversation it was in");
    // and the late sign finishes it
    all.takes_away("deaf");
    wait_until(|| !all.new().is_empty());
    all.says("what is next");
    wait_until(|| !all.answered("what is next").is_empty());
    until_idle(&mut all.conn, &all.session);
    all.is_well();
}

#[test]
fn a_turn_that_the_person_stops_is_not_gone_on_with() {
    let mut all = Stays::with("slow:900", LONG);
    until_said(&all.run.log, &all.session, "tick 0");
    let reply = all.press_meanwhile(|all| {
        all.asks("session.interrupt");
        until_said(&all.run.log, &all.session, "[turn stopped]");
        all.takes_away("deaf");
    });
    assert_eq!(reply["ok"], 1, "{reply}");
    until_idle(&mut all.conn, &all.session);
    std::thread::sleep(Duration::from_millis(300)); // (a word to go on would come at once)
    all.says("what is next");
    wait_until(|| !all.answered("what is next").is_empty());
    until_idle(&mut all.conn, &all.session);
    let new = all.new().join("\n");
    assert!(new.contains("The person stopped that turn: its work is not to be gone on with."), "{new}");
    assert!(!new.contains("Go on with the work from where it stopped."), "{new}");
    assert_eq!(new.matches("[turn completed]").count(), 1, "one turn, of the person: {new}");
}

fn is_renamed(conn: &mut Conn, session: &str, name: &str) { conn.ok(json!({"op": "session.rename", "session": session, "name": name})); }

#[test]
fn a_name_that_is_given_meanwhile_stays() {
    for before in ["writer", ""] { // (one that has no name takes that of its project with a press)
        let mut all = Stays::with("bg:2", LONG);
        is_renamed(&mut all.conn, &all.session, before);
        let reply = all.press_meanwhile(|all| {
            is_renamed(&mut all.conn, &all.session, "a new name");
            all.takes_away("deaf");
        });
        assert_eq!((&reply["ok"], all.now()["name"].take()), (&json!(1), json!("a new name")), "{reply}");
    }
    // and with a new program, which answers late
    let mut all = Stays::with("", LONG);
    all.sets("hold", "");
    let (request, mut other) = (all.request(), all.run.conn());
    other.send(&request);
    wait_until(|| all.starts() == 2);
    is_renamed(&mut all.conn, &all.session, "a new name");
    all.takes_away("hold");
    assert_eq!(other.read()["ok"], 1);
    assert_eq!(all.now()["name"], "a new name");
    all.says("what is next");
    wait_until(|| !all.answered("what is next").is_empty());
    assert_eq!(all.now()["name"], "a new name");
}

#[test]
fn a_turn_that_is_cut_by_a_close_while_the_sign_is_late_is_told_as_not_done() {
    let mut all = Stays::with("bg:2", SHORT);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    all.says("slow:40");
    until_said(&all.run.log, &all.session, "tick 1");
    all.asks("session.close");
    all.takes_away("deaf");
    all.asks("session.resume");
    all.says("what do you know");
    wait_until(|| !all.answered("what do you know").is_empty());
    let new = all.new().join("\n");
    for part in ["  slow:40", "  tick 1", "That turn did not come to its end: its work is not done."] { assert!(new.contains(part), "{part} in {new}"); }
}

#[test]
fn words_that_were_taken_back_from_a_program_that_knows_no_such_command_leave_no_trace() {
    let mut all = Stays::with("bg:2", LONG);
    all.sets("no_clear", "back");
    let request = all.request();
    assert_eq!(all.conn.refused(request), "option_unavailable");
    all.says("still here");
    until_said(&all.run.log, &all.session, "echo: still here");
    until_idle(&mut all.conn, &all.session);
    assert!(!all.messages().iter().any(|m| words_of(m).contains("this conversation was not emptied")), "they came to nothing before they were read");
    assert!(!all.record().iter().any(|line| line.contains("[from lico") || begins_anew(line)), "{:?}", all.record());
    // and the way is free: near its limit the session goes on by itself between two steps
    all.takes_away("no_clear");
    all.says("steps:9:301000");
    all.new_says("[end of the hand-over]");
    until_idle(&mut all.conn, &all.session);
    all.is_well();
}

/// The registry is written once a second, and at once for what went over to the new conversation and was taken up there.
#[test]
fn what_was_answered_in_the_new_conversation_is_not_given_to_it_again_when_the_host_ends() {
    for _ in 0..3 {
        let mut all = with_three(LONG);
        assert_eq!(all.press(), 0);
        all.answered_in_order(&THREE);
        std::thread::sleep(Duration::from_millis(100));
        all.host_ends();
        all.asks("session.resume");
        all.says("what do you know");
        wait_until(|| !all.answered("what do you know").is_empty());
        until_idle(&mut all.conn, &all.session);
        all.answered_in_order(&THREE);
        assert!(!all.record().iter().any(|line| line.starts_with("[sent again]")), "{:?}", all.record());
    }
}

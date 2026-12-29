//! A pressed Exit and Continue of Claude that holds something stays in the program that runs (M36-P02): only the main conversation is emptied, and what the program has under way goes on. The stand-in names the
//! files that make the program do what a real one does by chance (`stand_in/claude/meanwhile.rs`).

use lico_stage::{registered, wait_until, wait_upto, Conn};
use serde_json::{json, Value};
use std::time::Duration;

use crate::host::host_replacement::{fnv, older_build, try_status};
use crate::talks::common::{begins_anew, generation_of, input, known, text, until_idle, until_said};
use super::stays::{words_of, Stays, LONG, SHORT};

#[test]
fn a_pressed_reset_stays_in_the_program_and_what_runs_in_the_background_goes_on() {
    let mut all = Stays::with("bg:2", LONG);
    let (before, chosen) = (all.now(), registered(&all.folder, &all.session).unwrap());
    assert_eq!(before["renewal"], "stays");
    assert_eq!(all.press(), 0, "the same execution");
    let after = all.now();
    let same = |s: &Value| ["name", "cwd", "mode", "model", "effort", "background", "tasks", "generation", "state", "renewal"].map(|key| s[key].clone());
    assert_eq!(same(&after), same(&before));
    assert!(after["activity"] == "idle" && all.starts() == 1, "{after}");
    let new = all.new();
    assert!(!new.iter().any(|line| line.starts_with(">> ") || line.contains("[from lico") || line == "[turn completed]"), "nothing was cut: no turn, and no line but the one: {new:?}");
    assert!(all.waits_on_the_disk(), "until a turn has used it");
    // both messages went out in one breath, before anything else that waits
    let sent = all.messages();
    let at = sent.iter().position(|m| words_of(m) == "/clear").unwrap();
    assert_eq!(json!([sent[at]["priority"], sent[at + 1]["priority"], sent[at + 1]["shouldQuery"]]), json!(["now", "now", false]), "{:?}", &sent[at..]);
    // the end of a task comes to the new conversation, which knows what it was for
    all.sets("task_end", "");
    all.new_says("the task has ended");
    until_idle(&mut all.conn, &all.session);
    let new = all.new().join("\n");
    for part in ["fix the build", "b1 (command, since ", "goes on. The end of each of these comes to you as always"] { assert!(new.contains(part), "{part} in {new}"); }
    assert_eq!(all.now()["background"], 1);
    all.is_well();
    let model = |entry: &Value| [entry["chosen_model"].clone(), entry["chosen_effort"].clone()];
    assert_eq!(model(&registered(&all.folder, &all.session).unwrap()), model(&chosen), "the person chose no model, and none is written down as chosen");
}

#[test]
fn a_timer_counts_as_held_and_a_session_that_holds_nothing_starts_anew() {
    let mut all = Stays::with("", LONG);
    assert_eq!((all.renewal(), all.press(), all.starts()), (Value::Null, 1, 2), "nothing can be lost by it");
    assert!(!all.new().iter().any(|line| line.contains("[from lico")), "and no turn is spent on it");
    all.says("what is next");
    all.new_says("[end of the hand-over]");
    until_idle(&mut all.conn, &all.session);
    // a private display, which would end with its program
    assert_eq!(all.renewal(), Value::Null, "the program is a new one, and holds nothing");
    all.conn.ok(json!({"op": "display.ensure", "session": all.session}));
    assert_eq!((all.renewal(), all.press()), (json!("stays"), 0));
    assert_eq!(all.conn.ok(json!({"op": "display.status", "session": all.session}))["running"], true);
    all.conn.ok(json!({"op": "display.stop", "session": all.session}));
    assert_eq!(all.renewal(), Value::Null);
    all.says("and now");
    until_said(&all.run.log, &all.session, "and now");
    until_idle(&mut all.conn, &all.session);
    // a timer, whose turn comes to the new conversation
    all.says("cron");
    wait_until(|| all.renewal() == "stays");
    until_idle(&mut all.conn, &all.session);
    assert_eq!((all.press(), all.starts()), (0, 2));
    all.sets("tick", "");
    all.new_says("the timer came");
    all.new_says("[end of the hand-over]");
    until_idle(&mut all.conn, &all.session);
    // a program that took an earlier conversation up may have a timer of that one
    let generation = generation_of(&mut all.conn, &all.session);
    all.conn.ok(json!({"op": "session.close", "session": all.session, "generation": generation}));
    assert_eq!(all.renewal(), Value::Null, "one that is off has no program to stay in");
    let generation = generation_of(&mut all.conn, &all.session);
    all.conn.ok(json!({"op": "session.resume", "session": all.session, "generation": generation}));
    all.says("still here");
    until_said(&all.run.log, &all.session, "echo: still here");
    until_idle(&mut all.conn, &all.session);
    assert_eq!((all.renewal(), all.press(), all.starts()), (json!("stays"), 0, 3));
    // and so may one that has a goal
    let mut all = Stays::with("/goal a better picture", LONG);
    until_idle(&mut all.conn, &all.session);
    assert_eq!((all.renewal(), all.press()), (json!("stays"), 0));
}

#[test]
fn what_waits_goes_over_once_and_in_its_order() {
    let mut all = Stays::with("slow:900", LONG);
    until_said(&all.run.log, &all.session, "tick 0");
    let generation = generation_of(&mut all.conn, &all.session);
    for (id, words) in [("w1", "the first"), ("w2", "/compact"), ("w3", "the second")] { all.conn.ok(input(&all.session, generation, id, words)); }
    let reply = all.press_meanwhile(|all| {
        all.conn.ok(input(&all.session, generation, "w4", "the third"));
        assert!(!all.messages().iter().any(|m| words_of(m).ends_with("the third")), "it waits for the new conversation");
        all.takes_away("deaf");
    });
    assert!(reply["ok"] == 1 && reply["generation"] == generation, "{reply}");
    let said = |all: &Stays, words: &str| all.new().iter().position(|line| line.strip_prefix("echo: ").unwrap_or(line) == words);
    wait_until(|| said(&all, "the third").is_some());
    until_idle(&mut all.conn, &all.session);
    let at = ["the first", "the second", "the third"].map(|words| said(&all, words));
    assert!(at.iter().all(Option::is_some) && at.is_sorted(), "{at:?} {:?}", all.new());
    for words in ["the first", "the second", "the third"] {
        let sent = all.messages();
        let taken_back = |m: &Value| sent.iter().any(|other| other["request"]["subtype"] == "cancel_async_message" && other["request"]["message_uuid"] == m["uuid"]);
        assert_eq!(sent.iter().filter(|m| m["type"] == "user" && words_of(m).lines().last() == Some(words) && !taken_back(m)).count(), 1, "the program was given it once, and what was given before was taken back: {words}");
        assert_eq!(all.new().iter().filter(|line| line.strip_prefix("echo: ").unwrap_or(line) == words).count(), 1, "{words}");
    }
    assert!(all.messages().iter().any(|m| m["request"]["subtype"] == "cancel_async_message"));
    let record = all.record();
    assert!(record.iter().any(|line| line.starts_with("[not sent] /compact")) && !record.iter().any(|line| line.starts_with("[compacted]")), "{record:?}");
    all.is_well();
}

#[test]
fn a_turn_that_begins_just_before_the_emptying_loses_nothing_it_was_given() {
    for (what, told) in [("task", "These ended in the background just before this conversation began"), ("monitor", "A monitor or a timer of yours began a turn just before this conversation began")] {
        let mut all = Stays::with("bg:2", LONG);
        all.sets("first", what);
        assert_eq!(all.press(), 0);
        all.new_says(told);
        until_idle(&mut all.conn, &all.session);
        let new = all.new().join("\n");
        assert_eq!((new.contains("(b0, completed); its output: /tmp/tasks/b0.output"), new.contains("  b0 (command): wait")), (what == "task", what == "monitor"), "{new}");
        assert_eq!(all.now()["background"], if what == "task" { 1 } else { 2 });
        all.is_well();
    }
    // an input of the person that was taken up in that moment is given again, once
    let mut all = Stays::with("slow:900", LONG);
    until_said(&all.run.log, &all.session, "tick 0");
    let generation = generation_of(&mut all.conn, &all.session);
    for (id, words) in [("w1", "the first"), ("w2", "the second")] { all.conn.ok(input(&all.session, generation, id, words)); }
    all.sets("first", "input");
    assert_eq!(all.press(), 0);
    wait_until(|| ["the first", "the second"].iter().all(|words| all.new().iter().any(|line| line.strip_prefix("echo: ").unwrap_or(line) == *words)));
    until_idle(&mut all.conn, &all.session);
    for words in ["the first", "the second"] { assert_eq!(all.new().iter().filter(|line| line.strip_prefix("echo: ").unwrap_or(line) == words).count(), 1, "{:?}", all.new()); }
    all.is_well();
}

#[test]
fn what_is_said_while_the_words_are_made_is_told_too() {
    let mut all = Stays::with("bg:2", LONG);
    let reply = all.press_meanwhile(|all| {
        all.sets("task_end", "");
        until_said(&all.run.log, &all.session, "echo: the task has ended");
        until_idle(&mut all.conn, &all.session);
        all.takes_away("deaf");
    });
    assert_eq!(reply["ok"], 1, "{reply}");
    all.says("what is next");
    all.new_says("[turn completed]");
    let new = all.new();
    let at = |part: &str| new.iter().position(|line| line.contains(part)).unwrap_or_else(|| panic!("{part} in {new:?}"));
    assert!(at("| new context]") < at("| since then]") && at("| since then]") < at("  echo: the task has ended") && at("  echo: the task has ended") < at("That turn came to its end: its work is done."), "{new:?}");
    assert!(new.iter().any(|line| line == "what is next"), "{new:?}");
    all.is_well();
}

#[test]
fn a_turn_that_runs_is_cut_and_goes_on_and_its_command_too() {
    let mut all = Stays::with("foreground", LONG);
    until_said(&all.run.log, &all.session, "at work");
    wait_until(|| all.now()["activity"] == "working");
    assert_eq!((all.renewal(), all.press(), all.starts()), (json!("stays"), 0, 1));
    all.new_says("Go on with the work from where it stopped.");
    until_idle(&mut all.conn, &all.session);
    let new = all.new().join("\n");
    assert!(new.contains("Lico stopped your work for it.") && new.contains("The turn was cut by this."), "{new}");
    assert_eq!(all.now()["background"], 1, "the command of the turn goes on without it");
    assert!(!new.contains(">> "), "the person sees the work go on, and nothing else: {new}");
    all.is_well();
}

#[test]
fn an_emptying_that_is_answered_late_is_finished_late_and_blocks_nothing() {
    let mut all = Stays::with("bg:2", SHORT);
    let reply = all.press_meanwhile(|_| ());
    assert!(reply["ok"] == 1 && reply["late"] == true, "{reply}");
    let now = all.now();
    assert_eq!(json!([now["renewal"], now["state"], now["activity"], now["background"]]), json!(["late", "running", "idle", 2]));
    assert!(all.new().is_empty() && all.waits_on_the_disk(), "nothing is said of a new context, and the words stay");
    // the session goes on where it is
    all.says("written meanwhile");
    until_said(&all.run.log, &all.session, "echo: written meanwhile");
    until_idle(&mut all.conn, &all.session);
    assert!(all.waits_on_the_disk());
    all.takes_away("deaf");
    wait_until(|| !all.new().is_empty());
    assert_eq!((all.renewal(), all.now()["background"].take(), all.starts()), (json!("stays"), json!(2), 1));
    all.says("what is next");
    all.new_says("[turn completed]");
    let new = all.new().join("\n");
    for part in ["| since then]", "  echo: written meanwhile", "b1 (command, since "] { assert!(new.contains(part), "{part} in {new}"); }
    all.is_well();
}

#[test]
fn an_emptying_that_is_never_answered_ends_with_a_second_press() {
    let mut all = Stays::with("bg:2", SHORT);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    all.says("written meanwhile");
    until_said(&all.run.log, &all.session, "echo: written meanwhile");
    until_idle(&mut all.conn, &all.session);
    assert_eq!((all.press(), all.starts()), (1, 2), "a new program");
    all.takes_away("deaf");
    all.says("what is next");
    all.new_says("[turn completed]");
    let new = all.new().join("\n");
    assert!(new.contains("  echo: written meanwhile"), "{new}");
    assert_eq!((all.now()["background"].as_i64().unwrap_or(0), new.matches("| new context]").count()), (0, 1), "{new}");
    all.is_well();
    // one that is closed meanwhile begins the new conversation with its next start
    let mut all = Stays::with("bg:2", SHORT);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    let generation = generation_of(&mut all.conn, &all.session);
    all.conn.ok(json!({"op": "session.close", "session": all.session, "generation": generation}));
    all.takes_away("deaf");
    let generation = generation_of(&mut all.conn, &all.session);
    all.conn.ok(json!({"op": "session.resume", "session": all.session, "generation": generation}));
    all.says("what is next");
    all.new_says("[end of the hand-over]");
    until_idle(&mut all.conn, &all.session);
    assert_eq!(all.record().iter().filter(|line| begins_anew(line)).count(), 1, "{:?}", all.record());
    wait_until(|| known(&all.folder, &all.session) != all.first);
}

#[test]
fn a_program_that_does_not_know_the_command_goes_on_as_it_was() {
    let mut all = Stays::with("bg:2", LONG);
    all.sets("no_clear", "");
    let request = all.request();
    assert_eq!(all.conn.refused(request), "option_unavailable");
    let now = all.now();
    assert_eq!(json!([now["renewal"], now["state"], now["activity"], now["background"]]), json!(["stays", "running", "idle", 2]));
    assert!(!all.waits_on_the_disk());
    // (the words were in the conversation before they could be taken back, so it is told that they came to nothing)
    wait_until(|| all.messages().iter().any(|m| words_of(m).contains("this conversation was not emptied")));
    all.says("still here");
    until_said(&all.run.log, &all.session, "this conversation was not emptied");
    until_idle(&mut all.conn, &all.session);
    assert_eq!((all.record().iter().any(begins_anew), all.record().last().map(String::as_str)), (false, Some("[turn completed]")), "{:?}", all.record());
    assert!(known(&all.folder, &all.session) == all.first && all.starts() == 1);
    // the work of a turn that was cut for nothing goes on
    all.says("slow:900");
    until_said(&all.run.log, &all.session, "tick 0");
    let request = all.request();
    all.conn.refused(request);
    until_said(&all.run.log, &all.session, "Go on with the work from where it stopped.");
    until_idle(&mut all.conn, &all.session);
    assert!(!all.record().iter().any(|line| begins_anew(line) || line.starts_with("[turn stopped]")), "{:?}", all.record());
}

#[test]
fn a_program_that_ends_while_it_is_emptied_is_followed_by_a_new_one() {
    for work in ["bg:2", "slow:900"] {
        let mut all = Stays::with(work, LONG);
        if work == "slow:900" { until_said(&all.run.log, &all.session, "tick 0"); }
        all.sets("die_at_clear", "");
        assert_eq!((all.press(), all.starts()), (1, 2), "{work}");
        all.takes_away("die_at_clear");
        if work == "bg:2" { all.says("what is next"); } // (nothing was cut)
        all.new_says("[turn completed]");
        until_idle(&mut all.conn, &all.session);
        let new = all.new().join("\n");
        assert_eq!((new.contains("b1 (command, since "), new.contains("Go on with the work from where it stopped.")), (work == "bg:2", work != "bg:2"), "{new}");
        assert!(!new.contains("comes to you as always"), "what ran is not promised: {new}");
        wait_until(|| known(&all.folder, &all.session) != all.first);
    }
}

#[test]
fn a_new_build_of_the_host_hears_the_sign_that_the_one_before_waited_for() {
    let mut all = Stays::with("bg:2", SHORT);
    let exe = older_build(&all.folder);
    let (build, was) = (fnv(&exe), all.conn.ok(json!({"op": "status"}))["build"].clone());
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    assert_eq!(all.conn.call(json!({"op": "host.renew", "build": was, "exe": exe, "to": build}))["renewing"], true);
    wait_upto(Duration::from_secs(20), || try_status(&all.run.socket).is_some_and(|status| status["build"] == *build).then_some(()));
    all.conn = Conn::new(&all.run.socket);
    assert_eq!(all.renewal(), "late", "it knows what was asked");
    all.takes_away("deaf");
    wait_until(|| !all.new().is_empty());
    assert_eq!((text(&all.renewal()), all.now()["background"].take(), all.starts()), ("stays", json!(2), 1));
    all.says("what is next");
    all.new_says("[turn completed]");
    assert!(all.new().join("\n").contains("b1 (command, since "));
    all.is_well();
}

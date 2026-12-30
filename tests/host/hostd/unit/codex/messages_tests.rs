use super::*;
use crate::test_shared::{world, ONE};

/// An answer of an agent goes with the first input of a new conversation, behind the hand-over. When the program has taken that input, the host may end at any moment: either both stand on the disk still, or
/// the conversation that has them is the one of the session.
#[test]
fn the_answer_of_an_agent_and_the_hand_over_are_let_go_of_together_when_the_first_turn_is_taken() {
    let w = world(&[ONE]);
    let session = crate::core::find(&w.shared, ONE).unwrap();
    let words = crate::ipc::smooth::place(&w.shared, ONE).unwrap();
    std::fs::create_dir_all(words.parent().unwrap()).unwrap();
    std::fs::write(&words, "3\nthe hand-over\n").unwrap();
    std::fs::write(words.with_extension("given"), "7").unwrap();
    let answer = json!({"who": "agent one", "thread": "a1", "status": "completed", "text": "done", "words": "done", "told": "a-1", "quiet": false});
    crate::agent_answers::keep(&w.shared, ONE, std::slice::from_ref(&answer));
    w.with(ONE, |s| {
        let (a, b) = std::io::pipe().unwrap();
        let mut link = super::super::served::link(std::sync::mpsc::sync_channel(8).0, lico_procs::pipes(b, a).0, None, "/w".into());
        link.threads = super::super::threads::Threads::after(&[answer], true, |_| true);
        link.pending.insert(5, Pending::Turn("a-1".into()));
        s.codex = Some(Box::new(link));
        (s.state, s.agent_pid, s.provider, s.codex_thread, s.begins_anew) = (crate::session::State::Running, 7, "codex", Some("new".into()), true);
        s.track_input("a-1");
    });
    let stand = || (words.exists(), !crate::agent_answers::kept(&w.shared, ONE).is_empty(), w.with(ONE, |s| s.begins_anew));
    handle_message(&w.shared, &session, 7, &json!({"method": "turn/started", "params": {"threadId": "a1", "turn": {"id": "of-an-agent"}}}), "/w");
    assert_eq!(stand(), (true, true, true), "the turn of an agent takes nothing up");
    handle_message(&w.shared, &session, 7, &json!({"id": 5, "result": {"turn": {"id": "t1"}}}), "/w");
    assert_eq!(stand(), (false, false, false), "the input is the model's: the conversation that has it is the one a later start takes up");
}

/// Codex says in its answer to `turn/start` that it does not take the input. The hand-over that went with it was read by nobody: the next input has it, in the words for the program that goes on.
#[test]
fn a_turn_that_is_refused_leaves_the_hand_over_for_the_next_input() {
    let w = world(&[ONE]);
    let session = crate::core::find(&w.shared, ONE).unwrap();
    let words = crate::ipc::smooth::place(&w.shared, ONE).unwrap();
    std::fs::create_dir_all(words.parent().unwrap()).unwrap();
    std::fs::write(&words, "3\nfor a later one").unwrap();
    std::fs::write(words.with_extension("same"), "7\nfor the one that runs").unwrap();
    w.with(ONE, |s| {
        let (a, b) = std::io::pipe().unwrap();
        let mut link = super::super::served::link(std::sync::mpsc::sync_channel(8).0, lico_procs::pipes(b, a).0, None, "/w".into());
        link.pending.insert(5, Pending::Turn("r1".into()));
        s.codex = Some(Box::new(link));
        (s.state, s.agent_pid, s.provider, s.codex_thread, s.begins_anew) = (crate::session::State::Running, 7, "codex", Some("new".into()), true);
        s.track_input("r1");
    });
    let next = || w.with(ONE, |s| crate::hooks::opening(&w.shared, s, "go on"));
    assert_eq!(next().as_deref(), Some("for the one that runs"));
    w.with(ONE, |s| crate::hooks::opening_went(&w.shared, s, true));
    assert_eq!(next(), None, "it went with the input");
    handle_message(&w.shared, &session, 7, &json!({"id": 5, "error": {"message": "no"}}), "/w");
    assert_eq!(next().as_deref(), Some("for the one that runs"));
    assert!(words.exists() && w.with(ONE, |s| s.begins_anew));
}

fn feed_codex(messages: &[Value]) -> Vec<String> {
    let w = world(&[ONE]);
    let session = crate::core::find(&w.shared, ONE).unwrap();
    w.with(ONE, |s| {
        let (a, b) = std::io::pipe().unwrap();
        let link = super::super::served::link(std::sync::mpsc::sync_channel(8).0, lico_procs::pipes(b, a).0, None, "/w".into());
        s.codex = Some(Box::new(link));
        (s.state, s.agent_pid, s.provider, s.codex_thread) = (crate::session::State::Running, 7, "codex", Some("main".into()));
    });
    for msg in messages {
        handle_message(&w.shared, &session, 7, msg, "/w");
    }
    w.with(ONE, |s| s.window_after(-1).into_iter().map(|(_, b)| String::from_utf8(b).unwrap()).collect())
}

#[test]
fn command_aggregated_output_is_recorded_when_no_output_delta_was_streamed() {
    let started = json!({"method": "item/started", "params": {"item": {"id": "c1", "type": "commandExecution", "command": "echo hi"}}});
    let trailing = json!({"method": "item/completed", "params": {"item": {"id": "c1", "type": "commandExecution", "exitCode": 0, "aggregatedOutput": "line1\r\n[turn completed]\n"}}});
    assert_eq!(feed_codex(&[started.clone(), trailing]), ["$ echo hi", "line1", "[agent] [turn completed]", "[exit 0]"]);

    let no_nl = json!({"method": "item/completed", "params": {"item": {"id": "c1", "type": "commandExecution", "exitCode": 2, "aggregatedOutput": "alpha\nbeta"}}});
    assert_eq!(feed_codex(&[started, no_nl]), ["$ echo hi", "alpha", "beta", "[exit 2]"]);
}

#[test]
fn command_aggregated_output_is_deduplicated_against_streamed_output_delta() {
    let started = json!({"method": "item/started", "params": {"item": {"id": "c2", "type": "commandExecution", "command": "ls"}}});
    let delta_nl = json!({"method": "item/commandExecution/outputDelta", "params": {"itemId": "c2", "delta": "a.txt\n"}});
    let done = json!({"method": "item/completed", "params": {"item": {"id": "c2", "type": "commandExecution", "exitCode": 0, "aggregatedOutput": "a.txt\n"}}});
    assert_eq!(feed_codex(&[started.clone(), delta_nl, done.clone()]), ["$ ls", "a.txt", "[exit 0]"]);

    // Empty outputDelta must not suppress aggregatedOutput.
    let empty_delta = json!({"method": "item/commandExecution/outputDelta", "params": {"itemId": "c2", "delta": ""}});
    assert_eq!(feed_codex(&[started.clone(), empty_delta, done]), ["$ ls", "a.txt", "[exit 0]"]);

    // Missing, null, or empty aggregatedOutput emits only start and exit lines.
    for agg in [None, Some(Value::Null), Some(json!(""))] {
        let mut item = json!({"id": "c2", "type": "commandExecution", "exitCode": 0});
        if let Some(v) = agg {
            item["aggregatedOutput"] = v;
        }
        assert_eq!(feed_codex(&[started.clone(), json!({"method": "item/completed", "params": {"item": item}})]), ["$ ls", "[exit 0]"]);
    }
}

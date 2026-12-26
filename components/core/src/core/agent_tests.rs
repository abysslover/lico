//! The synthetic agent of a session, with a stand-in for the agent program: what the session knows when it is announced, and what becomes of a line sent to it.

use super::test_support::{scratch, shared};
use super::*;
use crate::session::Origin;
use std::path::Path;

/// A state whose agent is the stand-in `script` (a shell text), with the spawner of the host started once for this process.
fn with_agent(dir: &Path, script: &str, text: bool) -> Arc<Shared> {
    static SPAWNER: std::sync::Once = std::sync::Once::new();
    SPAWNER.call_once(init_spawner);
    let agent = dir.join("agent");
    lico_testkit::stand_in(&agent, &format!("#!/bin/sh\necho \"$@\" > \"$0.args\"\n{script}\n"));
    let mut shared = shared(dir);
    let cfg = &mut Arc::get_mut(&mut shared).unwrap().cfg;
    (cfg.agent, cfg.text) = (agent, text);
    shared
}

/// Waits until `done` says yes, for at most `ms` milliseconds: true when it did.
fn until(ms: u64, done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }
    done()
}

fn send(session: &Arc<Mutex<Session>>, request: &str) {
    let mut s = session.lock().unwrap();
    s.record_input(request, "hello", Origin::Person, crate::session::now_secs());
    s.input_tx.as_ref().expect("the agent takes lines").send(format!("I {request} 68656c6c6f")).unwrap();
}

#[test]
fn a_session_is_announced_when_its_first_lines_are_there_and_a_line_written_to_its_agent_is_submitted() {
    let dir = scratch("agent_lines");
    let shared = with_agent(&dir, "sleep 0.4\necho 'R 6f6e65'\necho 'R 74776f'\necho 'R 7468726565'\nwhile read -r line; do :; done", false);
    let from = Instant::now();
    let session = start_session(&shared, false, 5, 3, 8, true).unwrap();
    let took = from.elapsed();
    {
        let s = session.lock().unwrap();
        assert_eq!((s.next_seq, s.window_after(-1)), (3, vec![(0, b"one".to_vec()), (1, b"two".to_vec()), (2, b"three".to_vec())]), "its first lines are there before it is announced");
        assert!(s.state == State::Running && !s.text_mode && s.agent_pid != 0 && s.id.starts_with('s') && s.id.len() == 17);
    }
    assert!(took >= Duration::from_millis(300) && took < Duration::from_secs(10), "it was announced after {took:?}");
    assert!(shared.sessions.read().unwrap().iter().any(|s| Arc::ptr_eq(s, &session)));
    assert_eq!(std::fs::read_to_string(dir.join("agent.args")).unwrap().trim(), "--history 3 --rate 5 --payload 8 --stay");
    send(&session, "r1");
    send(&session, "r2");
    assert!(until(10_000, || session.lock().unwrap().input_state("r2") == Some(InputState::Submitted)), "a line the agent took is submitted");
    assert!(session.lock().unwrap().input_state("r1") == Some(InputState::Submitted), "and so is the one before it");
    session.lock().unwrap().stop_process(); // the stand-in started in this test, by the number the host kept of it
    assert!(until(10_000, || session.lock().unwrap().state == State::Exited), "an agent that ended is an exited session");
    assert!(session.lock().unwrap().input_tx.is_none(), "and takes no more lines");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_session_whose_agent_ends_at_once_is_announced_at_once_and_an_agent_of_text_says_text() {
    let dir = scratch("agent_text");
    let shared = with_agent(&dir, "echo 'R 6f6e65'", true);
    let from = Instant::now();
    let session = start_session(&shared, true, 0, 1000, 8, false).unwrap(); // it will never say the thousand lines it was asked for
    assert!(from.elapsed() < Duration::from_secs(10), "it was announced after {:?}", from.elapsed());
    let s = session.lock().unwrap();
    assert!(s.state == State::Exited && s.text_mode && s.producing && s.next_seq == 1);
    assert_eq!(std::fs::read_to_string(dir.join("agent.args")).unwrap().trim(), "--history 1000 --rate 0 --payload 8 --text");
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_line_that_could_not_be_written_to_the_agent_is_not_submitted() {
    // the start of a program in another test holds a copy of every pipe for a moment, and then somebody still "reads" this one
    if !crate::flags::tests::alone("core::agent_tests::a_line_that_could_not_be_written_to_the_agent_is_not_submitted") {
        return;
    }
    let dir = scratch("agent_deaf");
    let shared = with_agent(&dir, "exec 0<&-\necho 'R 6f6e65'\nexec sleep 3", false); // it closes its input, says so with a line, and stays
    let session = start_session(&shared, false, 0, 1, 8, false).unwrap();
    send(&session, "r1");
    assert!(!until(400, || session.lock().unwrap().input_state("r1") != Some(InputState::Accepted)), "the line was accepted and never written");
    session.lock().unwrap().stop_process();
    let _ = std::fs::remove_dir_all(&dir);
}

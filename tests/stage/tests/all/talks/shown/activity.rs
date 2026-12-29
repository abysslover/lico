//! A turn that is open shows that it is alive: since when it works, when the program last spoke, and whether it has been silent for too long. The person ends a turn and the session goes on, and
//! what the program runs in the background is counted.

use lico_stage::{claude_args, host, lines, new_session, received, wait_until, wait_upto, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

use crate::talks::common::{asked, input, seconds, valid, waiting};

/// A host of Claude and one session of it.
struct Works {
    run: Host,
    conn: Conn,
    session: String,
    generation: i64,
    folder: Folder,
}

/// `stall` is after how many seconds of silence a turn counts as stalled.
#[track_caller]
fn world(stall: Option<&str>, more: Value) -> Works {
    let folder = Folder::new();
    let start = Start::default().args(claude_args(&folder));
    let run = host(&folder, stall.into_iter().fold(start, |start, seconds| start.env("LICO_STALL_S", seconds)));
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "claude", more);
    Works { run, conn, session, generation, folder }
}

impl Works {
    #[track_caller]
    fn begin(&mut self, id: &str, words: &str) {
        self.conn.ok(input(&self.session, self.generation, id, words));
    }

    #[track_caller]
    fn now(&mut self) -> Value {
        self.conn.session(&self.session)
    }

    fn works(&mut self) -> bool {
        self.now()["activity"] == "working"
    }

    fn lines(&self) -> Vec<String> {
        lines(&self.run.log, &self.session)
    }

    fn count(&self, line: &str) -> usize {
        self.lines().iter().filter(|one| *one == line).count()
    }

    #[track_caller]
    fn completed(&self, turns: usize) {
        wait_until(|| self.count("[turn completed]") == turns);
    }

    /// The person stops the turn: the word the host answers with.
    #[track_caller]
    fn stop(&mut self) -> Value {
        valid(&mut self.conn, json!({"op": "session.interrupt", "session": self.session, "generation": self.generation}))["state"].clone()
    }
}

#[test]
fn a_turn_says_since_when_it_works_and_when_the_program_last_spoke_and_nothing_of_it_when_it_is_over() {
    let mut w = world(None, json!({}));
    let idle = w.now();
    assert!(idle["activity"] == "idle" && ["busy_since", "last_event_at", "stalled"].iter().all(|field| idle.get(field).is_none()), "{idle}");
    let before = seconds();
    w.begin("t", "quiet:12");
    wait_until(|| w.works());
    let now = w.now();
    let (since, spoke) = (now["busy_since"].as_u64().unwrap(), now["last_event_at"].as_u64().unwrap());
    assert!(before <= since && since <= seconds() && since <= spoke, "{now}");
    assert_eq!(now["stalled"], false, "a second of silence is thought");
    valid(&mut w.conn, json!({"op": "status"}));
    w.completed(1);
    let done = w.now();
    assert!(done["activity"] == "idle" && done.get("busy_since").is_none() && done.get("stalled").is_none(), "{done}");
}

#[test]
fn a_program_that_is_silent_for_the_time_of_a_stall_is_said_to_be_stalled_and_one_that_speaks_is_not() {
    // the host counts whole seconds: with 1 a program that writes ten times a second could look silent for one; with 2 it never does
    let mut w = world(Some("2"), json!({}));
    w.begin("t", "slow:32");
    wait_until(|| w.works());
    let begins = Instant::now();
    while begins.elapsed() < Duration::from_millis(2200) {
        assert_eq!(w.now()["stalled"], false, "it writes all the time");
        std::thread::sleep(Duration::from_millis(80));
    }
    w.completed(1);
    w.begin("u", "quiet:30");
    let stalled = wait_upto(Duration::from_secs(4), || Some(w.now()).filter(|now| now["stalled"] == true));
    assert!(stalled["activity"] == "working" && stalled["last_event_at"].as_u64() < Some(seconds()), "{stalled}");
    w.completed(2);
    assert!(w.now().get("stalled").is_none());
}

#[test]
fn a_session_that_waits_for_the_person_is_not_stalled() {
    let mut w = world(Some("1"), json!({"mode": "default"}));
    w.begin("t", "fixture");
    asked(&mut w.conn, &w.session);
    std::thread::sleep(Duration::from_millis(1600)); // longer than the time of a stall
    let now = w.now();
    assert!(!now["approvals"].as_array().unwrap().is_empty() && now["stalled"] == false, "{now}");
}

#[test]
fn a_turn_of_claude_is_stopped_what_was_written_meanwhile_is_answered_and_a_question_it_waited_with_is_gone() {
    let mut w = world(None, json!({}));
    assert_eq!(w.stop(), "idle", "nothing runs: no refusal, and nothing is sent");
    assert_eq!(w.conn.refused(json!({"op": "session.interrupt", "session": w.session, "generation": w.generation + 1})), "stale_generation");
    assert_eq!(w.conn.refused(json!({"op": "session.interrupt", "session": "nobody", "generation": 1})), "unknown_session");
    w.begin("a", "hang");
    wait_until(|| w.count("at work") == 1);
    w.begin("b", "slow:12"); // it waits behind the turn that runs
    assert_eq!(w.stop(), "stopping");
    wait_until(|| w.count("tick 2") == 1);
    assert!(w.works(), "what waited is being answered");
    w.completed(1);
    let record = w.lines();
    let place = |line: &str| record.iter().position(|one| one == line).unwrap_or_else(|| panic!("no {line}: {record:?}"));
    assert_eq!(w.count("[turn stopped]"), 1, "{record:?}");
    assert!(place("[turn stopped]") < place("tick 0"), "{record:?}");
    assert!(!record.iter().any(|line| ["[turn failed]", "[error]", "[account issue]"].iter().any(|begin| line.starts_with(begin))), "{record:?}");
    assert!(!w.works() && w.now().get("account_issue").is_none());

    // in the mode `auto` the host answers by itself; this one asks the person
    (w.session, w.generation) = new_session(&mut w.conn, "claude", json!({"mode": "default"}));
    w.begin("c", "askuser");
    asked(&mut w.conn, &w.session);
    assert_eq!(w.stop(), "stopping");
    wait_until(|| w.count("[turn stopped]") == 1);
    assert_eq!(waiting(&mut w.conn, &w.session), [Value::Null; 0]);
    assert!(!w.works());
}

#[test]
fn what_the_person_writes_reaches_a_turn_whose_command_runs_and_the_command_goes_on_in_the_background() {
    let mut w = world(None, json!({}));
    let moves = |w: &Works| std::fs::read_to_string(received(&w.folder, "claude")).unwrap().matches(r#""subtype":"background_tasks""#).count();
    w.begin("h", "hello");
    w.completed(1);
    assert_eq!(moves(&w), 0, "nothing ran when the words were sent");
    // once when the words are sent, and once more when a command begins while they wait
    for (n, (words, count)) in [("foreground", 1), ("foreground:late", 3)].into_iter().enumerate() {
        w.begin(&format!("f{n}"), words);
        wait_until(|| w.count("at work") == n + 1);
        w.begin(&format!("w{n}"), &format!("are you there {words}"));
        wait_until(|| w.count(&format!("echo: are you there {words}")) == 1);
        assert_eq!((moves(&w), &w.now()["background"]), (count, &json!(n + 1)), "{words}");
    }
}

#[test]
fn the_tasks_in_the_background_are_counted_until_the_program_says_that_they_ended_or_ends_itself() {
    let mut w = world(None, json!({}));
    assert!(w.now().get("background").is_none());
    w.begin("a", "bg:3");
    wait_until(|| w.now()["background"] == 3 && !w.works()); // the one the program keeps for itself is not counted
    let tasks = w.now()["background_tasks"].take();
    assert_eq!(tasks.as_array().unwrap().iter().map(|task| &task["what"]).collect::<Vec<_>>(), ["wait"; 3], "{tasks}");
    valid(&mut w.conn, json!({"op": "status"}));
    w.begin("b", "bg:0");
    wait_until(|| w.now().get("background").is_none());
    w.begin("c", "bg:1");
    wait_until(|| w.now()["background"] == 1);
    w.conn.ok(json!({"op": "session.close", "session": w.session, "generation": w.generation}));
    let now = w.now();
    assert!(now.get("background").is_none() && now.get("background_tasks").is_none(), "{now}");
    assert_eq!(w.conn.refused(json!({"op": "session.interrupt", "session": w.session, "generation": now["generation"]})), "session_disconnected");
}

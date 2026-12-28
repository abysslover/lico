//! The turns of Codex that nobody typed: the one that makes the conversation shorter, the one that begins when a command ends, the ones of a goal; and the effort that stays.

use lico_stage::proc::{signal, tree};
use lico_stage::{calls, host, lines, new_session, received, sent, texts_of, wait_for, wait_until, Conn, Folder, Host, Programs, Start};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

use crate::talks::common::{became, input, said, text, until_idle, until_said, valid};

/// A session of Codex and the person who writes to it.
struct Codex {
    folder: Folder,
    run: Host,
    conn: Conn,
    session: String,
    generation: i64,
}

impl Codex {
    #[track_caller]
    fn new(options: &[&str]) -> Codex {
        let folder = Folder::new();
        let run = host(&folder, Start::default().args(Programs::new().with(&folder, "codex", options).args(&folder)));
        let mut conn = run.conn();
        let (session, generation) = new_session(&mut conn, "codex", json!({}));
        Codex { folder, run, conn, session, generation }
    }

    #[track_caller]
    fn say(&mut self, id: &str, words: &str) {
        self.conn.ok(input(&self.session, self.generation, id, words));
    }

    #[track_caller]
    fn stop(&mut self) -> Value {
        self.conn.ok(json!({"op": "session.interrupt", "session": self.session, "generation": self.generation}))
    }

    /// The file `what` beside the log of the stand-in, which steers it.
    fn beside(&self, what: &str) -> PathBuf {
        PathBuf::from(format!("{}.{what}", received(&self.folder, "codex").display()))
    }

    #[track_caller]
    fn now(&mut self) -> Value {
        self.conn.session(&self.session)
    }

    fn lines(&self) -> Vec<String> {
        lines(&self.run.log, &self.session)
    }

    fn count(&self, begin: &str) -> usize {
        self.lines().iter().filter(|line| line.starts_with(begin)).count()
    }

    #[track_caller]
    fn became(&mut self, ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| became(&mut self.conn, &self.session, id)).collect()
    }

    /// The calls the host made whose names begin with one of `begins`.
    fn asked(&self, begins: &[&str]) -> Vec<String> {
        let name = |m: &Value| m["method"].as_str().filter(|name| begins.iter().any(|begin| name.starts_with(begin))).map(str::to_string);
        sent(&self.folder, "codex").iter().filter_map(name).collect()
    }
}

#[test]
fn a_shortening_waits_for_the_turn_that_runs_and_words_wait_for_the_shortening() {
    let mut codex = Codex::new(&[]);
    let slow = codex.beside("slow_compact");
    // Codex ends a turn that runs for a shortening, and takes no words into the turn that shortens
    codex.say("a", "hang");
    std::fs::write(&slow, "").unwrap();
    codex.say("b", "/compact");
    codex.say("c", "/compact");
    assert_eq!(codex.now()["compaction"], "waits");
    texts_of(&codex.run.log, &codex.session, "at work");
    codex.stop();
    wait_until(|| codex.now()["compaction"] == "runs");
    codex.say("d", "the next thing");
    std::thread::sleep(Duration::from_millis(300)); // it would come now
    assert_eq!(codex.asked(&["turn/", "thread/compact"]), ["turn/start", "turn/interrupt", "thread/compact/start"], "one for both, and no words into it");
    std::fs::remove_file(&slow).unwrap();
    texts_of(&codex.run.log, &codex.session, "echo: the next thing");
    wait_until(|| codex.now().get("compaction").is_none());
    assert_eq!(codex.became(&["b", "c", "d"]), ["observed"; 3]);
    assert_eq!(codex.count("[input refused]"), 0);

    // a session that waits says at once that it is made shorter
    std::fs::write(&slow, "").unwrap();
    codex.say("e", "/compact");
    assert_eq!(codex.now()["compaction"], "runs");
    std::fs::remove_file(&slow).unwrap();
    wait_until(|| codex.now().get("compaction").is_none());
    // and right behind words it waits for their turn, also when Codex has not said yet that it begins
    let program = tree(codex.conn.agent_pid(&codex.session));
    program.iter().for_each(|pid| signal(*pid, libc::SIGSTOP));
    codex.say("f", "slow:3");
    codex.say("g", "/compact");
    std::thread::sleep(Duration::from_millis(300)); // it would be asked now
    program.iter().for_each(|pid| signal(*pid, libc::SIGCONT));
    wait_until(|| codex.became(&["g"]) == ["observed"]);
    wait_until(|| said(&codex.run.log, &codex.session, "tick 2") && codex.now().get("compaction").is_none());
    assert_eq!(codex.count("[turn interrupted]"), 1, "only the turn the person stopped");
}

#[test]
fn the_end_of_a_command_that_codex_left_running_begins_its_next_turn_and_after_a_stop_it_does_not() {
    let mut codex = Codex::new(&[]);
    let end = codex.beside("end");
    let turns = |codex: &Codex| -> Vec<String> {
        let words = |p: &Value| p["input"].as_array().unwrap().iter().filter_map(|part| part["text"].as_str()).collect();
        calls(&codex.folder, "codex", "turn/start").iter().map(words).collect()
    };
    codex.say("a", "left");
    let now = wait_for(|| Some(codex.now()).filter(|now| now["background"] == 1));
    assert_eq!((&now["activity"], &now["waiting"], turns(&codex).len()), (&json!("idle"), &json!(true), 1), "{now}");
    std::fs::write(&end, "").unwrap();
    wait_until(|| turns(&codex).len() == 2);
    let told = turns(&codex).remove(1);
    let (head, words) = told.split_once('\n').unwrap();
    assert!(head.starts_with("[from lico | ") && head.ends_with(" | background]"), "{head}");
    assert_eq!(words, "The command you left running has ended: exit 3.\nCommand: make all\nIts output:\n    one\n    all made");
    until_idle(&mut codex.conn, &codex.session);
    let now = codex.now();
    assert!(now.get("background").is_none() && now.get("waiting").is_none(), "{now}");

    // the person stops the turn: what it left is counted until it ends, and its end wakes nobody
    std::fs::remove_file(&end).unwrap();
    codex.say("b", "left:hang");
    wait_until(|| codex.lines().iter().filter(|line| *line == "it runs").count() == 2);
    assert!(codex.now().get("waiting").is_none(), "it works");
    codex.stop();
    wait_until(|| codex.now()["background"] == 1);
    std::fs::write(&end, "").unwrap();
    wait_until(|| codex.now().get("background").is_none());
    codex.say("c", "after");
    texts_of(&codex.run.log, &codex.session, "echo: after");
    let all = turns(&codex);
    assert_eq!((all.len(), all[3].as_str()), (4, "after"), "{all:?}");
}

/// `/goal` is a call of the server of Codex and no word to the agent, which cannot take up a goal that the usage limit stopped. A conversation is opened with a sandbox that only reads, and a goal
/// at work would begin its first turn before the mode arrives: the host holds it for the opening.
#[test]
fn a_goal_is_set_taken_up_and_held_by_the_person_and_its_turns_have_the_mode_of_the_session() {
    let mut codex = Codex::new(&[]);
    let (end, stored) = (codex.beside("goal_end"), codex.beside("goal"));
    let turns = |codex: &Codex| -> Vec<String> { codex.lines().into_iter().filter(|line| line.starts_with("goal turn: ")).collect() };
    assert!(codex.now().get("goal").is_none());
    codex.say("a", "/goal");
    wait_until(|| codex.count("[goal] there is none") == 1);
    codex.say("b", "/goal a better picture");
    wait_until(|| turns(&codex).len() == 1);
    assert_eq!(turns(&codex), ["goal turn: dangerFullAccess medium: a better picture"]);
    assert_eq!(codex.now()["goal"], json!({"state": "active", "objective": "a better picture"}));
    valid(&mut codex.conn, json!({"op": "status"}));

    std::fs::write(&end, "usageLimited").unwrap();
    wait_until(|| codex.now()["goal"]["state"] == "usage" && codex.now()["activity"] == "idle");
    until_said(&codex.run.log, &codex.session, "the usage limit of the account was reached");
    codex.say("c", "/goal resume");
    wait_until(|| turns(&codex).len() == 2 && codex.now()["goal"]["state"] == "active");
    assert_eq!(codex.asked(&["turn/start", "turn/steer"]), [""; 0], "none of it went to the agent");
    assert_eq!(codex.became(&["a", "b", "c"]), ["observed"; 3]);
    // a stop by the person ends the work and not only the turn
    codex.stop();
    wait_until(|| codex.now()["goal"]["state"] == "paused" && codex.now()["activity"] == "idle");
    codex.say("d", "/goal resume");
    wait_until(|| turns(&codex).len() == 3);

    // closed while the goal is at work, and opened again
    codex.conn.ok(json!({"op": "session.close", "session": codex.session, "generation": codex.generation}));
    let kept: Value = serde_json::from_slice(&std::fs::read(&stored).unwrap()).unwrap();
    assert!(kept["status"] == "active" && codex.now().get("goal").is_none(), "{kept}");
    let resumed = codex.conn.ok(json!({"op": "session.resume", "session": codex.session, "generation": codex.generation}));
    codex.generation = resumed["generation"].as_i64().unwrap();
    wait_until(|| turns(&codex).len() == 4);
    assert!(turns(&codex)[3].starts_with("goal turn: dangerFullAccess"), "{:?}", turns(&codex));
    let asked = codex.asked(&["thread/"]);
    let opening = asked.iter().position(|name| name == "thread/resume").unwrap() - 2;
    assert_eq!(asked[opening..], ["thread/goal/get", "thread/goal/set", "thread/resume", "thread/settings/update", "thread/goal/set"]);
    std::fs::write(&end, "complete").unwrap();
    texts_of(&codex.run.log, &codex.session, "[goal] reached: a better picture");
    wait_until(|| codex.now().get("goal").is_none());
    codex.say("e", "/goal resume");
    wait_until(|| codex.count("[goal] there is none") == 2);
    assert_eq!((turns(&codex).len(), codex.became(&["e"])), (4, vec!["observed".to_string()]), "a goal that was reached is not begun anew");
    codex.say("f", "after");
    texts_of(&codex.run.log, &codex.session, "echo: after");
}

#[test]
fn persistent_is_an_effort_that_stays_for_the_session_and_a_goal_with_it_goes_to_the_agent_as_it_was_written() {
    let mut codex = Codex::new(&["--persistent"]);
    let choices = |codex: &mut Codex| codex.conn.ok(json!({"op": "session.choices", "session": codex.session}));
    let offers = |choices: &Value, what: &str| choices["commands"].as_array().is_some_and(|all| all.iter().any(|one| one["insert"] == what));
    let offered = wait_for(|| Some(choices(&mut codex)).filter(|c| offers(c, "/persistent")));
    assert!(offers(&offered, "/goal") && offers(&offered, "/compact"), "{offered}");
    codex.say("a", "/persistence");
    wait_until(|| codex.lines().iter().any(|line| line.starts_with("[persistent] this model does not have") && line.contains("sim-long")));
    codex.conn.ok(json!({"op": "session.choose", "session": codex.session, "generation": codex.generation, "model": "sim-long"}));
    codex.say("b", "/persistence");
    wait_until(|| codex.count("[persistent] on (sim-long persistent)") == 1);
    assert_eq!(choices(&mut codex)["effort"], "persistent");
    codex.say("c", "/goal draw it well");
    texts_of(&codex.run.log, &codex.session, "echo: /goal draw it well");
    let turn = calls(&codex.folder, "codex", "turn/start").pop().unwrap();
    assert_eq!((text(&turn["model"]), text(&turn["effort"])), ("sim-long", "persistent"));
    codex.say("d", "/persistent off");
    texts_of(&codex.run.log, &codex.session, "[persistent] off (effort medium)");
    assert_eq!(choices(&mut codex)["effort"], "medium");
}

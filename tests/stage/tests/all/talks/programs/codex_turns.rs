//! The turns of Codex that nobody typed: the one that makes the conversation shorter, the one that begins when a command ends, the ones of a goal; the effort that stays; and the
//! agents of Codex, each a thread of its own in the same program (M36-P05).

use lico_stage::flows::three_programs;
use lico_stage::proc::{signal, tree};
use lico_stage::{calls, host, lines, new_session, received, said_by_the_person, sent, texts_of, wait_for, wait_until, Conn, Folder, Host, Programs, Start};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::talks::common::{answer, asked, became, begins_anew, generation_of, input, mode, replies, said, text, until_idle, until_said, valid};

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
        let programs = Programs::new().with(&folder, "codex", options).args(&folder);
        Codex::with(folder, programs, json!({}))
    }

    #[track_caller]
    fn with(folder: Folder, programs: Vec<std::ffi::OsString>, more: Value) -> Codex {
        let run = host(&folder, Start::default().args(programs));
        let mut conn = run.conn();
        let (session, generation) = new_session(&mut conn, "codex", more);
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

    /// What the host itself told the agent, each with the thread it was told to: the turns it began, then the words it put into one that ran.
    fn told(&self) -> Vec<(String, String)> {
        let words = |p: &Value| p["input"].as_array().unwrap().iter().filter_map(|part| part["text"].as_str()).collect::<String>();
        let of = |method: &str| calls(&self.folder, "codex", method).iter().map(|p| (text(&p["threadId"]).to_string(), words(p))).filter(|(_, words)| words.contains("[from lico | ")).collect::<Vec<_>>();
        [of("turn/start"), of("turn/steer")].concat()
    }

    /// The agent `name` ends its turn as `status`.
    fn agent_ends(&self, name: &str, status: &str) {
        put(&self.beside(&format!("{name}_end")), status);
    }

    /// The turn that goes on beside an agent ends, after so many more answers of its model.
    fn turn_ends(&self, answers: &str) {
        put(&self.beside("turn_end"), answers);
    }

    /// The answers of agents that stand on the disk for the session.
    fn on_the_disk(&self) -> PathBuf {
        self.folder.join("agent_answers").join(&self.session)
    }
}

/// The whole file in one step: the stand-in looks at it at any moment.
fn put(at: &Path, words: &str) {
    let next = at.with_extension("next");
    std::fs::write(&next, words).unwrap();
    std::fs::rename(&next, at).unwrap();
}

/// Time in which something that must not happen would have happened.
fn a_moment() {
    std::thread::sleep(Duration::from_millis(300));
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

#[test]
fn the_end_of_an_agents_turn_is_not_the_end_of_the_turn_and_answers_no_other_session() {
    let mut codex = Codex::new(&[]);
    let (asks, _) = new_session(&mut codex.conn, "codex", json!({}));
    let call = codex.conn.ok(json!({"op": "call.start", "from": asks, "to": codex.session, "text": "agent:one:hang"}))["call"]["call_id"].take();
    texts_of(&codex.run.log, &codex.session, "one works");
    wait_until(|| codex.now()["background"] == 1);
    let now = codex.now();
    assert_eq!((&now["activity"], &now["background_tasks"][0]["what"], &now["background_tasks"][0]["kind"]), (&json!("working"), &json!("agent one"), &json!("agent")), "{now}");
    assert!(now.get("goal").is_none() && now["context"]["used"] != 260_000, "the goal and the size of the agent are its own: {now}");

    codex.agent_ends("one", "completed");
    wait_until(|| codex.now().get("background").is_none());
    a_moment();
    let now = codex.now();
    assert_eq!((&now["activity"], codex.count("[turn completed]"), replies(&mut codex.conn, &call).len()), (&json!("working"), 0, 0), "the turn goes on: {now}");
    codex.turn_ends("2");
    until_idle(&mut codex.conn, &codex.session);
    wait_until(|| !replies(&mut codex.conn, &call).is_empty());
    let answers = json!(replies(&mut codex.conn, &call)).to_string();
    assert!(answers.contains("one works") && !answers.contains("words of the agent") && !answers.contains("answer of one"), "{answers}");
    let lines = codex.lines();
    for of_the_agent in ["words of the agent", "look around", "what it saw", "trouble of the agent", "of the agent", "[exit"] {
        assert!(!lines.iter().any(|line| line.contains(of_the_agent)), "{of_the_agent} is in {lines:?}");
    }
    let signs: Vec<&String> = lines.iter().filter(|line| line.starts_with("[background]") || line.starts_with("[turn ")).collect();
    assert_eq!(signs, ["[turn started]", "[background] agent one: began", "[background] agent one: has ended", "[turn completed]"]);
    // the model was asked twice since: it has read the answer (the order of the real program: a request is counted when the tools of its answer have ended, so an agent it waited for comes before two counts)
    a_moment();
    assert_eq!((codex.told(), codex.on_the_disk().exists()), (vec![], false));
    // beside an agent, words of the person reach the turn that runs, which has its own number
    codex.say("a", "agent:two:hang");
    texts_of(&codex.run.log, &codex.session, "two works");
    codex.say("b", "and this");
    until_said(&codex.run.log, &codex.session, "steer: and this");
    assert_eq!((codex.became(&["b"]), codex.count("[input refused]")), (vec!["observed".to_string()], 0));
}

#[test]
fn an_answer_of_an_agent_is_told_once_and_is_on_the_disk_until_then() {
    let mut codex = Codex::new(&[]);
    // it ends while the turn runs, and the model answers once more: that answer may have been asked for before
    codex.say("a", "agent:one:hang");
    texts_of(&codex.run.log, &codex.session, "one works");
    codex.agent_ends("one", "completed");
    wait_until(|| codex.on_the_disk().exists());
    assert_eq!((mode(&codex.on_the_disk()), mode(codex.on_the_disk().parent().unwrap())), (0o600, 0o700));
    assert!(std::fs::read_to_string(codex.on_the_disk()).unwrap().contains("the answer of one\\nin two lines"));
    assert_eq!(codex.told(), [], "it may still be read in this turn");
    codex.turn_ends("1");
    wait_until(|| codex.told().len() == 1);
    let (_, words) = codex.told().remove(0);
    let (head, words) = words.split_once('\n').unwrap();
    assert!(head.starts_with("[from lico | ") && head.ends_with(" | agent one]"), "{head}");
    assert_eq!(words, "The agent one has ended. Its answer:\n    the answer of one\n    in two lines\n(Codex may show it to you once more: it is the same answer.)");
    wait_until(|| !codex.on_the_disk().exists());

    // beside no turn it is told at once; one that failed is told as failed, and one that was stopped is not told
    for (at, (name, status)) in [("two", "completed"), ("three:early", "failed"), ("four", "interrupted")].into_iter().enumerate() {
        until_idle(&mut codex.conn, &codex.session);
        codex.say(&format!("n{at}"), &format!("agent:{name}"));
        let now = wait_for(|| Some(codex.now()).filter(|now| now["background"] == 1 && now["activity"] == "idle"));
        assert_eq!(now["waiting"], true, "{now}");
        codex.agent_ends(name.split(':').next().unwrap(), status);
        wait_until(|| codex.now().get("background").is_none());
        if status == "interrupted" {
            a_moment();
        }
        wait_until(|| codex.told().len() == (2 + at).min(3));
    }
    let told = codex.told();
    assert!(told[1].1.contains("The agent two has ended. Its answer:") && told[2].1.contains("The agent three did not come to its end (failed):\n    the answer of three"), "{told:?}");

    // a session that is deleted leaves none
    until_idle(&mut codex.conn, &codex.session);
    codex.say("last", "agent:five:hang");
    texts_of(&codex.run.log, &codex.session, "five works");
    codex.agent_ends("five", "completed");
    wait_until(|| codex.on_the_disk().exists());
    codex.conn.ok(json!({"op": "session.purge", "session": codex.session, "generation": codex.generation}));
    wait_until(|| !codex.on_the_disk().exists());
}

#[test]
fn an_answer_waits_when_the_person_stopped_the_turn_and_over_a_lost_program() {
    let folder = Folder::new();
    let programs = Programs::new().with(&folder, "codex", &[]).args(&folder);
    let mut codex = Codex::with(folder, programs.clone(), json!({}));
    codex.say("a", "agent:one:hang");
    texts_of(&codex.run.log, &codex.session, "one works");
    codex.stop();
    until_idle(&mut codex.conn, &codex.session);
    assert_eq!(codex.now()["background"], 1, "a stop of the turn does not stop its agent");
    codex.agent_ends("one", "completed");
    wait_until(|| codex.on_the_disk().exists());
    a_moment();
    assert_eq!((codex.told(), &codex.now()["activity"]), (vec![], &json!("idle")), "the person stopped it: nothing begins by itself");

    // the host ends and with it the program, whose mailbox held the answer
    codex.run.stop();
    codex.run = host(&codex.folder, Start::default().args(programs));
    codex.conn = codex.run.conn();
    let generation = generation_of(&mut codex.conn, &codex.session);
    codex.generation = codex.conn.ok(json!({"op": "session.resume", "session": codex.session, "generation": generation}))["generation"].as_i64().unwrap();
    a_moment();
    assert_eq!((codex.told(), codex.on_the_disk().exists()), (vec![], true), "opening the session again is no word of the person to the agent");
    codex.say("b", "after");
    texts_of(&codex.run.log, &codex.session, "echo: after");
    wait_until(|| !codex.on_the_disk().exists());
    until_idle(&mut codex.conn, &codex.session);
    let told = codex.told();
    assert!(told[0].1.contains("The agent one has ended. Its answer:\n    the answer of one") && !told[0].1.contains("once more"), "{told:?}");
    // (words for a turn that ended before they came are refused, and begin a turn of their own)
    assert_eq!(["echo: [from lico", "steer: [from lico"].map(|begin| codex.count(begin)).iter().sum::<usize>(), 1, "{:?}", codex.lines());
}

#[test]
fn an_agent_and_a_command_of_the_conversation_before_tell_the_new_one_what_came_of_them_also_in_the_middle_of_its_turn() {
    let mut codex = Codex::new(&[]);
    codex.say("a", "agent:one");
    codex.say("l", "left");
    wait_until(|| codex.now()["background"] == 2 && codex.now()["activity"] == "idle");
    codex.say("b", "tokens:301000:10:301000:1050000"); // nearly full: the conversation goes on in an empty context by itself
    wait_until(|| codex.lines().iter().any(begins_anew));
    a_moment();
    assert_eq!(codex.now()["background"], 2, "both work on");
    codex.say("next", "go on"); // (it carries the end of the conversation before)
    until_said(&codex.run.log, &codex.session, "echo: [from lico");
    until_idle(&mut codex.conn, &codex.session);
    codex.say("c", "hang");
    texts_of(&codex.run.log, &codex.session, "at work");
    codex.agent_ends("one", "completed");
    put(&codex.beside("end"), "");
    let told = |codex: &Codex| codex.told().into_iter().filter(|(_, words)| words.contains("has ended")).collect::<Vec<_>>();
    wait_until(|| told(&codex).len() == 2 && !codex.on_the_disk().exists());
    assert_eq!((codex.now().get("background"), &codex.now()["activity"]), (None, &json!("working")));
    let (all, words) = (told(&codex), json!(told(&codex)).to_string());
    assert!(all.iter().all(|(thread, _)| thread == "th-2") && words.contains("The command you left running has ended: exit 3.") && words.contains("The agent one has ended. Its answer:"), "{words}");
    codex.stop();
    until_idle(&mut codex.conn, &codex.session);
    a_moment();
    assert_eq!(told(&codex).len(), 2, "each once");

    // one that ends in the turn that fills the conversation wakes nobody in it: it is told where the work goes on
    codex.say("d", "agent:two:hang");
    texts_of(&codex.run.log, &codex.session, "two works");
    codex.agent_ends("two", "completed");
    wait_until(|| codex.on_the_disk().exists());
    codex.turn_ends("1:301000");
    until_said(&codex.run.log, &codex.session, "[background] agent two: the answer is kept and not told yet, because the conversation is over your limit");
    wait_until(|| told(&codex).len() == 3 && !codex.on_the_disk().exists());
    let (thread, words) = told(&codex).into_iter().find(|(_, words)| words.contains("agent two has ended")).unwrap(); // (nothing ran any more, so a new program was started, which counts from one)
    assert!(thread == "th-1" && words.contains("[end of the hand-over]") && !words.contains("once more"), "{thread}: {words}");
}

#[test]
fn an_agent_asks_the_person_and_an_unknown_thread_holds_nothing_up() {
    let folder = Folder::new();
    let programs = Programs::new().with(&folder, "codex", &[]).args(&folder);
    let mut codex = Codex::with(folder, programs, json!({"mode": "default"}));
    codex.say("a", "agent:one:hang:asks");
    let card = asked(&mut codex.conn, &codex.session).remove(0);
    assert_eq!(card["prompt"], "agent one: run: make it");
    codex.conn.ok(answer(&codex.session, codex.generation, &card["approval_id"], "allow"));
    until_said(&codex.run.log, &codex.session, "one was told: \"accept\"");
    // what this client does not support is refused in the thread that asks, so that it does not wait
    let refused = |codex: &Codex| sent(&codex.folder, "codex").iter().filter(|m| m["id"] == 9200 && m["error"]["code"] == -32601).count();
    wait_until(|| refused(&codex) == 1);
    codex.agent_ends("one", "completed");
    codex.turn_ends("2");
    until_idle(&mut codex.conn, &codex.session);

    // nobody says what the thread is: it asks all the same, and otherwise it changes nothing
    codex.say("b", "agent:two:hang:asks:unknown");
    let card = asked(&mut codex.conn, &codex.session).remove(0);
    assert_eq!(card["prompt"], "an agent: run: make it");
    codex.conn.ok(answer(&codex.session, codex.generation, &card["approval_id"], "deny"));
    until_said(&codex.run.log, &codex.session, "two was told: \"decline\"");
    assert!(codex.now().get("background").is_none() && codex.now()["activity"] == "working");
    codex.agent_ends("two", "completed");
    a_moment();
    assert_eq!((codex.now()["activity"].clone(), codex.on_the_disk().exists()), (json!("working"), false));
    codex.turn_ends("0");
    until_idle(&mut codex.conn, &codex.session);
    // also one that never ends
    codex.say("c", "agent:three:unknown");
    texts_of(&codex.run.log, &codex.session, "three works");
    until_idle(&mut codex.conn, &codex.session);
    codex.say("d", "after");
    texts_of(&codex.run.log, &codex.session, "echo: after");
    assert_eq!((codex.told(), codex.count("[background]")), (vec![], 2), "the two signs of the first");
}

#[test]
fn an_answer_goes_along_into_another_program() {
    let folder = Folder::new();
    let (programs, project) = (three_programs(&folder, "yes"), folder.folder("work").canonicalize().unwrap());
    let mut codex = Codex::with(folder, programs, json!({"cwd": project}));
    codex.say("a", "agent:one:hang");
    texts_of(&codex.run.log, &codex.session, "one works");
    codex.agent_ends("one", "completed");
    wait_until(|| codex.on_the_disk().exists());
    let new = codex.conn.ok(json!({"op": "session.renew", "session": codex.session, "generation": codex.generation, "kind": "claude"}));
    let new = text(&new["session"]);
    until_said(&codex.run.log, new, "    the answer of one");
    let told = said_by_the_person(&codex.folder).iter().map(|words| words.matches("The agent one has ended. Its answer:").count()).sum::<usize>();
    assert_eq!((told, codex.on_the_disk().exists()), (1, false));
}

#[test]
fn a_turn_that_was_stopped_and_a_shortening_do_not_count_as_reading_an_answer() {
    let mut codex = Codex::new(&[]);
    // the stopped turn counts what it had asked, and the first request of the next turn does not read the mailbox
    codex.say("a", "agent:one:hang");
    texts_of(&codex.run.log, &codex.session, "one works");
    codex.agent_ends("one", "completed");
    wait_until(|| codex.on_the_disk().exists());
    codex.stop();
    until_idle(&mut codex.conn, &codex.session);
    a_moment();
    assert_eq!((codex.told(), codex.on_the_disk().exists()), (vec![], true));
    codex.say("b", "tokens:1:1:2:272000");
    wait_until(|| codex.told().len() == 1 && !codex.on_the_disk().exists());
    // a turn with one request, and then the one that makes the conversation shorter: it counts three times and reads nothing
    until_idle(&mut codex.conn, &codex.session);
    codex.say("c", "agent:two:hang");
    texts_of(&codex.run.log, &codex.session, "two works");
    codex.say("d", "/compact");
    codex.agent_ends("two", "completed");
    wait_until(|| codex.on_the_disk().exists());
    codex.turn_ends("1");
    wait_until(|| codex.told().len() == 2 && !codex.on_the_disk().exists());
    let told = codex.told();
    assert!(told[0].1.contains("The agent one has ended") && told[1].1.contains("The agent two has ended"), "{told:?}");
    let all = codex.asked(&["turn/start", "thread/compact"]);
    assert_eq!(all[all.len() - 3..], ["turn/start", "thread/compact/start", "turn/start"], "told after the shortening");
}

#[test]
fn what_the_program_threw_away_with_a_stopped_turn_is_told_again() {
    let mut codex = Codex::new(&[]);
    codex.say("a", "agent:one");
    codex.say("l", "left");
    wait_until(|| codex.now()["background"] == 2 && codex.now()["activity"] == "idle");
    codex.say("b", "tokens:301000:10:301000:1050000");
    wait_until(|| codex.lines().iter().any(begins_anew));
    codex.say("next", "go on");
    until_said(&codex.run.log, &codex.session, "echo: [from lico");
    until_idle(&mut codex.conn, &codex.session);
    codex.say("c", "hang");
    texts_of(&codex.run.log, &codex.session, "at work");
    // both are put into the turn that runs, and the program has said yes to both: the model has neither
    let slow = codex.beside("slow_steer");
    put(&slow, "");
    codex.agent_ends("one", "completed");
    put(&codex.beside("end"), "");
    let (of_the_agent, of_the_command) = ("The agent one has ended. Its answer:", "The command you left running has ended: exit 3.");
    wait_until(|| { let told = json!(codex.told()).to_string(); told.contains(of_the_agent) && told.contains(of_the_command) });
    // (the stand-in says the words that reached its model)
    let read = |codex: &Codex| [of_the_agent, of_the_command].map(|words| codex.lines().iter().filter(|line| *line == words).count());
    a_moment();
    assert_eq!((read(&codex), codex.on_the_disk().exists()), ([0, 0], true), "it is kept until the model has it");
    codex.stop();
    wait_until(|| codex.count("[turn interrupted]") == 1);
    std::fs::remove_file(&slow).unwrap();
    wait_until(|| read(&codex) == [1, 1] && !codex.on_the_disk().exists());
    until_idle(&mut codex.conn, &codex.session);
    a_moment();
    assert_eq!(read(&codex), [1, 1], "each once");
}
#[test]
fn the_answer_of_an_agents_agent_is_told_when_the_agent_is_over() {
    let mut codex = Codex::new(&[]);
    codex.say("a", "agent:one:hang:sub");
    wait_until(|| codex.now()["background"] == 2);
    codex.agent_ends("one", "completed");
    wait_until(|| codex.now()["background"] == 1);
    codex.agent_ends("one_sub", "completed");
    wait_until(|| codex.told().len() == 1);
    assert_eq!(codex.now()["activity"], "working", "nobody reads it, so it is told in the turn that runs");
    let told = codex.told().remove(0).1;
    assert!(told.contains("The agent one/sub has ended. Its answer:\n    the answer of one/sub") && !told.contains("agent one has"), "{told}");
    codex.turn_ends("2");
    until_idle(&mut codex.conn, &codex.session);
    wait_until(|| !codex.on_the_disk().exists());
    assert_eq!(codex.told().len(), 1, "the answer of the first was read");
}

#[test]
fn a_line_without_an_end_stands_above_the_new_conversation() {
    let mut codex = Codex::new(&[]);
    codex.say("a", "left:part");
    wait_until(|| codex.now()["background"] == 1 && codex.now()["activity"] == "idle");
    codex.say("b", "tokens:301000:10:301000:1050000");
    wait_until(|| codex.lines().iter().any(begins_anew));
    let lines = codex.lines();
    let at = |what: &str| lines.iter().position(|line| line == what);
    assert!(at("no end yet").is_some_and(|line| at("all of it") < Some(line) && line < lines.iter().position(begins_anew).unwrap()), "{lines:?}");
}

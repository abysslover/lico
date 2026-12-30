//! A session of agy that holds something goes on in its program and in its conversation, which is made short (M36-P08): `/compact` goes in, also into an open turn, the sign is a new step `CHECKPOINT` of the transcript,
//! and the hand-over is the next message. The stand-in does it as agy 1.6.5 was measured to (`stand_in/agy/shorter.rs`).

use lico_stage::flows::{says, three_programs};
use lico_stage::{host, lines, new_session, proc, wait_until, wait_upto, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::time::Duration;

use super::stays::{LONG, SHORT};
use crate::host::host_replacement::{fnv, older_build, try_status};
use crate::talks::common::{answer, asked, begins_anew, generation_of, input, kept_of, known, place, tells, text, until_idle, until_said, valid};

struct Agy {
    folder: Folder,
    run: Host,
    conn: Conn,
    session: String,
    first: String,
}

impl Agy {
    /// A session that has answered once and does `work` now, which the program has begun on.
    #[track_caller]
    fn with(work: &str, patience: &str) -> Agy {
        let folder = Folder::new();
        let project = place(&folder, "work");
        let run = host(&folder, Start::default().args(three_programs(&folder, "yes")).env("LICO_EMPTIES_MS", patience));
        let mut conn = run.conn();
        let (session, generation) = new_session(&mut conn, "agy", json!({"cwd": project, "name": "writer", "mode": if work == "permission" { "default" } else { "auto" }}));
        says(&mut conn, &session, generation, "fix the build");
        until_said(&run.log, &session, "echo: fix the build");
        until_idle(&mut conn, &session);
        let first = known(&folder, &session);
        let mut all = Agy { folder, run, conn, session, first };
        all.does(work);
        all
    }

    fn does(&mut self, work: &str) {
        if work.is_empty() { return; }
        self.says(work);
        match work {
            "stall" => drop(until_said(&self.run.log, &self.session, "stalling")),
            "permission" => drop(asked(&mut self.conn, &self.session)),
            _ if work.starts_with("background") => wait_until(|| self.now()["background"] == 1),
            _ => until_idle(&mut self.conn, &self.session),
        }
    }

    fn says(&mut self, words: &str) { tells(&mut self.conn, &self.session, words); }

    fn now(&mut self) -> Value { self.conn.session(&self.session) }

    fn sets(&self, file: &str) { std::fs::write(self.folder.join(&format!("agy_received.txt.{file}")), "").unwrap(); }

    fn takes_away(&self, file: &str) { std::fs::remove_file(self.folder.join(&format!("agy_received.txt.{file}"))).unwrap(); }

    fn request(&mut self) -> Value { json!({"op": "session.renew", "session": self.session, "generation": generation_of(&mut self.conn, &self.session)}) }

    /// The reply to a press that is taken.
    #[track_caller]
    fn press(&mut self) -> Value {
        let request = self.request();
        valid(&mut self.conn, request)
    }

    /// A press while the program does not begin on `/compact`; what is done `meanwhile` is done after it was given that.
    fn press_meanwhile(&mut self, meanwhile: impl FnOnce(&mut Agy)) -> Value {
        self.sets("deaf");
        let request = self.request();
        let mut other = self.run.conn();
        other.send(&request);
        wait_until(|| self.compacts() == 1);
        meanwhile(self);
        other.read()
    }

    #[track_caller]
    fn gives(&mut self, id: &str, words: &str) {
        let generation = generation_of(&mut self.conn, &self.session);
        self.conn.ok(input(&self.session, generation, id, words));
    }

    fn received(&self) -> Vec<Value> { std::fs::read_to_string(self.folder.join("agy_received.txt")).unwrap().lines().filter_map(|line| serde_json::from_str(line).ok()).collect() }

    /// What the program was told, each prompt.
    fn prompts(&self) -> Vec<String> {
        let words = |prompt: &Value| prompt.as_array().unwrap().iter().filter_map(|block| block["text"].as_str()).collect();
        self.received().iter().filter(|m| m["method"] == "session/prompt").map(|m| words(&m["params"]["prompt"])).collect()
    }

    fn compacts(&self) -> usize { self.prompts().iter().filter(|text| text.starts_with("/compact")).count() }

    fn starts(&self) -> usize { self.received().iter().filter(|m| m["argv"].is_array()).count() }

    fn record(&self) -> Vec<String> { lines(&self.run.log, &self.session) }

    fn waits_on_the_disk(&self) -> bool { self.folder.join("openings").join(&self.session).exists() }

    /// The prompts behind the `/compact`, of which there was one, when the last of them holds `last`.
    #[track_caller]
    fn goes_on_with(&self, last: &str) -> Vec<String> {
        let behind = || { let all = self.prompts(); let at = all.iter().position(|text| text.starts_with("/compact")).unwrap_or(all.len()); all.into_iter().skip(at + 1).collect::<Vec<_>>() };
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while !behind().last().is_some_and(|text| text.contains(last)) {
            assert!(std::time::Instant::now() < until, "{last}: {:?} {:?}", self.prompts(), self.record());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(self.compacts(), 1);
        behind()
    }

    /// The last prompt holds `words`.
    #[track_caller]
    fn hears(&self, words: &str) {
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while !self.prompts().last().is_some_and(|text| text.contains(words)) {
            assert!(std::time::Instant::now() < until, "{words}: {:?} {:?}", self.prompts(), self.record());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The same program, the same conversation, one new context, and nobody was told of a stop or a failure.
    #[track_caller]
    fn is_well(&mut self) {
        let record = self.record();
        assert_eq!((self.starts(), kept_of(&self.folder, &self.session)), (1, (Some(self.first.clone()), vec![])), "{record:?}");
        let begins: Vec<_> = record.iter().filter(|line| begins_anew(line)).collect();
        assert!(begins.len() == 1 && begins[0].contains("in a short context, in the same program"), "{record:?}");
        for bad in ["[turn stopped]", "[turn failed]", "[error]", "[not compacted]", "[compacted]", "[provider disconnected]"] { assert!(!record.iter().any(|line| line.starts_with(bad)), "{bad}: {record:?}"); }
        assert!(self.now()["renewal"] != "late" && self.now()["not_shortened"].is_null());
    }

    /// Nothing was changed, and that is what the record and the row say.
    #[track_caller]
    fn is_as_it_was(&mut self) {
        let record = self.record();
        assert_eq!((self.starts(), kept_of(&self.folder, &self.session)), (1, (Some(self.first.clone()), vec![])), "{record:?}");
        assert!(!self.waits_on_the_disk() && !record.iter().any(|line| begins_anew(line) || line.starts_with("[compacted]")), "{record:?}");
    }
}

const WORDS: &str = "goes on here in a short context, as the person chose.";
const GOES_ON: &str = "Go on with the work from where it stopped.";
const WAITS: &str = "Nothing was stopped: what you run in the background goes on.";

#[test]
fn a_command_in_the_background_goes_on_and_what_waited_comes_behind_the_hand_over_in_its_order() {
    let mut all = Agy::with("background", LONG);
    let generation = generation_of(&mut all.conn, &all.session);
    let reply = all.press_meanwhile(|all| {
        assert_eq!(all.now()["renewal"], "stays");
        for (id, words) in [("w1", "the first"), ("w2", "/compact"), ("w3", "the second")] { all.gives(id, words); }
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(all.prompts().len(), 3, "nothing goes in before it is known: {:?}", all.prompts());
        all.takes_away("deaf");
    });
    assert_eq!((&reply["ok"], reply["generation"].as_i64(), &reply["late"]), (&json!(1), Some(generation), &Value::Null), "{reply}");
    let told = all.goes_on_with("the second");
    assert!(told.len() == 3 && told[0].contains(WORDS) && told[0].contains("make all") && told[0].contains(WAITS) && told[1] == "the first" && told[2] == "the second", "{told:?}");
    wait_until(|| all.now()["background"] == 1); // it runs on
    all.sets("end");
    until_said(&all.run.log, &all.session, "released");
    until_idle(&mut all.conn, &all.session);
    all.is_well();
    assert!(!all.waits_on_the_disk() && all.record().iter().any(|line| line.starts_with("[not sent] /compact")));
    assert_eq!(all.record().iter().filter(|line| line.starts_with("[turn completed]")).count(), 2, "it was one turn: {:?}", all.record());
}

#[test]
fn a_turn_that_works_is_not_cut_and_the_answer_that_it_owes_comes_from_its_end() {
    let mut all = Agy::with("", LONG);
    let (asks, _) = new_session(&mut all.conn, "claude", json!({"cwd": place(&all.folder, "work"), "name": "asks"}));
    let call = all.conn.ok(json!({"op": "call.start", "from": asks, "to": all.session, "text": "stall"}))["call"]["call_id"].take();
    until_said(&all.run.log, &all.session, "stalling");
    let (later, _) = new_session(&mut all.conn, "claude", json!({"cwd": place(&all.folder, "work"), "name": "later"}));
    let mut behind = Value::Null;
    all.press_meanwhile(|all| {
        behind = all.conn.ok(json!({"op": "call.start", "from": later, "to": all.session, "text": "what is behind"}))["call"]["call_id"].take();
        all.takes_away("deaf");
    });
    let told = all.goes_on_with(GOES_ON);
    assert!(told.len() == 1 && told[0].contains(WORDS) && told[0].contains("The earlier requests that still stand above this are done, unless the words here say otherwise.") && !told[0].contains("Lico stopped your work"), "{told:?}");
    let replies = |conn: &mut Conn| crate::talks::common::replies(conn, &call);
    std::thread::sleep(Duration::from_millis(200));
    assert!(replies(&mut all.conn).is_empty() && all.now()["activity"] == "working", "neither the /compact nor the hand-over answers it");
    all.sets("end");
    wait_until(|| replies(&mut all.conn).len() == 1);
    assert!(replies(&mut all.conn)[0].to_string().contains("released"));
    wait_until(|| !crate::talks::common::replies(&mut all.conn, &behind).is_empty());
    let answer = crate::talks::common::replies(&mut all.conn, &behind)[0].to_string();
    assert!(answer.contains("what is behind") && !answer.contains("released"), "who asked meanwhile is answered from a turn of its own: {answer}");
    until_idle(&mut all.conn, &all.session);
    all.is_well();
}

#[test]
fn with_no_turn_the_hand_over_goes_at_once_when_something_runs_and_else_stands_before_the_next_message() {
    let mut all = Agy::with("leaves:Run schedule", LONG);
    all.press();
    let told = all.goes_on_with(WAITS);
    assert!(told.len() == 1 && told[0].contains(WORDS), "{told:?}");
    until_idle(&mut all.conn, &all.session);
    all.is_well();
    // a sub-agent that may have ended: nobody is woken for it
    let mut all = Agy::with("helper", LONG);
    all.press();
    std::thread::sleep(Duration::from_millis(200));
    assert!(all.compacts() == 1 && all.waits_on_the_disk() && all.now()["activity"] == "idle", "{:?}", all.prompts());
    all.says("what is next");
    let told = all.goes_on_with("what is next");
    assert!(told.len() == 1 && told[0].contains(WORDS) && told[0].ends_with("[end of the hand-over]\n\nwhat is next"), "{told:?}");
    until_idle(&mut all.conn, &all.session);
    all.is_well();
    wait_until(|| !all.waits_on_the_disk());
}

#[test]
fn a_conversation_that_cannot_be_made_short_is_left_as_it_was_with_all_its_work_and_everybody_is_told() {
    let mut all = Agy::with("background", LONG);
    all.sets("no_summary");
    let request = all.request();
    let mut other = all.run.conn();
    all.sets("deaf");
    other.send(&request);
    wait_until(|| all.compacts() == 1);
    all.gives("w1", "the first");
    all.takes_away("deaf");
    let reply = other.read();
    assert_eq!(reply["error"], "not_shortened", "{reply}");
    let told = all.goes_on_with("the first");
    assert!(told.len() == 2 && told[0].contains("| go on]\n") && !told[0].contains(WORDS), "{told:?}");
    let record = until_said(&all.run.log, &all.session, "[not compacted] The conversation could not be shortened.");
    assert!(!record.iter().any(|line| line.starts_with("[turn stopped]")), "{record:?}");
    all.is_as_it_was();
    all.sets("end");
    until_said(&all.run.log, &all.session, "released");
    until_idle(&mut all.conn, &all.session);
    // the way is free
    for file in ["end", "no_summary"] { all.takes_away(file); }
    all.does("background:14");
    all.press();
    all.hears(WORDS);
}

#[test]
fn a_shortening_that_the_person_asks_for_is_told_as_done_only_when_it_was() {
    let mut all = Agy::with("", LONG);
    all.sets("no_summary");
    all.says("/compact");
    until_said(&all.run.log, &all.session, "[not compacted] The conversation could not be shortened.");
    until_idle(&mut all.conn, &all.session);
    assert_eq!(all.now()["not_shortened"], true);
    all.is_as_it_was();
    all.takes_away("no_summary");
    all.says("/compact keep the names");
    until_said(&all.run.log, &all.session, "[compacted]");
    until_idle(&mut all.conn, &all.session);
    assert!(all.now()["not_shortened"].is_null());
    all.sets("no_transcript");
    std::fs::remove_dir_all(all.folder.join("home/.gemini/antigravity-cli/brain")).unwrap();
    all.says("/compact and once more");
    until_said(&all.run.log, &all.session, "Lico cannot see here whether the conversation is shorter.");
}

#[test]
fn an_open_permission_is_answered_first_and_the_row_says_that_it_waits_for_that() {
    let mut all = Agy::with("permission", LONG);
    assert_eq!(all.press()["late"], true, "the window is not kept waiting for the person");
    assert_eq!((all.compacts(), all.now()["renewal"].take()), (0, json!("answer")));
    all.gives("w1", "the first");
    let (generation, open) = (generation_of(&mut all.conn, &all.session), asked(&mut all.conn, &all.session));
    all.conn.ok(answer(&all.session, generation, &open[0]["approval_id"], "allow"));
    let told = all.goes_on_with("the first");
    assert!(told.len() == 2 && told[0].contains(WORDS) && told[0].contains(GOES_ON), "{told:?}");
    until_said(&all.run.log, &all.session, "answered: allow");
    all.is_well();
}

#[test]
fn an_open_question_gets_the_words_of_the_person_as_its_answer_and_never_a_compact() {
    let mut all = Agy::with("question", LONG);
    assert_eq!(all.now()["renewal"], "stays");
    all.gives("w1", "/compact");
    assert_eq!(json!([all.now()["activity"], all.now()["compaction"]]), json!(["idle", "waits"]));
    assert_eq!(all.press()["late"], true);
    assert_eq!((all.compacts(), all.now()["renewal"].take()), (0, json!("answer")));
    all.says("left");
    let record = until_said(&all.run.log, &all.session, "A1: ");
    assert!(record.iter().any(|line| line.contains("A1: left")), "{record:?}");
    let told = all.goes_on_with(WORDS);
    assert!(told.len() == 1 && told[0].contains("The person:\n  left\n"), "the question is above the short context, and so is what was answered: {told:?}");
    assert!(!all.record().iter().any(|line| line.contains("A1: /compact")));
    all.is_well();
}

#[test]
fn near_its_limit_it_goes_on_by_itself_while_its_work_runs_and_is_tried_again_after_a_turn_when_it_failed() {
    // in a turn that only waits for the command, and with no turn
    for work in ["background:301000", "fill:301000"] {
        let mut all = Agy::with("leaves:Run schedule", LONG);
        all.says(work);
        let told = all.goes_on_with(WAITS);
        assert!(told.len() == 1 && told[0].contains("goes on here in a short context: the conversation was near its limit"), "{work}: {told:?}");
        all.sets("end");

        wait_until(|| all.now()["activity"] == "idle");
        all.is_well();
    }
    let mut all = Agy::with("leaves:Run schedule", LONG);
    all.sets("no_summary");
    all.says("fill:301000");
    until_said(&all.run.log, &all.session, "[not compacted]");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!((all.compacts(), all.now()["not_shortened"].take()), (1, json!(true)), "not again and again");
    all.is_as_it_was();
    all.says("fill:301001");
    wait_until(|| all.compacts() == 2);
    until_idle(&mut all.conn, &all.session);
    // the program makes up for it by itself, and nobody asks a third time
    all.takes_away("no_summary");
    all.says("fill:301002");
    all.hears("goes on here in a short context");
    assert_eq!((all.compacts(), all.starts()), (2, 1));
}

#[test]
fn near_its_limit_a_shortening_that_failed_in_a_turn_is_tried_again_after_the_words_of_a_person() {
    // the word of the host to go on is no reason to try again, the words of a person are
    let mut all = Agy::with("leaves:Run schedule", LONG);
    all.sets("no_summary");
    all.says("background:301000");
    all.hears("| go on]");
    wait_until(|| all.now()["waiting"] == true);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!((all.compacts(), all.now()["not_shortened"].take()), (1, json!(true)), "{:?}", all.prompts());
    all.says("how far is it");
    wait_until(|| all.compacts() == 2);
    all.takes_away("no_summary");
    all.says("and now");
    wait_until(|| all.prompts().iter().any(|text| text.contains("goes on here in a short context")));
    assert_eq!((all.compacts(), all.starts()), (2, 1));
}

#[test]
fn a_late_sign_finishes_it_and_another_press_before_it_starts_a_new_program() {
    let mut all = Agy::with("background", SHORT);
    let reply = all.press_meanwhile(|_| ());
    assert_eq!((&reply["late"], all.now()["renewal"].take()), (&json!(true), json!("late")), "{reply}");
    all.gives("w1", "the first");
    all.takes_away("deaf");
    let told = all.goes_on_with("the first");
    assert!(told.len() == 2 && told[0].contains(WORDS), "{told:?}");
    all.is_well();
    let mut all = Agy::with("background", SHORT);
    let generation = generation_of(&mut all.conn, &all.session);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    let mut request = all.request();
    request["generation"] = generation.into();
    let reply = all.conn.ok(request);
    assert_eq!((reply["generation"].as_i64(), all.starts()), (Some(generation + 1), 2));
    wait_until(|| kept_of(&all.folder, &all.session).1.len() == 1);
    all.takes_away("deaf");
    all.says("what is next");
    wait_until(|| all.prompts().iter().any(|text| text.contains("goes on here in an empty context") && text.contains("Look at each first")));
}

#[test]
fn where_the_transcript_cannot_be_read_the_program_is_asked_nothing() {
    let mut all = Agy::with("background", LONG);
    all.sets("no_transcript");
    std::fs::remove_dir_all(all.folder.join("home/.gemini/antigravity-cli/brain")).unwrap();
    let request = all.request();
    assert_eq!(all.conn.refused(request), "option_unavailable");
    assert_eq!(all.compacts(), 0);
    all.is_as_it_was();
    assert_eq!(all.now()["background"], 1);
}

#[test]
fn a_new_build_of_the_host_sees_the_sign_that_the_one_before_waited_for() {
    // a late one, and one of a change that a person waits for: the build waits for that, up to its limit
    let mut all = Agy::with("background", SHORT);
    let exe = older_build(&all.folder);
    let (build, was) = (fnv(&exe), all.conn.ok(json!({"op": "status"}))["build"].clone());
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    assert_eq!(all.conn.call(json!({"op": "host.renew", "build": was, "exe": exe, "to": build}))["renewing"], true);
    wait_upto(Duration::from_secs(20), || try_status(&all.run.socket).is_some_and(|status| status["build"] == *build).then_some(()));
    all.conn = Conn::new(&all.run.socket);
    assert_eq!(all.now()["renewal"], "late", "it knows what was asked");
    all.gives("w1", "the first");
    all.takes_away("deaf");
    let told = all.goes_on_with("the first");
    assert!(told.len() == 2 && told[0].contains(WORDS) && told[0].contains(WAITS), "{told:?}");
    wait_until(|| all.now()["background"] == 1);
    all.sets("end");
    until_idle(&mut all.conn, &all.session);
    all.is_well();
}

#[test]
fn a_program_that_ends_before_the_sign_is_followed_by_a_new_one_that_knows_what_ended_with_it() {
    let mut all = Agy::with("background", SHORT);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    let generation = generation_of(&mut all.conn, &all.session);
    all.conn.ok(json!({"op": "session.close", "session": all.session, "generation": generation}));
    all.takes_away("deaf");
    let generation = generation_of(&mut all.conn, &all.session);
    all.conn.ok(json!({"op": "session.resume", "session": all.session, "generation": generation}));
    all.says("what is next");
    wait_until(|| all.prompts().last().is_some_and(|text| text.ends_with("what is next")));
    let last = all.prompts().pop().unwrap();
    for part in ["goes on here in an empty context", "make all", "Look at each first"] { assert!(last.contains(part), "{part} in {last}"); }
    assert!(!last.contains("goes on here in a short context"), "that is for the program that was asked: {last}");
    wait_until(|| kept_of(&all.folder, &all.session).1.len() == 1);
    assert_eq!(all.record().iter().filter(|line| begins_anew(line)).count(), 1);
}

#[test]
fn a_turn_that_the_person_stops_before_the_sign_is_not_gone_on_with() {
    // before the summary was begun: agy makes none, and all is as it was
    let mut all = Agy::with("stall", LONG);
    let stops = |all: &mut Agy| {
        let generation = generation_of(&mut all.conn, &all.session);
        all.conn.ok(json!({"op": "session.interrupt", "session": all.session, "generation": generation}));
    };
    assert_eq!(all.press_meanwhile(stops)["error"], "not_shortened");
    until_idle(&mut all.conn, &all.session);
    std::thread::sleep(Duration::from_millis(300)); // (a word to go on would come at once)
    assert!(all.compacts() == 1 && all.prompts().last().unwrap().starts_with("/compact"), "{:?}", all.prompts());
    all.is_as_it_was();
    // while it is written
    let mut all = Agy::with("stall", LONG);
    all.sets("writes");
    let reply = all.press_meanwhile(|all| {
        all.takes_away("deaf");
        std::thread::sleep(Duration::from_millis(100)); // (it begins on the summary)
        stops(all);
        all.takes_away("writes");
    });
    assert_eq!(reply["ok"], 1, "{reply}");
    until_idle(&mut all.conn, &all.session);
    std::thread::sleep(Duration::from_millis(300)); // (a word to go on would come at once)
    assert!(all.compacts() == 1 && all.prompts().last().unwrap().starts_with("/compact"), "{:?}", all.prompts());
    all.says("what is next");
    let told = all.goes_on_with("what is next");
    assert!(told.len() == 1 && told[0].contains(WORDS) && told[0].contains("The person stopped that turn: its work is not to be gone on with.") && !told[0].contains(GOES_ON), "{told:?}");
}

/// The prompt of a `/compact` stays open until the work in the background has ended, for hours when that takes hours: what is said meanwhile does not wait for it.
#[test]
fn after_a_shortening_that_the_person_asked_for_words_and_a_press_reach_the_turn_that_stays_open() {
    let mut all = Agy::with("leaves:Run schedule", LONG);
    all.sets("works_on");
    all.says("/compact keep the names");
    until_said(&all.run.log, &all.session, "[compacted]");
    all.says("how far is it");
    let told = all.goes_on_with("how far is it");
    assert!(told.len() == 1 && all.now()["activity"] == "working", "{told:?}");
    until_said(&all.run.log, &all.session, "echo: how far is it");
    assert_eq!((&all.press()["late"], all.compacts()), (&Value::Null, 2));
    all.hears(WORDS);
    assert_eq!(all.starts(), 1);
}

#[test]
fn the_step_that_is_finished_first_is_told_with_what_it_gave() {
    let mut all = Agy::with("", LONG);
    all.says("step");
    until_said(&all.run.log, &all.session, "make parts");
    let request = all.request();
    let mut other = all.run.conn();
    other.send(&request);
    std::thread::sleep(Duration::from_millis(300)); // (the hand-over is written before it is asked)
    all.sets("step");
    assert_eq!(other.read()["ok"], 1);
    let told = all.goes_on_with(GOES_ON);
    assert!(told.len() == 1 && told[0].contains(WORDS) && told[0].contains("  > 412 parts\n"), "{told:?}");
    all.is_well();
}

#[test]
fn a_question_that_comes_before_the_shortening_is_answered_by_the_person_alone() {
    let mut all = Agy::with("stall", LONG);
    all.sets("asks_first");
    let reply = all.press_meanwhile(|all| {
        all.gives("w1", "written before it asked");
        all.takes_away("deaf");
    });
    assert_eq!(reply["error"], "not_shortened", "{reply}");
    until_said(&all.run.log, &all.session, "[1] left");
    std::thread::sleep(Duration::from_millis(300));
    assert!(all.prompts().last().unwrap().starts_with("/compact") && !all.record().iter().any(|line| line.contains("A1: ")), "nothing answers it: {:?}", all.prompts());
    all.says("left");
    let told = all.goes_on_with("written before it asked");
    assert!(told == ["left", "written before it asked"] && all.record().iter().any(|line| line.contains("A1: left")), "{told:?}");
}

/// agy tries a summary that failed again with its next question to the model, whatever that comes from, and says nothing of it.
#[test]
fn a_shortening_that_failed_and_that_agy_makes_up_for_when_something_ends_brings_the_hand_over() {
    let mut all = Agy::with("leaves:Run schedule", LONG);
    all.sets("no_summary");
    let request = all.request();
    assert_eq!(all.conn.refused(request), "not_shortened");
    all.is_as_it_was();
    all.takes_away("no_summary");
    all.sets("end");
    until_said(&all.run.log, &all.session, "It rang.");
    wait_until(|| all.record().iter().any(|line| begins_anew(line)));
    all.says("what is next");
    wait_until(|| all.prompts().last().is_some_and(|text| text.contains("what is next")));
    let prompts = all.prompts().split_off(3);
    assert!(prompts.concat().matches(WORDS).count() == 1 && prompts[0].contains(WORDS) && !prompts.concat().contains("executor error"), "{prompts:?} {:?}", all.record());
    assert_eq!((all.compacts(), all.starts(), kept_of(&all.folder, &all.session)), (1, 1, (Some(all.first.clone()), vec![])));
}

#[test]
fn the_line_that_agy_says_after_the_summary_is_waited_for_and_is_nobodys_answer() {
    // with nothing under way the hand-over waits for the next message, however long the model thinks
    let mut all = Agy::with("helper", LONG);
    all.sets("slow");
    let request = all.request();
    let mut other = all.run.conn();
    other.send(&request);
    wait_until(|| all.compacts() == 1);
    std::thread::sleep(Duration::from_millis(1_600));
    assert!(all.prompts().last().unwrap().starts_with("/compact") && all.waits_on_the_disk(), "{:?}", all.prompts());
    all.takes_away("slow");
    assert_eq!(other.read()["ok"], 1);
    std::thread::sleep(Duration::from_millis(300));
    assert!(all.prompts().last().unwrap().starts_with("/compact") && all.now()["activity"] == "idle", "{:?}", all.prompts());
    // who asks in that moment gets the answer to the question, and nothing of what is said to the hand-over
    let mut all = Agy::with("leaves:Run schedule", LONG);
    all.sets("slow");
    let (asks, _) = new_session(&mut all.conn, "claude", json!({"cwd": place(&all.folder, "work"), "name": "asks"}));
    let request = all.request();
    let mut other = all.run.conn();
    other.send(&request);
    wait_until(|| all.compacts() == 1);
    std::thread::sleep(Duration::from_millis(1_600));
    let call = all.conn.ok(json!({"op": "call.start", "from": asks, "to": all.session, "text": "what is behind"}))["call"]["call_id"].take();
    all.takes_away("slow");
    assert_eq!(other.read()["ok"], 1);
    wait_until(|| !crate::talks::common::replies(&mut all.conn, &call).is_empty());
    let answer = crate::talks::common::replies(&mut all.conn, &call)[0].to_string();
    assert!(answer.contains("what is behind") && !answer.contains("Continued.") && !answer.contains(WAITS), "{answer}");
    until_idle(&mut all.conn, &all.session);
    all.is_well();
}

#[test]
fn a_shortening_with_no_turn_open_that_takes_long_can_be_stopped() {
    let mut all = Agy::with("leaves:Run schedule", SHORT);
    let reply = all.press_meanwhile(|_| ());
    assert_eq!((&reply["late"], all.now()["renewal"].take()), (&json!(true), json!("late")), "{reply}");
    all.gives("w1", "the first");
    let generation = generation_of(&mut all.conn, &all.session);
    assert_eq!(all.conn.ok(json!({"op": "session.interrupt", "session": all.session, "generation": generation}))["state"], "stopping");
    let told = all.goes_on_with("the first"); // (it is deaf to the end)
    assert_eq!(told, ["the first"]);
    until_said(&all.run.log, &all.session, "echo: the first");
    all.is_as_it_was();
    assert!(all.now()["renewal"] != "late" && all.now()["background"].is_null(), "what it ran ends with a stop, as with that of any turn");
}

/// What agy says of an error of its own is no word to whoever asked.
#[test]
fn the_error_of_a_shortening_is_not_in_the_answer_that_another_session_gets() {
    let mut all = Agy::with("", LONG);
    let (asks, _) = new_session(&mut all.conn, "claude", json!({"cwd": place(&all.folder, "work"), "name": "asks"}));
    let call = all.conn.ok(json!({"op": "call.start", "from": asks, "to": all.session, "text": "stall"}))["call"]["call_id"].take();
    until_said(&all.run.log, &all.session, "stalling");
    all.sets("no_summary");
    let request = all.request();
    assert_eq!(all.conn.refused(request), "not_shortened");
    wait_until(|| !crate::talks::common::replies(&mut all.conn, &call).is_empty());
    let answer = crate::talks::common::replies(&mut all.conn, &call)[0].to_string();
    assert!(answer.contains("stalling") && !answer.contains("executor error"), "{answer} {:?}", all.record());
    assert!(all.record().iter().any(|line| line.contains("agent executor error")), "it is in the record: {:?}", all.record());
}

/// agy is gone before the sign, by itself: what the person wrote meanwhile is in no program and comes to the next one, once.
#[test]
fn words_that_waited_for_the_sign_are_told_to_the_program_that_is_started_when_agy_ended() {
    for work in ["background", "permission"] {
        let mut all = Agy::with(work, SHORT);
        let reply = if work == "permission" { all.press() } else { all.press_meanwhile(|_| ()) };
        assert_eq!(reply["late"], true, "{work}: {reply}");
        for (id, words) in [("w1", "the first"), ("w2", "the second")] { all.gives(id, words); }
        proc::signal(all.conn.agent_pid(&all.session), libc::SIGKILL);
        wait_until(|| all.now()["state"] == "disconnected");
        let generation = generation_of(&mut all.conn, &all.session);
        all.conn.ok(json!({"op": "session.resume", "session": all.session, "generation": generation}));
        all.says("the third");
        wait_until(|| all.prompts().last().is_some_and(|text| text.contains("the third")));
        let new = all.prompts().split_off(if work == "permission" { 2 } else { 3 }).concat();
        let at = ["goes on here in an empty context", "the first", "the second", "the third"].map(|part| (part, new.matches(part).count(), new.find(part)));
        assert!(at.iter().all(|(_, count, _)| *count == 1) && at.windows(2).all(|two| two[0].2 < two[1].2), "{work}: {at:?} in {new}");
    }
}

#[test]
fn what_is_written_after_a_new_program_was_started_stays_behind_what_waited() {
    let mut all = Agy::with("background", SHORT);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    for (id, words) in [("w1", "stall"), ("w2", "the second"), ("w3", "the third")] { all.gives(id, words); }
    all.press(); // (once more: a new program, and its first turn is a long one)
    assert_eq!(all.starts(), 2);
    all.gives("w4", "the fourth");
    wait_until(|| all.prompts().last().is_some_and(|text| text == "the fourth"));
    let new = all.prompts().split_off(3);
    assert!(new.len() == 4 && new[0].ends_with("stall") && new[1..] == ["the second", "the third", "the fourth"], "{new:?}");
}

#[test]
fn a_message_that_waits_goes_on_in_another_program_once() {
    let mut all = Agy::with("permission", SHORT);
    all.gives("w1", "the first");
    let mut request = all.request();
    request["kind"] = "claude".into();
    let new = text(&all.conn.ok(request)["session"]).to_string();
    let told = || std::fs::read_to_string(all.folder.join("claude_received.txt")).unwrap_or_default();
    let record = until_said(&all.run.log, &new, "the first");
    wait_until(|| told().contains("the first"));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(told().matches("the first").count(), 1, "{} {record:?}", told());
}

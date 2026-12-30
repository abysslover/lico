//! The owner's rule: **a conversation that goes on in an empty context stays one conversation.** Whichever way it goes on, by `Reset session`, by itself near its limit, by itself with work
//! in the background, by itself between two steps of its work, inside the program that runs, whatever that does in the same moment (M36-P02), in another program, or because another session gives work to one that is off:
//!
//! 1. no window and no session is added: what was open is open, once;
//! 2. what was said before stands above one line `[new context]`, and nothing of it is lost;
//! 3. Chats has one card for it, and the card opens the session that goes on;
//! 4. the conversation before it, opened or found by a search, leads to that same session, also after Lico was started again.
//!
//! It was broken once: the program's new conversation had a new number, the session forgot the old one, and Chats showed the old one as a chat of its own that opened a second session.
//! The tests of that time looked at the session and not at Chats. A new way to go on belongs here as a test of its own. Do not loosen this to make a change pass: ask the owner.

use lico_stage::accounts::{account, home_of};
use lico_stage::agy::asked_line;
use lico_stage::agy_store::Step;
use lico_stage::flows::three_programs;
use lico_stage::{host, lines, new_session, seeds, wait_for, wait_until, Conn, Folder, Start};
use serde_json::{json, Value};
use std::path::Path;
use std::time::SystemTime;

use crate::talks::common::{begins_anew, conversation_of, generation_of, host_that_goes_on, kept_of, known, place, tells, text, until_said, valid};

/// What a turn is told so that the program says that its context is nearly full.
fn full(kind: &str) -> &str {
    match kind {
        "codex" => "tokens:301000:10:301000:1050000",
        "agy" => "fill:301000",
        _ => "tokens:301000:10:0:1050000",
    }
}

/// How a session goes on: the session that does.
type Way = fn(&mut Conn, &str) -> String;

fn renewed(conn: &mut Conn, session: &str, kind: Option<&str>) -> String {
    let generation = generation_of(conn, session);
    let mut request = json!({"op": "session.renew", "session": session, "generation": generation});
    if let Some(kind) = kind {
        request["kind"] = kind.into();
    }
    text(&valid(conn, request)["session"]).to_string()
}

fn by_itself(conn: &mut Conn, session: &str) -> String {
    let kind = conn.session(session)["provider"].take();
    tells(conn, session, full(text(&kind)));
    session.to_string()
}

/// The session is off, and another one of its folder asks for a session of its name (M33-P51).
fn asked_for_by_its_name(conn: &mut Conn, session: &str) -> String {
    let row = conn.session(session);
    let generation = generation_of(conn, session);
    conn.ok(json!({"op": "session.close", "session": session, "generation": generation}));
    let (lead, _) = new_session(conn, "claude", json!({"cwd": row["cwd"], "name": "lead"}));
    tells(conn, &lead, &format!("tool:create {}", json!({"kind": row["provider"], "name": row["name"], "prompt": "what is next"})));
    wait_until(|| conn.session(session)["state"] == "running");
    wait_until(|| conn.session(&lead)["activity"] == "idle"); // (it has its answer: the work was given)
    let generation = generation_of(conn, &lead);
    conn.ok(json!({"op": "session.purge", "session": lead, "generation": generation}));
    session.to_string()
}

#[track_caller]
fn is_one_conversation(conn: &mut Conn, kind: &str, folder: &Path, work: Option<&str>, first: &str, now: &str) {
    let cards = valid(conn, json!({"op": "session.chats", "cwd": folder, "agy": true}))["items"].take();
    assert!(cards.as_array().unwrap().iter().all(|card| card["open_session"].is_string()), "{cards}");
    let open: Vec<_> = cards.as_array().unwrap().iter().map(|card| text(&card["open_session"])).collect();
    assert_eq!(open, [now], "one card, of the session that goes on (first {first}): {cards}");
    let all = valid(conn, json!({"op": "session.chats", "all": true, "agy": true}))["items"].take();
    assert_eq!(all.as_array().unwrap().iter().filter(|card| card["open_session"] == now || card["provider_session"] == first).count(), 1, "one card in the list of all too: {all}");
    let hits = valid(conn, json!({"op": "find.words", "query": "mended"}))["hits"].take();
    assert_eq!(hits.as_array().unwrap().iter().map(|hit| &hit["session"]).collect::<Vec<_>>(), [now], "the words of the conversation before it are found in the session that goes on: {hits}");
    let mut request = json!({"op": "session.create", "kind": kind, "cwd": folder, "resume_id": first});
    if let Some(work) = work {
        request["account"] = work.into();
    }
    let asked = if kind == "agy" { conn.ok(request) } else { valid(conn, request) }; // (the written protocol names no agy here)
    assert_eq!(asked["session"], now, "the conversation before it opens the session that goes on: {asked}");
}

/// `kind`: the program the conversation began in; `spoken`: the program begins the new conversation with the next words of the person.
#[track_caller]
fn stays_one_conversation(kind: &str, way: Way, spoken: bool) { stays_one(kind, way, spoken, "20000"); }

/// `patience`: for how many ms the host waits for the word of the program that its conversation is empty.
#[track_caller]
fn stays_one(kind: &str, way: Way, spoken: bool, patience: &str) { goes_on(kind, way, spoken, patience, false); }

/// agy stays in its conversation, which it makes shorter (M36-P08): the same four things hold, and the number stays the same as well.
#[track_caller]
fn stays_the_same_conversation(way: Way, patience: &str) { goes_on("agy", way, true, patience, true); }

/// `same`: the program goes on in its conversation; else in another one, which is waited for.
#[track_caller]
fn goes_on(kind: &str, way: Way, spoken: bool, patience: &str, same: bool) {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host(&folder, Start::default().args(three_programs(&folder, "yes")).args(["--codex-arg", "--own-numbers"]).env("LICO_EMPTIES_MS", patience));
    let mut conn = run.conn();
    let work = (kind != "agy").then(|| account(&mut conn, kind, "Work")); // agy runs in the home of the person, where Chats reads what it was asked
    let mut like = json!({"cwd": project, "name": "writer"});
    if let Some(work) = &work {
        like["account"] = work.as_str().into();
    }
    let (session, _) = new_session(&mut conn, kind, like);
    tells(&mut conn, &session, "fix the build");
    until_said(&run.log, &session, "echo: fix the build");
    let first = known(&folder, &session);
    let now = way(&mut conn, &session);
    wait_until(|| lines(&run.log, &now).iter().any(begins_anew));
    if spoken {
        tells(&mut conn, &now, "what is next");
    }
    let new = if same {
        until_said(&run.log, &now, "what is next");
        wait_until(|| !folder.join("openings").join(&now).exists());
        assert_eq!((now == session, kept_of(&folder, &now)), (true, (Some(first.clone()), vec![])), "it is the one conversation of the session, and there is none before it");
        first.clone()
    } else {
        wait_for(|| conversation_of(&folder, &now).filter(|number| *number != first))
    };

    let open: Vec<_> = conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().filter(|s| s["state"] == "running").map(|s| text(&s["session"]).to_string()).collect();
    assert_eq!(open, [now.clone()], "what was open is open, once");
    let record = lines(&run.log, &now);
    let at: Vec<_> = record.iter().enumerate().filter(|(_, line)| begins_anew(line)).map(|(at, _)| at).collect();
    assert_eq!(at.len(), 1, "{record:?}");
    let above = &record[..at[0]];
    assert!(above.contains(&">> fix the build".into()) && above.iter().any(|line| line.contains("echo: fix the build")), "{record:?}");

    // the files that the real program leaves, which its stand-in does not write
    let (home, cwd) = (work.as_ref().map_or(folder.join("home"), |work| home_of(&folder, work).join(kind)), project.to_str().unwrap());
    let clock = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    let left = |number: &str, asked: &str, answered: &str, at: u64| {
        let known = |mut line: Value| {
            line["version"] = "2.1.330".into(); // a search reads only what it knows
            line
        };
        if kind == "agy" {
            let steps = [Step::person(0, Some(at), asked), Step::program(1, Some(at + 1), Some(answered), None, None)];
            seeds::agy_marked(&home, number, &steps);
            return;
        }
        let (path, lines) = match kind {
            "codex" => {
                let begins = json!({"type": "session_meta", "payload": {"id": number, "cwd": cwd, "cli_version": "0.167.0"}});
                (seeds::codex_place(&home, "2026-11-12", number), vec![begins, seeds::codex_said("user", asked), seeds::codex_said("assistant", answered)])
            }
            _ => (seeds::claude_place(&home, "p-work", number), [("user", asked), ("assistant", answered)].map(|(role, words)| known(seeds::claude_said(cwd, role, words))).to_vec()),
        };
        seeds::record(&path, &lines, at);
    };
    left(&first, "fix the build", "it is mended", clock - 60);
    if now == session && !same {
        left(&new, "what is next", "the tests", clock);
    }
    if kind == "agy" {
        // one file for all it was asked
        seeds::agy_history(&home, &[asked_line("fix the build", (clock - 60) * 1000, &project, &first), asked_line("what is next", clock * 1000, &project, &new)]);
    }
    is_one_conversation(&mut conn, kind, &project, work.as_deref(), &first, &now);
    drop((conn, run));
    let run = host_that_goes_on(&folder); // Lico is started again
    is_one_conversation(&mut run.conn(), kind, &project, work.as_deref(), &first, &now);
}

#[test]
fn a_session_that_the_person_resets_stays_one_conversation() {
    stays_one_conversation("claude", |conn, session| renewed(conn, session, None), true);
}

/// The file that makes the stand-in of Claude do what the real one does by chance.
fn sets(conn: &mut Conn, session: &str, file: &str, text: Option<&str>) {
    let project = conn.session(session)["cwd"].as_str().unwrap().to_string();
    let at = Path::new(&project).with_file_name(format!("claude_received.txt.{file}"));
    match text { Some(text) => std::fs::write(at, text), None => std::fs::remove_file(at) }.unwrap();
}

fn works_in_the_background(conn: &mut Conn, session: &str) {
    tells(conn, session, "bg:2");
    wait_until(|| { let now = conn.session(session); now["background"] == 2 && now["activity"] == "idle" });
}

#[test]
fn a_session_that_the_person_resets_with_work_in_the_background_stays_one_conversation() {
    let way: Way = |conn, session| {
        works_in_the_background(conn, session);
        renewed(conn, session, None)
    };
    stays_one_conversation("claude", way, true);
}

#[test]
fn a_session_that_the_person_resets_in_a_turn_stays_one_conversation() {
    let way: Way = |conn, session| {
        tells(conn, session, "slow:900");
        wait_until(|| conn.session(session)["activity"] == "working");
        renewed(conn, session, None)
    };
    stays_one_conversation("claude", way, false);
}

#[test]
fn a_session_that_the_person_resets_while_its_program_begins_a_turn_by_itself_stays_one_conversation() {
    let way: Way = |conn, session| {
        works_in_the_background(conn, session);
        sets(conn, session, "first", Some("task"));
        renewed(conn, session, None)
    };
    stays_one_conversation("claude", way, false);
}

#[test]
fn a_session_whose_program_says_late_that_it_is_empty_stays_one_conversation() {
    let way: Way = |conn, session| {
        works_in_the_background(conn, session);
        sets(conn, session, "deaf", Some(""));
        let now = renewed(conn, session, None);
        wait_until(|| conn.session(session)["renewal"] == "late");
        sets(conn, session, "deaf", None);
        now
    };
    stays_one("claude", way, true, "600");
}

/// Closed and started again.
fn off_and_on(conn: &mut Conn, session: &str) {
    for op in ["session.close", "session.resume"] {
        let generation = generation_of(conn, session);
        conn.ok(json!({"op": op, "session": session, "generation": generation}));
    }
}

/// The new conversation has answered nothing yet when it is taken up again, and is not begun a second time.
#[test]
fn a_session_whose_first_turn_after_a_reset_is_cut_by_a_close_stays_one_conversation() {
    let way: Way = |conn, session| {
        works_in_the_background(conn, session);
        let now = renewed(conn, session, None);
        tells(conn, session, "slow:40");
        wait_until(|| conn.session(session)["activity"] == "working");
        off_and_on(conn, session);
        now
    };
    stays_one_conversation("claude", way, true);
}

#[test]
fn a_session_that_is_closed_before_the_first_words_after_a_reset_stays_one_conversation() {
    let way: Way = |conn, session| {
        works_in_the_background(conn, session);
        let now = renewed(conn, session, None);
        off_and_on(conn, session);
        now
    };
    stays_one_conversation("claude", way, true);
}

#[test]
fn a_session_whose_program_is_changed_before_it_says_that_it_is_empty_stays_one_conversation() {
    let way: Way = |conn, session| {
        works_in_the_background(conn, session);
        sets(conn, session, "deaf", Some(""));
        let now = renewed(conn, session, None);
        wait_until(|| conn.session(session)["renewal"] == "late");
        let generation = generation_of(conn, session);
        conn.ok(json!({"op": "session.mode", "session": session, "generation": generation, "mode": "default"}));
        sets(conn, session, "deaf", None);
        now
    };
    stays_one("claude", way, true, "600");
}

#[test]
fn a_codex_session_whose_first_turn_in_the_new_context_is_cut_by_a_close_stays_one_conversation() {
    let way: Way = |conn, session| {
        let now = by_itself(conn, session);
        wait_until(|| conn.session(session)["generation"] == 2 && conn.session(session)["activity"] == "idle");
        tells(conn, session, "slow:40");
        wait_until(|| conn.session(session)["activity"] == "working");
        off_and_on(conn, session);
        now
    };
    stays_one_conversation("codex", way, true);
}

#[test]
fn a_session_that_goes_on_by_itself_near_its_limit_stays_one_conversation() {
    stays_one_conversation("claude", by_itself, true);
}

#[test]
fn a_session_that_goes_on_by_itself_with_work_in_the_background_stays_one_conversation() {
    let way: Way = |conn, session| {
        tells(conn, session, "bg:2");
        wait_until(|| conn.session(session)["background"] == 2);
        by_itself(conn, session)
    };
    stays_one_conversation("claude", way, true);
}

#[test]
fn a_session_that_goes_on_by_itself_between_two_steps_of_its_work_stays_one_conversation() {
    let way: Way = |conn, session| {
        tells(conn, session, "steps:9:301000");
        session.to_string()
    };
    stays_one_conversation("claude", way, false);
}

#[test]
fn a_conversation_that_goes_on_in_agy_stays_one_conversation() {
    stays_one_conversation("claude", |conn, session| renewed(conn, session, Some("agy")), false);
}

#[test]
fn a_conversation_that_goes_on_in_codex_stays_one_conversation() {
    stays_one_conversation("claude", |conn, session| renewed(conn, session, Some("codex")), false);
}

#[test]
fn a_codex_session_that_the_person_resets_stays_one_conversation() {
    stays_one_conversation("codex", |conn, session| renewed(conn, session, None), false);
}

#[test]
fn a_codex_session_that_goes_on_by_itself_near_its_limit_stays_one_conversation() {
    stays_one_conversation("codex", by_itself, true);
}

#[test]
fn a_codex_session_that_goes_on_by_itself_with_a_command_still_running_stays_one_conversation() {
    let way: Way = |conn, session| {
        tells(conn, session, "left");
        wait_until(|| conn.session(session)["background"] == 1);
        by_itself(conn, session)
    };
    stays_one_conversation("codex", way, true);
}

#[test]
fn a_codex_conversation_that_goes_on_in_claude_stays_one_conversation() {
    stays_one_conversation("codex", |conn, session| renewed(conn, session, Some("claude")), false);
}

#[test]
fn a_session_that_is_off_and_is_given_work_by_its_name_stays_one_conversation() {
    stays_one_conversation("claude", asked_for_by_its_name, false);
}

#[test]
fn a_codex_session_that_is_off_and_is_given_work_by_its_name_stays_one_conversation() {
    stays_one_conversation("codex", asked_for_by_its_name, false);
}

#[test]
fn an_agy_session_that_the_person_resets_stays_one_conversation() {
    stays_one_conversation("agy", |conn, session| renewed(conn, session, None), false);
}

#[test]
fn an_agy_session_that_goes_on_by_itself_near_its_limit_stays_one_conversation() {
    stays_one_conversation("agy", by_itself, true);
}

fn agy_works_in_the_background(conn: &mut Conn, session: &str) {
    tells(conn, session, "background");
    wait_until(|| conn.session(session)["background"] == 1);
}

#[test]
fn an_agy_session_that_the_person_resets_with_work_in_the_background_stays_one_conversation() {
    let way: Way = |conn, session| {
        agy_works_in_the_background(conn, session);
        renewed(conn, session, None)
    };
    stays_the_same_conversation(way, "20000");
}

#[test]
fn an_agy_session_that_the_person_resets_in_a_turn_stays_one_conversation() {
    let way: Way = |conn, session| {
        tells(conn, session, "stall");
        wait_until(|| conn.session(session)["activity"] == "working");
        renewed(conn, session, None)
    };
    stays_the_same_conversation(way, "20000");
}

#[test]
fn an_agy_session_that_goes_on_by_itself_with_work_in_the_background_stays_one_conversation() {
    let way: Way = |conn, session| {
        tells(conn, session, "background:301000");
        session.to_string()
    };
    stays_the_same_conversation(way, "20000");
}

#[test]
fn an_agy_session_whose_sign_comes_late_stays_one_conversation() {
    let way: Way = |conn, session| {
        agy_works_in_the_background(conn, session);
        let deaf = Path::new(conn.session(session)["cwd"].as_str().unwrap()).with_file_name("agy_received.txt.deaf");
        std::fs::write(&deaf, "").unwrap();
        let now = renewed(conn, session, None);
        wait_until(|| conn.session(session)["renewal"] == "late");
        std::fs::remove_file(&deaf).unwrap();
        now
    };
    stays_the_same_conversation(way, "600");
}

#[test]
fn an_agy_session_that_makes_up_for_a_shortening_that_failed_stays_one_conversation() {
    let way: Way = |conn, session| {
        agy_works_in_the_background(conn, session);
        let fails = Path::new(conn.session(session)["cwd"].as_str().unwrap()).with_file_name("agy_received.txt.no_summary");
        std::fs::write(&fails, "").unwrap();
        let generation = generation_of(conn, session);
        assert_eq!(conn.refused(json!({"op": "session.renew", "session": session, "generation": generation})), "not_shortened");
        std::fs::remove_file(&fails).unwrap();
        tells(conn, session, "how far is it"); // (the next question to its model, with which it tries again)
        session.to_string()
    };
    stays_the_same_conversation(way, "20000");
}

/// This is how it broke on 2026-12-29: a reviewer asked for the session of agy that was off, and got a second one named `… - made by …`.
#[test]
fn an_agy_session_that_is_off_and_is_given_work_by_its_name_stays_one_conversation() {
    stays_one_conversation("agy", asked_for_by_its_name, false);
}

//! The owner's rule: **a conversation that goes on in an empty context stays one conversation.** Whichever way it goes on, by `Reset session`, by itself near its limit, by itself with work
//! in the background, by itself between two steps of its work, or in another program:
//!
//! 1. no window and no session is added: what was open is open, once;
//! 2. what was said before stands above one line `[new context]`, and nothing of it is lost;
//! 3. Chats has one card for it, and the card opens the session that goes on;
//! 4. the conversation before it, opened or found by a search, leads to that same session, also after Lico was started again.
//!
//! It was broken once: the program's new conversation had a new number, the session forgot the old one, and Chats showed the old one as a chat of its own that opened a second session.
//! The tests of that time looked at the session and not at Chats. A new way to go on belongs here as a test of its own. Do not loosen this to make a change pass: ask the owner.

use lico_stage::accounts::{account, home_of};
use lico_stage::{lines, new_session, seeds, wait_for, wait_until, Conn, Folder};
use serde_json::{json, Value};
use std::path::Path;
use std::time::SystemTime;

use crate::talks::common::{begins_anew, conversation_of, generation_of, host_that_goes_on, known, place, tells, text, until_said, valid};

/// What a turn is told so that the program says that its context is nearly full.
fn full(kind: &str) -> &str {
    if kind == "codex" { "tokens:301000:10:301000:1050000" } else { "tokens:301000:10:0:1050000" }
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

#[track_caller]
fn is_one_conversation(conn: &mut Conn, kind: &str, folder: &Path, work: &str, first: &str, now: &str) {
    let cards = valid(conn, json!({"op": "session.chats", "cwd": folder, "agy": true}))["items"].take();
    let open: Vec<_> = cards.as_array().unwrap().iter().map(|card| text(&card["open_session"])).collect();
    assert_eq!(open, [now], "one card, of the session that goes on (first {first}): {cards}");
    let all = valid(conn, json!({"op": "session.chats", "all": true, "agy": true}))["items"].take();
    assert_eq!(all.as_array().unwrap().iter().filter(|card| card["open_session"] == now || card["provider_session"] == first).count(), 1, "one card in the list of all too: {all}");
    let hits = valid(conn, json!({"op": "find.words", "query": "mended"}))["hits"].take();
    assert_eq!(hits.as_array().unwrap().iter().map(|hit| &hit["session"]).collect::<Vec<_>>(), [now], "the words of the conversation before it are found in the session that goes on: {hits}");
    let asked = valid(conn, json!({"op": "session.create", "kind": kind, "cwd": folder, "account": work, "resume_id": first}));
    assert_eq!(asked["session"], now, "the conversation before it opens the session that goes on: {asked}");
}

/// `kind`: the program the conversation began in; `spoken`: the program begins the new conversation with the next words of the person.
#[track_caller]
fn stays_one_conversation(kind: &str, way: Way, spoken: bool) {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let work = account(&mut conn, kind, "Work");
    let (session, _) = new_session(&mut conn, kind, json!({"cwd": project, "name": "writer", "account": work}));
    tells(&mut conn, &session, "fix the build");
    until_said(&run.log, &session, "echo: fix the build");
    let first = known(&folder, &session);
    let now = way(&mut conn, &session);
    wait_until(|| lines(&run.log, &now).iter().any(begins_anew));
    if spoken {
        tells(&mut conn, &now, "what is next");
    }
    let new = wait_for(|| conversation_of(&folder, &now).filter(|number| *number != first));

    let open: Vec<_> = conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().filter(|s| s["state"] == "running").map(|s| text(&s["session"]).to_string()).collect();
    assert_eq!(open, [now.clone()], "what was open is open, once");
    let record = lines(&run.log, &now);
    let at: Vec<_> = record.iter().enumerate().filter(|(_, line)| begins_anew(line)).map(|(at, _)| at).collect();
    assert_eq!(at.len(), 1, "{record:?}");
    let above = &record[..at[0]];
    assert!(above.contains(&">> fix the build".into()) && above.iter().any(|line| line.contains("echo: fix the build")), "{record:?}");

    // the files that the real program leaves, which its stand-in does not write
    let (home, cwd) = (home_of(&folder, &work).join(kind), project.to_str().unwrap());
    let clock = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    let left = |number: &str, asked: &str, answered: &str, at: u64| {
        let known = |mut line: Value| {
            line["version"] = "2.1.330".into(); // a search reads only what it knows
            line
        };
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
    if now == session {
        left(&new, "what is next", "the tests", clock);
    }
    is_one_conversation(&mut conn, kind, &project, &work, &first, &now);
    drop((conn, run));
    let run = host_that_goes_on(&folder); // Lico is started again
    is_one_conversation(&mut run.conn(), kind, &project, &work, &first, &now);
}

#[test]
fn a_session_that_the_person_resets_stays_one_conversation() {
    stays_one_conversation("claude", |conn, session| renewed(conn, session, None), false);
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

//! A session goes on in an empty context and stays the session it was: when the person resets it (`session.renew`), and by itself near its limit, also while something runs in the background.

use lico_stage::flows::{says, session_with_a_turn, three_programs};
use lico_stage::{host, lines, new_session, wait_for, wait_until, Conn, Folder, Start};
use serde_json::{json, Value};
use std::path::PathBuf;

use crate::talks::common::{begins_anew, generation_of, host_that_goes_on, kept_of, known, mode, place, tells, text, until_said, valid};

const KINDS: [&str; 3] = ["claude", "codex", "agy"];

/// What makes the stand-in of a program say that its context is nearly full.
fn full(kind: &str) -> &str {
    match kind {
        "claude" => "tokens:301000:10:0:1050000",
        "codex" => "tokens:301000:10:301000:1050000",
        _ => "fill:301000",
    }
}

/// What must be the same of a session before and after.
fn itself(entry: &Value) -> Value {
    json!([entry["name"], entry["cwd"], entry["provider"], entry["mode"], entry["model"]])
}

fn renew(session: &str, generation: i64) -> Value {
    json!({"op": "session.renew", "session": session, "generation": generation})
}

/// The words that wait for the next message of a session.
fn opening(folder: &Folder, session: &str) -> PathBuf {
    folder.join("openings").join(session)
}

/// None waits, nor the one that is being written.
fn nothing_waits(folder: &Folder, session: &str) {
    wait_until(|| std::fs::read_dir(folder.join("openings")).map_or(true, |all| !all.flatten().any(|at| at.file_name().to_string_lossy().starts_with(session))));
}

/// The record from the line where the conversation goes on.
fn anew(record: &[String]) -> &[String] {
    &record[record.iter().position(begins_anew).expect("it went on")..]
}

fn context_used(conn: &mut Conn, session: &str) -> Value {
    conn.session(session)["context"]["used"].clone()
}

#[test]
fn a_session_that_is_reset_is_the_same_session_and_its_program_is_told_the_last_turns_and_where_the_whole_record_is() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    std::fs::write(project.join("STATE.md"), "the parser is half done\n").unwrap();
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    for kind in KINDS {
        let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("writer-{kind}"));
        let before = conn.session(&session);
        let count = conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().len();
        let first = known(&folder, &session);
        let generation = before["generation"].as_i64().unwrap();
        assert_eq!(conn.refused(renew(&session, generation + 5)), "stale_generation");
        let reply = valid(&mut conn, renew(&session, generation));
        let after = conn.session(&session);
        assert_eq!(json!([reply["session"], reply["generation"], after["generation"]]), json!([session, generation + 1, generation + 1]), "the same session, a new execution");
        assert_eq!(itself(&after), itself(&before));
        assert_eq!((&after["state"], conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().len()), (&json!("running"), count), "no session was made or left");
        let record = until_said(&run.log, &session, "Then wait for the person.");
        let told = anew(&record).iter().find(|line| line.starts_with(">> ")).unwrap();
        assert!(told.starts_with(">> [from lico | ") && told.ends_with("| new context]"), "{told}");
        // the record shows the beginning of a long input; the stand-in says back all it was told
        let answer = record.iter().position(|line| *line == format!("echo: {}", &told[3..])).unwrap();
        let whole = record[answer..].join("\n");
        for part in ["  fix the build", "  echo: fix the build", "The person:", "  the parser is half done", project.to_str().unwrap(), text(&reply["path"])] {
            assert!(whole.contains(part), "{kind}: {part} in {whole}");
        }
        let file = PathBuf::from(text(&reply["path"]));
        assert!(std::fs::read_to_string(&file).unwrap().contains("echo: fix the build") && mode(&file) == 0o600);
        assert!(record.iter().any(|line| line.starts_with("[host notice]")), "the hand-over is a notice: the chat shows the line of the new context, not the text");
        wait_until(|| kept_of(&folder, &session).0.is_some_and(|now| now != first));
        assert_eq!(kept_of(&folder, &session).1, [(kind.to_string(), first.clone())], "the conversation before it is remembered as this session's");
        let asked = conn.ok(json!({"op": "session.create", "kind": kind, "cwd": project, "resume_id": first}));
        assert_eq!(json!([asked["session"], asked["already_open"]]), json!([session, true]), "no second program begins on it");
    }
}

#[test]
fn a_turn_that_runs_is_cut_and_the_program_is_told_so_and_a_session_that_cannot_be_reset_is_refused_with_nothing_ended() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (fresh, generation) = new_session(&mut conn, "claude", json!({"cwd": project}));
    assert_eq!(conn.refused(renew(&fresh, generation)), "no_conversation_yet");
    assert_eq!(conn.session(&fresh)["state"], "running");
    assert_eq!(conn.refused(renew("s0000000000000000", 1)), "unknown_session");
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "agy", "writer");
    says(&mut conn, &session, generation, "stall");
    until_said(&run.log, &session, "stalling");
    assert!(run.cli(&["session", "renew", &session]).status.success());
    until_said(&run.log, &session, "The turn was cut by this.");
}

#[test]
fn near_its_limit_a_conversation_goes_on_by_itself_with_no_turn_and_the_next_message_carries_the_end_of_it_once() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    for kind in KINDS {
        let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("writer-{kind}"));
        let before = conn.session(&session);
        says(&mut conn, &session, generation, full(kind));
        wait_until(|| lines(&run.log, &session).iter().any(begins_anew));
        let after = conn.session(&session);
        assert_eq!(json!([after["generation"], after["state"], itself(&after)]), json!([generation + 1, "running", itself(&before)]), "{kind}");
        assert!(after["activity"] != "working" && matches!(after["context"]["used"].as_i64(), None | Some(0)), "{kind}: {after}");
        assert!(!lines(&run.log, &session).iter().any(|line| line.contains("[from lico")), "no turn is spent on it and the person sees no text of it");
        let waits = opening(&folder, &session);
        assert!(mode(&waits) == 0o600 && std::fs::read_to_string(&waits).unwrap().contains("fix the build"));
        says(&mut conn, &session, generation, "what is next"); // as a window says it that has not heard of the change
        wait_until(|| !waits.exists());
        wait_until(|| kept_of(&folder, &session).1.len() == 1);
        let (own, earlier) = kept_of(&folder, &session);
        assert!(!earlier.iter().any(|(_, number)| Some(number) == own.as_ref()), "the full conversation is remembered, and it is not the one that goes on: {own:?} {earlier:?}");
        let record = until_said(&run.log, &session, "echo: [from lico");
        assert!(!record.iter().any(|line| line.starts_with(">> [from lico")), "{record:?}");
        let answer = wait_for(|| {
            let record = lines(&run.log, &session);
            let asked = record.iter().position(|line| line == ">> what is next")?;
            Some(record[asked..].join("\n")).filter(|answer| answer.contains("[turn completed]"))
        });
        for part in ["echo: [from lico", "fix the build"] {
            assert!(answer.contains(part), "{kind}: {part} in {answer}");
        }
        assert!(answer.matches("what is next").count() >= 2, "the stand-in says back all it was told, the words of the person with it: {answer}");
        says(&mut conn, &session, generation + 1, "and then");
        until_said(&run.log, &session, "echo: and then");
        assert!(lines(&run.log, &session).iter().any(|line| line == "echo: and then"), "it is carried once");
    }
}

#[test]
fn with_work_in_the_background_the_program_stays_its_conversation_is_emptied_and_the_end_of_the_work_comes_to_the_new_one() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    // a task ends before the person writes again, or none does
    for (runs, left, full) in [("bg:2:end", 1, "tokens:401000:10:0:1050000"), ("bg:2", 2, "tokens:501000:10:0:1050000")] {
        let seen = lines(&run.log, &session).len();
        let since = || lines(&run.log, &session).split_off(seen);
        says(&mut conn, &session, generation, runs);
        wait_until(|| conn.session(&session)["background"] == 2);
        says(&mut conn, &session, generation, full);
        wait_until(|| since().iter().any(begins_anew));
        if left == 1 {
            wait_until(|| since().iter().any(|line| line.contains("the task has ended")));
        } else {
            says(&mut conn, &session, generation, "what is next");
            wait_until(|| since().iter().any(|line| line == "what is next" || (line.ends_with("what is next") && line.contains("echo"))));
        }
        nothing_waits(&folder, &session);
        wait_until(|| since().last().is_some_and(|line| line == "[turn completed]"));
        let after = conn.session(&session);
        assert_eq!(json!([after["generation"], after["state"], after["background"]]), json!([generation, "running", left]));
        let record = since();
        let new = anew(&record);
        let answer = new.join("\n");
        assert_eq!(new.iter().filter(|line| line.starts_with("echo: [from lico")).count(), 1, "{answer}");
        for part in ["fix the build", "b1 (command, since ", "goes on. The end of each of these comes to you as always"] {
            assert!(answer.contains(part), "{part} in {answer}");
        }
        assert_eq!(new.iter().filter(|line| *line == "[turn completed]").count(), 1, "{answer}");
        assert!(!new.iter().any(|line| line.starts_with(">> [from lico")), "{answer}");
    }
}

#[test]
fn codex_goes_on_in_a_new_thread_of_the_program_that_runs_and_the_end_of_its_command_brings_the_hand_over() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "writer");
    says(&mut conn, &session, generation, "left");
    wait_until(|| conn.session(&session)["background"] == 1);
    says(&mut conn, &session, generation, full("codex"));
    wait_until(|| lines(&run.log, &session).iter().any(begins_anew));
    let waits = std::fs::read_to_string(opening(&folder, &session)).unwrap();
    assert!(conn.session(&session)["background"] == 1 && waits.contains("(command, since "), "it goes on, and the new conversation is told of it: {waits}");
    std::fs::write(folder.join("codex_received.txt.end"), "").unwrap();
    nothing_waits(&folder, &session);
    wait_until(|| lines(&run.log, &session).last().is_some_and(|line| line == "[turn completed]") && conn.session(&session).get("background").is_none_or(|left| *left == 0));
    let after = conn.session(&session);
    assert_eq!(json!([after["generation"], after["state"]]), json!([generation, "running"]));
    let record = lines(&run.log, &session);
    let new = anew(&record);
    let answer = new.join("\n");
    for part in ["echo: [from lico", "fix the build", "make all", "all made"] {
        assert!(answer.contains(part), "{part} in {answer}");
    }
    assert_eq!(new.iter().filter(|line| *line == "[turn completed]").count(), 1, "{answer}");
}

#[test]
fn when_no_new_program_starts_the_session_stays_on_its_earlier_conversation_and_it_is_not_tried_again() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    // the program of Claude is a link, so that it can go away
    let mut args = three_programs(&folder, "yes");
    let at = args.iter().position(|arg| arg == "--claude").unwrap() + 1;
    let (real, link) = (args[at].clone(), folder.join("claude-program"));
    std::os::unix::fs::symlink(&real, &link).unwrap();
    args[at] = link.clone().into();
    let run = host(&folder, Start::default().args(args));
    let mut conn = run.conn();
    let went_on = || lines(&run.log, &session_of(&folder)).iter().any(begins_anew);
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    std::fs::remove_file(&link).unwrap();
    says(&mut conn, &session, generation, full("claude"));
    wait_until(|| conn.session(&session)["state"] == "disconnected");
    wait_until(|| !opening(&folder, &session).exists());
    assert!(!went_on());
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let generation = generation_of(&mut conn, &session);
    let again = conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}))["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": session, "generation": again, "request_id": "r-full-again", "text": full("claude")}));
    wait_until(|| lines(&run.log, &session).iter().filter(|line| line.contains("token usage reported")).count() == 2);
    tells(&mut conn, &session, "still here");
    wait_until(|| lines(&run.log, &session).iter().any(|line| line == "echo: still here"));
    assert!(generation_of(&mut conn, &session) == again && !went_on());
}

/// The one session of a host.
fn session_of(folder: &Folder) -> String {
    let all: Value = serde_json::from_slice(&std::fs::read(folder.join("registry/sessions.json")).unwrap()).unwrap();
    text(&all["sessions"][0]["session"]).to_string()
}

#[test]
fn a_shortening_that_the_person_asks_for_is_said_in_the_record_keeps_the_program_and_waits_for_the_end_of_a_turn() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    conn.ok(json!({"op": "settings.set", "goes_on": false})); // else the conversation goes on by itself instead
    let mut last = None;
    // (agy says what it holds with its next answer)
    for (kind, left) in [("claude", json!(9000)), ("codex", json!(5600)), ("agy", Value::Null)] {
        let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("writer-{kind}"));
        says(&mut conn, &session, generation, full(kind));
        wait_until(|| context_used(&mut conn, &session) == 301000);
        says(&mut conn, &session, generation, "/compact");
        wait_until(|| lines(&run.log, &session).iter().any(|line| line.starts_with("[compacted]")));
        assert_eq!(context_used(&mut conn, &session), left, "{kind}");
        let now = conn.session(&session);
        assert_eq!(json!([now["generation"], now["state"]]), json!([generation, "running"]), "{kind}");
        last = Some((session, generation));
    }
    let (session, generation) = last.unwrap();
    says(&mut conn, &session, generation, "stall");
    until_said(&run.log, &session, "stalling");
    conn.ok(json!({"op": "input", "session": session, "generation": generation, "request_id": "later", "text": "/compact"}));
    assert_eq!(conn.ok(json!({"op": "input.status", "session": session, "request_id": "later"}))["state"], "accepted", "it is no word into the turn that runs");
}

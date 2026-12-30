//! A session goes on in an empty context and stays the session it was: when the person resets it (`session.renew`), and by itself near its limit, also while something runs in the background.

use lico_stage::accounts::{account, home_of};
use lico_stage::flows::{says, session_with_a_turn, three_programs};
use lico_stage::{host, lines, new_session, seeds, wait_for, wait_until, Conn, Folder, Start};
use serde_json::{json, Value};
use std::path::PathBuf;

use crate::talks::common::{begins_anew, echoed, generation_of, host_that_goes_on, input, kept_of, known, laden, mode, nothing_of_it_is_lost, place, replies, said, tells, text, until_idle, until_said, valid};
use crate::shared::board_ok as ok;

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
        if kind == "claude" {
            // nothing was cut, so no turn is spent: the words stand before the next message
            assert!(!lines(&run.log, &session).iter().any(|line| line.contains("[from lico")) && after["activity"] != "working", "{after}");
            tells(&mut conn, &session, "what is next");
            until_said(&run.log, &session, "[end of the hand-over]");
        } else {
            until_said(&run.log, &session, "Then wait for the person.");
        }
        let record = lines(&run.log, &session);
        let told = anew(&record).iter().find_map(|line| line.strip_prefix(if kind == "claude" { "echo: " } else { ">> " }).filter(|line| line.starts_with("[from lico"))).unwrap();
        assert!(told.ends_with("| new context]"), "{told}");
        // the record shows the beginning of a long input; the stand-in says back all it was told
        let answer = record.iter().position(|line| *line == format!("echo: {told}")).unwrap();
        let whole = record[answer..].join("\n");
        for part in ["  fix the build", "  echo: fix the build", "The person:", "  the parser is half done", project.to_str().unwrap(), text(&reply["path"])] {
            assert!(whole.contains(part), "{kind}: {part} in {whole}");
        }
        let file = PathBuf::from(text(&reply["path"]));
        assert!(std::fs::read_to_string(&file).unwrap().contains("echo: fix the build") && mode(&file) == 0o600);
        assert_eq!(record.iter().any(|line| line.starts_with("[host notice]")), kind != "claude", "the hand-over is a notice, or no line at all: the chat shows the line of the new context, not the text");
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
    // codex: an agy whose turn runs is not cut any more (M36-P08, `shorter.rs`)
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "writer");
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
fn what_was_on_goes_on_without_the_person_the_goal_the_swarm_and_the_background_work() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let renewed = |conn: &mut Conn, session: &str| {
        let generation = generation_of(conn, session);
        valid(conn, renew(session, generation));
    };
    // the last conversation of the record
    let since = |session: &str| {
        let record = lines(&run.log, session);
        let at = record.iter().rposition(begins_anew).expect("it went on");
        record[at..].to_vec()
    };
    // a goal of Codex, whole, stands in the new conversation as it stood
    let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "painter");
    let goal = format!("a better picture\n{}", "of the garden ".repeat(30));
    for (word, state) in [(format!("/goal {goal}"), "active"), ("/goal pause".to_string(), "paused")] {
        tells(&mut conn, &session, &word);
        wait_until(|| conn.session(&session)["goal"]["state"] == state);
        renewed(&mut conn, &session);
        wait_until(|| conn.session(&session)["goal"]["state"] == state);
        let kept: Value = serde_json::from_slice(&std::fs::read(folder.join("codex_received.txt.goal")).unwrap()).unwrap();
        assert_eq!(json!([kept["objective"], kept["status"]]), json!([goal.trim(), state]));
        assert!(state == "paused" || since(&session).iter().any(|line| line.starts_with("The turn was cut by this.")), "a goal at work goes on: {:?}", since(&session));
    }
    // a swarm of agy: the command stands first in what the program is given, and the record keeps the words of Lico only
    let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, "agy", "swarmer");
    let held = known(&folder, &session);
    let swarm = folder.join("home/.gemini/antigravity-cli/brain").join(&held).join(".system_generated/swarm");
    std::fs::create_dir_all(&swarm).unwrap();
    let member = |role: &str, talk: &str, wake: &str| json!({"role": role, "conversation_id": talk, "model": "neon", "wake_mode": wake, "killed": false});
    let members = json!({"title": "Port", "members": {"lead": member("coordinator", &held, "mentions"), "porter": member("worker", "c-1", "working")}});
    std::fs::write(swarm.join("members.json"), members.to_string()).unwrap();
    renewed(&mut conn, &session);
    for part in ["echo: /swarm", "The turn was cut by this."] {
        wait_until(|| since(&session).iter().any(|line| line.contains(part)));
    }
    let record = since(&session);
    assert!(record.iter().find(|line| line.starts_with(">> ")).unwrap().starts_with(">> [from lico | "), "{record:?}");
    for part in ["you are its coordinator", "porter (neon), at work"] {
        assert!(record.join("\n").contains(part), "{part} in {record:?}");
    }
    // what ran in the background is named with the truth of it: the commands of Codex end with the program (those of agy do not), and those of Claude go on in the program that stays
    for (kind, runs, background, name, told, not) in [("claude", "bg:2", 2, "b1 (command, since ", "goes on. The end of each of these comes to you as always", "start it again now"), ("codex", "left", 1, "(command, since ", "start it again now, without asking", "goes on. The end")] {
        let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("builder-{kind}"));
        tells(&mut conn, &session, runs);
        wait_until(|| conn.session(&session)["background"] == background);
        renewed(&mut conn, &session);
        if kind == "claude" {
            assert_eq!(conn.session(&session)["background"], background);
            tells(&mut conn, &session, "what is next"); // (nothing was cut: no turn was spent on it)
        }
        wait_until(|| since(&session).iter().any(|line| line.contains(name)));
        let words = since(&session).join("\n");
        assert!(words.contains(told) && !words.contains(not), "{kind}: {words}");
    }
}

#[test]
fn near_its_limit_long_work_is_stopped_between_two_steps_and_goes_on_by_itself_in_an_empty_context() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    // far from the limit every step is made
    tells(&mut conn, &session, "steps:3:90000");
    until_said(&run.log, &session, "all steps are done");
    until_idle(&mut conn, &session);
    // the program is started again, or stays because of what it runs
    for background in [0, 2] {
        if background > 0 {
            tells(&mut conn, &session, "bg:2");
            wait_until(|| conn.session(&session)["background"] == 2);
            until_idle(&mut conn, &session);
        }
        let (generation, seen) = (generation_of(&mut conn, &session), lines(&run.log, &session).len());
        let since = || lines(&run.log, &session).split_off(seen);
        tells(&mut conn, &session, &format!("steps:9:{}", 301_000 + background));
        wait_until(|| since().iter().any(|line| line.ends_with("Go on with the work from where it stopped.")));
        wait_until(|| since().last().is_some_and(|line| line == "[turn completed]"));
        until_idle(&mut conn, &session);
        let (record, after) = (since(), conn.session(&session));
        let begins = record.iter().position(begins_anew).unwrap();
        let (old, new) = (&record[..begins], record[begins..].join("\n"));
        let has = |line: &str| old.iter().any(|one| one == line);
        assert!(has("it stands at 0") && has("step 1") && !has("step 2"), "its last word, one more step, and no other: {old:?}");
        assert!(!has("[turn completed]") && !record.iter().any(|line| ["[turn stopped]", "[turn failed]", "[compacted]"].iter().any(|end| line.starts_with(end))), "{record:?}");
        for part in ["stopped your work between two steps", "it stands at 0", "Your work is not done"] {
            assert!(new.contains(part), "{part} in {new}");
        }
        assert_eq!(new.contains("b1 (command, since "), background > 0, "{new}");
        assert_eq!(after["background"].as_i64().unwrap_or(0), background, "{after}");
        assert!(!record[begins..].iter().any(|line| line.starts_with(">> ")), "the person sees the work go on, and nothing else: {new}");
        assert_eq!(record.iter().filter(|line| *line == "[turn completed]").count(), 1, "{record:?}");
        assert_eq!(json!([after["state"], after["generation"]]), json!(["running", generation + i64::from(background == 0)]));
        nothing_waits(&folder, &session);
    }
}

#[test]
fn work_for_another_session_that_goes_on_in_an_empty_context_still_answers_the_one_that_asked() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let [asks, works] = ["asks", "works"].map(|name| session_with_a_turn(&mut conn, &run.log, &project, "claude", name).0);
    let started = conn.ok(json!({"op": "call.start", "from": asks, "to": works, "text": "steps:9:301000"}));
    wait_until(|| lines(&run.log, &works).iter().any(begins_anew));
    let call = &started["call"]["call_id"];
    wait_until(|| !replies(&mut conn, call).is_empty());
    until_said(&run.log, &asks, "from 'works'");
    let replies = replies(&mut conn, call);
    // (the stand-in says back what it was told)
    assert!(replies.len() == 1 && replies[0].to_string().contains("Go on with the work from where it stopped"), "{replies:?}");
}

#[test]
fn a_conversation_whose_folder_is_gone_opens_to_be_read_and_no_program_is_started() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (work, conversation) = (account(&mut conn, "claude", "Work"), "0f0f0f0f-1111-4222-8333-444444444444");
    seeds::claude(&home_of(&folder, &work).join("claude"), "p-work", conversation, project.to_str().unwrap(), "fix the build", "it is mended", 1_700_000_000);
    std::fs::remove_dir_all(&project).unwrap();
    let asked = json!({"op": "session.create", "kind": "claude", "cwd": project, "account": work});
    assert_eq!(conn.refused(asked.clone()), "folder_missing", "a new session needs its folder");
    let mut again = asked;
    again["resume_id"] = conversation.into();
    let made = valid(&mut conn, again);
    assert_eq!(made["folder_gone"], true, "{made}");
    let session = text(&made["session"]).to_string();
    let reads = |conn: &mut Conn| {
        assert_eq!(conn.session(&session)["state"], "disconnected");
        let record = lines(&run.log, &session).join("\n");
        assert!(record.contains("fix the build") && record.contains("it is mended"), "{record}");
    };
    reads(&mut conn);
    assert_eq!(conn.refused(json!({"op": "session.resume", "session": session, "generation": made["generation"]})), "folder_missing");
    reads(&mut conn); // it stays there to be read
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

#[test]
fn what_waits_an_answer_that_is_owed_and_a_reply_that_was_held_back_go_over_a_reset() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let all = laden(&mut conn, &run.log, &project);
    let generation = generation_of(&mut conn, &all.works);
    valid(&mut conn, renew(&all.works, generation));
    nothing_of_it_is_lost(&mut conn, &run.log, &all, &all.works, "| new context]");
}

#[test]
fn what_comes_while_a_reset_runs_waits_for_the_new_program_and_a_picture_is_refused_with_the_truth() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (asks, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "asks");
    for kind in ["codex", "agy"] {
        let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("writer-{kind}"));
        until_idle(&mut conn, &session);
        let card = ok(&run, &project, &["board", "card", "put", &format!("Which way, {kind}?"), "--options", r#"["left","right"]"#, "--asker", &session])["card"].as_i64().unwrap();
        let hold = folder.join(&format!("{kind}_received.txt.hold"));
        std::fs::write(&hold, "").unwrap();
        let (mut other, request) = (run.conn(), renew(&session, generation));
        let call = std::thread::scope(|scope| {
            let reset = scope.spawn(move || valid(&mut other, request));
            wait_until(|| generation_of(&mut conn, &session) == generation + 1);
            assert_eq!(conn.session(&session)["state"], "running", "nobody is to open it again meanwhile");
            // (a window that has not heard of the change names the generation before it)
            conn.ok(input(&session, generation, "m1", "written meanwhile"));
            let call = conn.ok(json!({"op": "call.start", "from": asks, "to": session, "text": "asked meanwhile"}))["call"]["call_id"].take();
            conn.ok(json!({"op": "transfer.send", "from": asks, "to": session, "kind": "text", "text": "sent meanwhile"}));
            conn.ok(json!({"op": "decision.answer", "dir": project, "card": card, "option": "right", "note": "chosen meanwhile"}));
            let mut picture = input(&session, generation + 1, "m2", "look");
            picture["attachment"] = format!("{}.png", "0".repeat(32)).into();
            assert_eq!(conn.refused(picture), "busy", "not that the session is closed");
            assert!(!said(&run.log, &session, "[from lico"), "{kind}: the program is held back");
            std::fs::remove_file(&hold).unwrap();
            reset.join().unwrap();
            call
        });
        let since = || {
            let record = lines(&run.log, &session);
            record[record.iter().position(begins_anew).unwrap()..].to_vec()
        };
        // (what was written into the first turn may be answered in it)
        wait_until(|| ["| new context]", "written meanwhile", "asked meanwhile", "sent meanwhile"].iter().all(|words| !echoed(&since(), words).is_empty()));
        let at = ["| new context]", "written meanwhile", "asked meanwhile", "sent meanwhile"].map(|words| echoed(&since(), words)[0]);
        assert!(at.is_sorted(), "{kind}: {at:?} {:?}", since());
        wait_until(|| echoed(&since(), "chosen meanwhile").len() == 1); // (the answer of the card, by the clock of the host)
        wait_until(|| !replies(&mut conn, &call).is_empty());
        assert!(replies(&mut conn, &call)[0].to_string().contains("asked meanwhile"), "{kind}");
        until_idle(&mut conn, &session);
    }
}

#[test]
fn a_reset_whose_program_does_not_start_loses_nothing_and_the_session_goes_on_where_it_was() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    // the program of Claude is a link, so that it can go away
    let mut args = three_programs(&folder, "yes");
    let at = args.iter().position(|arg| arg == "--claude").unwrap() + 1;
    let (real, link) = (args[at].clone(), folder.join("claude-program"));
    std::os::unix::fs::symlink(&real, &link).unwrap();
    args[at] = link.clone().into();
    let run = host(&folder, Start::default().args(args).args(["--codex-arg", "--own-numbers"]));
    let mut conn = run.conn();
    // Codex begins no new conversation and takes the earlier one up again, with its goal
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "painter");
    let first = known(&folder, &session);
    tells(&mut conn, &session, "/goal a better picture");
    wait_until(|| conn.session(&session)["goal"]["state"] == "active");
    std::fs::write(folder.join("codex_received.txt.goal_end"), "paused").unwrap();
    wait_until(|| conn.session(&session)["goal"]["state"] == "paused");
    until_idle(&mut conn, &session);
    let refuses = folder.join("codex_received.txt.refuse_new");
    std::fs::write(&refuses, "").unwrap();
    assert_eq!(conn.refused(renew(&session, generation)), "busy");
    let now = conn.session(&session);
    assert_eq!(json!([now["state"], now["goal"]["state"]]), json!(["running", "paused"]), "{now}");
    tells(&mut conn, &session, "still here");
    until_said(&run.log, &session, "echo: still here");
    assert!(!lines(&run.log, &session).iter().any(begins_anew) && known(&folder, &session) == first);
    // no program of Claude starts at all: the session is closed, and holds what it held until it is opened again
    let all = laden(&mut conn, &run.log, &project);
    std::fs::write(folder.join("claude_received.txt.die_at_clear"), "").unwrap(); // (the one that runs is emptied, and ends for it)
    std::fs::remove_file(&link).unwrap();
    let generation = generation_of(&mut conn, &all.works);
    conn.refused(renew(&all.works, generation));
    assert_eq!(conn.session(&all.works)["state"], "disconnected");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let generation = generation_of(&mut conn, &all.works);
    conn.ok(json!({"op": "session.resume", "session": all.works, "generation": generation}));
    for words in ["echo: the first that waits", "echo: the second that waits", "echo: [peer reply from 'helps'"] {
        wait_until(|| said(&run.log, &all.works, words));
    }
    assert!(!lines(&run.log, &all.works).iter().any(begins_anew));
    wait_until(|| !replies(&mut conn, &all.call).is_empty());
    assert!(replies(&mut conn, &all.call)[0].to_string().contains("Go on with the work from where it stopped"), "the work that was cut goes on, and its end is the answer");
}

#[test]
fn a_session_of_agy_that_is_reset_keeps_the_model_and_the_effort_it_ran_on() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    account(&mut conn, "agy", "One"); // (the planner and the executor stand in the settings of its home)
    let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, "agy", "writer");
    until_idle(&mut conn, &session);
    wait_until(|| conn.ok(json!({"op": "session.choices", "session": session}))["ready"] == true);
    let on = |folder_line: &str, conn: &mut Conn, times: usize| {
        until_idle(conn, &session);
        let generation = generation_of(conn, &session);
        conn.ok(input(&session, generation, &format!("on-{times}"), "model?"));
        wait_until(|| lines(&run.log, &session).iter().filter(|line| line.starts_with("on: ")).count() == times);
        assert_eq!(lines(&run.log, &session).iter().rfind(|line| line.starts_with("on: ")).unwrap(), folder_line);
    };
    conn.ok(json!({"op": "session.choose", "session": session, "generation": generation, "model": "gemini-4-carbon", "effort": "low"}));
    on("on: gemini-4-carbon/low", &mut conn, 1);
    until_idle(&mut conn, &session);
    conn.ok(json!({"op": "session.choose", "session": session, "generation": generation, "planner": "gemini-4-neon-high", "executor": "gemini-4-carbon-low"}));
    let roles = |conn: &mut Conn| {
        let said = conn.ok(json!({"op": "session.choices", "session": session}))["roles"].take();
        json!([said["planner"], said["executor"]])
    };
    valid(&mut conn, renew(&session, generation));
    on("on: gemini-4-carbon/low", &mut conn, 2);
    assert_eq!(roles(&mut conn), json!(["gemini-4-neon-high", "gemini-4-carbon-low"]), "the planner and the executor of an Orchestrator too");
    // the family it begins with, on another effort
    let generation = generation_of(&mut conn, &session);
    until_idle(&mut conn, &session);
    conn.ok(json!({"op": "session.choose", "session": session, "generation": generation, "model": "gemini-4-neon", "effort": "medium"}));
    on("on: gemini-4-neon/medium", &mut conn, 3);
    valid(&mut conn, renew(&session, generation));
    on("on: gemini-4-neon/medium", &mut conn, 4);
}

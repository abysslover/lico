//! A conversation goes on in another program: from a file with Lico's own record of it, in a new session beside the old one (`session.continue`), or in the place of the old one, which ends
//! (`session.renew` with a `kind`). The stand-ins open the file that the first input names and begin their answer with the code in it; with `--reads no` they do not open it.

use lico_stage::flows::{host_of_three, session_with_a_turn, verdict};
use lico_stage::http::{api, ToolDoor};
use lico_stage::model_server::ModelServer;
use lico_stage::{lines, new_session, wait_until, Conn, Folder};
use serde_json::{json, Value};
use std::path::Path;

use crate::talks::common::{answer, asked, begins_anew, code_in, generation_of, input, kept_of, laden, listed, mode, nothing_of_it_is_lost, place, printed, read_the_file, refused_at_both_doors, tells, text, three_with_http, until_idle, until_said, valid, waiting};

const KINDS: [&str; 3] = ["claude", "codex", "agy"];

/// Every program with every other one.
fn pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    KINDS.into_iter().flat_map(|from| KINDS.into_iter().filter(move |to| *to != from).map(move |to| (from, to)))
}

/// The name of a program as a person reads it.
fn called(kind: &str) -> &str {
    match kind {
        "claude" => "Claude",
        "codex" => "Codex",
        _ => "agy",
    }
}

fn continued(session: &str, kind: &str) -> Value {
    json!({"op": "session.continue", "session": session, "kind": kind})
}

#[test]
fn a_conversation_of_each_program_goes_on_in_each_other_one_which_reads_its_record_in_a_new_session_of_the_same_name_and_folder() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    let sources = KINDS.map(|kind| session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("writer-{kind}")).0);
    for (from, to) in pairs() {
        let (source, name) = (&sources[KINDS.iter().position(|kind| *kind == from).unwrap()], format!("writer-{from}"));
        let reply = valid(&mut conn, continued(source, to));
        let new = text(&reply["session"]);
        assert_ne!(new, source);
        assert_eq!(json!([reply["from"], reply["kind"], reply["pending"], reply["again"], reply["left_out"]]), json!([source, to, true, false, 0]), "{reply}");
        assert!(reply["records"].as_i64().unwrap() >= 2, "{reply}");
        let file = Path::new(text(&reply["path"]));
        assert!(file.starts_with(folder.path()) && mode(file) == 0o600, "{}", file.display());
        let record = std::fs::read_to_string(file).unwrap();
        assert!(record.starts_with("# Lico session record\n"), "{record}");
        for part in [&format!("program: {}\n", called(from)), ">> fix the build", "echo: fix the build", &format!("\"{name}\"")] {
            assert!(record.contains(part), "{from} to {to}: {part} in {record}");
        }
        read_the_file(&run.log, new, &code_in(&record), &["This is a continuation of Lico session"]);
        let entry = conn.session(new);
        assert_eq!(json!([entry["provider"], entry["name"], entry["cwd"]]), json!([to, name, project]));
        assert_eq!(json!([conn.session(source)["name"], conn.session(source)["state"]]), json!([name, "running"]), "the old session is as it was");
    }
}

#[test]
fn a_program_that_does_not_open_the_file_is_said_and_the_person_can_send_it_again_with_a_new_file_and_a_new_code() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "no");
    let mut conn = run.conn();
    let (source, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    let first = valid(&mut conn, continued(&source, "codex"));
    let new = text(&first["session"]);
    assert_eq!(verdict(&run.log, new), ["[continued no]"]);
    let before = listed(&mut conn);
    let mut request = continued(&source, "codex");
    request["again"] = new.into();
    let again = valid(&mut conn, request);
    assert_eq!(json!([again["session"], again["again"]]), json!([new, true]));
    assert_ne!(again["path"], first["path"]);
    wait_until(|| verdict(&run.log, new).len() == 2);
    assert_eq!(listed(&mut conn), before, "no session was made by the second");
    let [one, two] = [&first, &again].map(|reply| code_in(&std::fs::read_to_string(text(&reply["path"])).unwrap()));
    assert_ne!(one, two, "a new code each time");
}

#[test]
fn what_cannot_go_on_elsewhere_is_refused_by_name_at_every_door_and_each_door_carries_what_can() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let (run, token) = three_with_http(&folder);
    let mut conn = run.conn();
    let (fresh, _) = new_session(&mut conn, "claude", json!({"cwd": project}));
    let (said, _) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "writer");
    let before = listed(&mut conn);
    // (the second is asked for its own program, the last for one that is none of the three)
    for (session, kind, word) in [("s0000000000000000", "codex", "unknown_session"), (&said, "codex", "bad_request"), (&fresh, "codex", "no_conversation_yet"), (&said, "terminal", "bad_request")] {
        refused_at_both_doors(&mut conn, &run, &token, &continued(session, kind), word);
    }
    let by_line = run.cli(&["session", "continue", &fresh, "codex"]);
    assert!(by_line.status.code() == Some(2) && String::from_utf8_lossy(&by_line.stdout).contains("no_conversation_yet"), "{by_line:?}");
    assert_eq!(run.cli(&["session", "continue", &fresh]).status.code(), Some(1), "no program is a wrong use");
    assert_eq!(listed(&mut conn), before, "a refused request made no session");
    let (status, reply) = api(run.http_port.unwrap(), &token, "POST", "/v1", Some(continued(&said, "agy")));
    assert_eq!((status, json!([reply["ok"], reply["from"], reply["kind"]])), (200, json!([1, said, "agy"])));
    assert_eq!(printed(&run, &["session", "continue", &said, "claude"])["kind"], "claude");
}

/// A session goes on in `kind`: a new session with its name and its folder, and the earlier one is closed. The new session.
#[track_caller]
fn moved(conn: &mut Conn, session: &str, kind: &str, more: Value) -> String {
    let old = conn.session(session);
    let mut request = json!({"op": "session.renew", "session": session, "generation": old["generation"], "kind": kind});
    request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let reply = valid(conn, request);
    let new = text(&reply["session"]);
    assert!(reply["kind"] == kind && new != session && reply["name"] == old["name"], "{reply}");
    let entry = conn.session(new);
    assert_eq!(json!([entry["provider"], entry["state"], entry["name"], entry["cwd"]]), json!([kind, "running", old["name"], old["cwd"]]));
    assert_eq!(conn.session(session)["state"], "disconnected", "it ends, and its conversation stays");
    new.to_string()
}

#[test]
fn a_session_goes_on_in_every_other_program_with_its_name_its_folder_and_what_was_said_and_ends() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    for (from, to) in pairs() {
        let (source, _) = session_with_a_turn(&mut conn, &run.log, &project, from, &format!("{from}-to-{to}"));
        let new = moved(&mut conn, &source, to, json!({}));
        let record = until_said(&run.log, &new, "echo: [from lico |");
        let above = &record[..record.iter().position(begins_anew).unwrap()];
        assert!(above.contains(&">> fix the build".into()) && above.iter().any(|line| line.contains("echo: fix the build")), "what was said before stands above the line where it went on: {record:?}");
        wait_until(|| kept_of(&folder, &new).0.is_some()); // (a program may name its conversation only with its first answer)
        let ((own, earlier), before) = (kept_of(&folder, &new), kept_of(&folder, &source).0.unwrap());
        assert!(earlier == [(from.to_string(), before.clone())] && own != Some(before), "{own:?} {earlier:?}");
        let words = format!("in {}, as the person chose. It ran in {} until now", called(to), called(from));
        wait_until(|| {
            let whole = lines(&run.log, &new).join("\n");
            [&words, "  fix the build", "  echo: fix the build"].iter().all(|part| whole.contains(part))
        });
    }
}

#[test]
fn the_answer_to_a_decision_reaches_the_session_that_goes_on_with_the_work_and_not_the_one_that_ended() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    let (source, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    let options = json!([{"id": "A", "text": "ship it", "pro": "fast", "con": "unreviewed"}, {"id": "B", "text": "wait", "pro": "safe", "con": "slow"}]).to_string();
    let asked = ToolDoor::of(folder.path(), &source).tool("decision", json!({"action": "ask", "title": "Ship the build?", "options": options, "recommend": "A, it is small"}));
    assert_ne!(asked["isError"], true, "{asked}");
    let card = serde_json::from_str::<Value>(text(&asked["content"][0]["text"])).unwrap()["card"].take();
    let new = moved(&mut conn, &source, "codex", json!({}));
    until_said(&run.log, &new, "echo: [from lico |");
    until_idle(&mut conn, &new);
    conn.ok(json!({"op": "decision.answer", "dir": project, "card": card, "option": "A", "note": ""}));
    let told = format!("| decision {card}]");
    until_said(&run.log, &new, &told);
    assert!(!lines(&run.log, &source).iter().any(|line| line.contains(&told)), "the one that ended hears nothing");
}

#[test]
fn a_local_model_takes_a_conversation_over_without_a_path_of_its_record_goes_on_with_it_and_gives_it_back() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "yes");
    let server = ModelServer::chats(&["tiny-llama"], "it is taken over");
    let mut conn = run.conn();
    let (source, generation) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    assert_eq!(conn.refused(json!({"op": "session.renew", "session": source, "generation": generation, "kind": "local"})), "bad_request", "which model is the person's to say");
    assert_eq!(conn.session(&source)["state"], "running", "nothing ended");
    let local = moved(&mut conn, &source, "local", json!({"endpoint": format!("127.0.0.1:{}", server.port), "api": "openai", "model": "tiny-llama"}));
    until_said(&run.log, &local, "it is taken over");
    let told = server.bodies()[0]["messages"].to_string();
    // (the record is in the folder where this host keeps what it hands over; the folder of the work may be named)
    assert!(told.contains("fix the build") && !told.contains(folder.join("handoff").to_str().unwrap()) && !told.contains("The whole record is in"), "it opens no file: {told}");
    until_idle(&mut conn, &local);
    let generation = generation_of(&mut conn, &local);
    let same = valid(&mut conn, json!({"op": "session.renew", "session": local, "generation": generation}));
    assert_eq!(same["kind"], "local");
    let again = text(&same["session"]);
    wait_until(|| server.bodies().len() >= 2 && conn.session(again)["activity"] == "idle");
    let back = moved(&mut conn, again, "codex", json!({}));
    until_said(&run.log, &back, "It ran in a local model until now");
}

#[test]
fn a_session_without_a_name_gets_one_as_the_person_names_the_others_and_a_pinned_bot_stays_where_it_is() {
    let folder = Folder::new();
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    let unnamed = |conn: &mut Conn, project: &str| {
        let (session, generation) = new_session(conn, "claude", json!({"cwd": place(&folder, project)}));
        tells(conn, &session, "fix the build");
        until_said(&run.log, &session, "echo: fix the build");
        json!({"op": "session.renew", "session": session, "generation": generation})
    };
    let request = unnamed(&mut conn, "projects/17_lico");
    assert_eq!(valid(&mut conn, request.clone())["name"], "Lico", "nothing to learn from: the project of its folder");
    assert_eq!(conn.session(text(&request["session"]))["name"], "Lico", "and it keeps that name");
    for (project, name) in [("projects/03_word_list", "My-WordList-Review"), ("projects/SEG_eyes", "My-SEG-Review")] {
        new_session(&mut conn, "claude", json!({"cwd": place(&folder, project), "name": name}));
    }
    let mut request = unnamed(&mut conn, "projects/21_garden");
    request["kind"] = "agy".into();
    assert_eq!(valid(&mut conn, request)["name"], "My-Garden-Review");
    let pinned = conn.ok(json!({"op": "bot.pin", "dir": place(&folder, "projects/bot"), "kind": "claude"}));
    let bot = text(&pinned["session"]);
    tells(&mut conn, bot, "fix the build");
    until_said(&run.log, bot, "echo: fix the build");
    let generation = generation_of(&mut conn, bot);
    assert_eq!(conn.refused(json!({"op": "session.renew", "session": bot, "generation": generation, "kind": "codex"})), "bot_pinned");
    assert_eq!(conn.session(bot)["state"], "running");
}

#[test]
fn what_lico_holds_for_a_session_goes_with_it_into_another_program_and_its_calls_are_those_of_the_new_one() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    let all = laden(&mut conn, &run.log, &project);
    let new = moved(&mut conn, &all.works, "codex", json!({}));
    nothing_of_it_is_lost(&mut conn, &run.log, &all, &new, "| new context]");
    // the one that asked goes on with the call, and the session that ended is asked nothing
    let ended = lines(&run.log, &all.works).len();
    let call = conn.ok(json!({"op": "call.get", "call": all.call}))["call"].take();
    assert!([&call["session_a"], &call["session_b"]].contains(&&Value::from(new.as_str())), "{call}");
    conn.ok(json!({"op": "call.say", "call": all.call, "text": "and then", "to": new}));
    until_said(&run.log, &new, "and then");
    assert_eq!(lines(&run.log, &all.works).len(), ended);
}

#[test]
fn a_program_that_does_not_come_up_leaves_the_session_as_it_was_and_no_second_one_beside_it() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    let all = laden(&mut conn, &run.log, &project);
    let (painter, _) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "painter");
    until_idle(&mut conn, &painter);
    let before = listed(&mut conn);
    for (session, to) in [(&all.works, "agy"), (&all.works, "codex"), (&painter, "claude")] {
        let dies = folder.join(&format!("{to}_received.txt.die"));
        std::fs::write(&dies, "").unwrap();
        let was = conn.session(session);
        conn.refused(json!({"op": "session.renew", "session": session, "generation": was["generation"], "kind": to}));
        std::fs::remove_file(&dies).unwrap();
        let now = conn.session(session);
        assert_eq!(json!([now["state"], now["generation"], now["activity"], now["name"]]), json!(["running", was["generation"], was["activity"], was["name"]]), "{to}");
        assert_eq!(listed(&mut conn), before, "{to}");
    }
    let new = moved(&mut conn, &all.works, "agy", json!({}));
    nothing_of_it_is_lost(&mut conn, &run.log, &all, &new, "| new context]");
}

#[test]
fn what_the_agent_asked_the_person_for_is_answered_in_the_session_that_goes_on_with_the_work() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    let (source, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    let (helps, _) = session_with_a_turn(&mut conn, &run.log, &project, "codex", "helps");
    conn.ok(json!({"op": "settings.set", "agent_talk": false}));
    let sent = ToolDoor::of(folder.path(), &source).tool("send", json!({"to": helps, "text": "look at the build"}));
    assert_ne!(sent["isError"], true, "{sent}");
    let card = asked(&mut conn, &source)[0].clone();
    let new = moved(&mut conn, &source, "agy", json!({}));
    let there = asked(&mut conn, &new);
    assert_eq!(json!([there.len(), there[0]["prompt"]]), json!([1, card["prompt"]]), "{there:?}");
    assert!(waiting(&mut conn, &source).is_empty(), "there is one card for it");
    let generation = generation_of(&mut conn, &new);
    conn.ok(answer(&new, generation, &there[0]["approval_id"], "allow"));
    until_said(&run.log, &helps, "look at the build");
}

#[test]
fn a_session_whose_last_turn_failed_goes_on_without_waiting_and_an_explicit_stop_still_waits() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    // 1. Claude hits auth failure (twice) and is switched to agy and codex: resumes immediately, without failure-note spam crowding out context
    for to in ["agy", "codex"] {
        let (source, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", &format!("failed-{to}"));
        until_idle(&mut conn, &source);
        let generation = generation_of(&mut conn, &source);
        conn.ok(input(&source, generation, &format!("auth-1-{to}"), "authfail"));
        until_said(&run.log, &source, "[turn failed]");
        until_idle(&mut conn, &source);
        conn.ok(input(&source, generation, &format!("auth-2-{to}"), "authfail"));
        wait_until(|| lines(&run.log, &source).iter().filter(|l| l.starts_with("[turn failed]")).count() == 2);
        until_idle(&mut conn, &source);
        let new = moved(&mut conn, &source, to, json!({}));
        until_said(&run.log, &new, "did not finish its last turn");
        until_idle(&mut conn, &new);
        let record = lines(&run.log, &new);
        let after = record[record.iter().position(begins_anew).unwrap()..].join("\n");
        for part in ["did not finish its last turn", "without waiting to be asked", "already on disk", "  echo: fix the build"] {
            assert!(after.contains(part), "{to}: {part} in {after}");
        }
        assert!(!after.contains("Then wait for the person."), "{to}: {after}");
        assert!(!after.contains("  [account issue]") && !after.contains("  [turn failed]"), "{to}: failure spam leaked into hand-over: {after}");
    }
    // 2. Claude whose turn was explicitly stopped by the person still waits when switched
    let (stopped, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "stopped");
    until_idle(&mut conn, &stopped);
    tells(&mut conn, &stopped, "slow:900");
    until_said(&run.log, &stopped, "tick 0");
    let generation = generation_of(&mut conn, &stopped);
    conn.ok(json!({"op": "session.interrupt", "session": stopped, "generation": generation}));
    until_said(&run.log, &stopped, "[turn stopped]");
    until_idle(&mut conn, &stopped);
    let moved_stopped = moved(&mut conn, &stopped, "agy", json!({}));
    until_said(&run.log, &moved_stopped, "Then wait for the person.");
    let stopped_record = lines(&run.log, &moved_stopped);
    let stopped_after = stopped_record[stopped_record.iter().position(begins_anew).unwrap()..].join("\n");
    assert!(!stopped_after.contains("did not finish its last turn"), "{stopped_after}");
    // 3. Claude Exit and Continue (here) after a failed turn resumes immediately without claiming Lico stopped its work
    let (here_failed, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "here-failed");
    until_idle(&mut conn, &here_failed);
    tells(&mut conn, &here_failed, "authfail");
    until_said(&run.log, &here_failed, "[turn failed]");
    until_idle(&mut conn, &here_failed);
    let generation = generation_of(&mut conn, &here_failed);
    valid(&mut conn, json!({"op": "session.renew", "session": here_failed, "generation": generation}));
    until_said(&run.log, &here_failed, "Go on with the work from where it stopped.");
    until_idle(&mut conn, &here_failed);
    let here_record = lines(&run.log, &here_failed);
    let here_after = here_record[here_record.iter().position(begins_anew).unwrap()..].join("\n");
    assert!(here_after.contains("did not finish its last turn") && here_after.contains("without waiting to be asked"), "{here_after}");
    assert!(!here_after.contains("Lico stopped your work"), "{here_after}");
}

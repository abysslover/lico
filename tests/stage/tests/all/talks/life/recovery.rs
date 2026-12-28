//! What is there again after the host was killed: every session with its history, closed until a person opens it, and nothing that was torn or deleted.

use lico_stage::accounts::account;
use lico_stage::flows::{host_of_three, says};
use lico_stage::{proc, build, calls, host, lines, new_session, registered, wait_for, wait_until, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

use crate::talks::common::{host_of, input, listed, mode, text, unbroken, until_said, valid};

/// The sessions the registry holds, in its order.
fn written(folder: &Folder) -> Vec<String> {
    let read = || serde_json::from_slice::<Value>(&std::fs::read(folder.join("registry/sessions.json")).ok()?).ok();
    read().map_or(Vec::new(), |all| all["sessions"].as_array().unwrap().iter().map(|entry| text(&entry["session"]).to_string()).collect())
}

/// What the host shows of a session.
fn shown(conn: &mut Conn, session: &str) -> Vec<String> {
    conn.ok(json!({"op": "snapshot", "session": session}))["lines"].as_array().unwrap().iter().map(|line| text(&line[1]).to_string()).collect()
}

/// The files of the log of a session whose name ends in `end`, in order.
fn files(run: &Host, session: &str, end: &str) -> Vec<PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(&run.log).unwrap().flatten().map(|entry| entry.path()).collect();
    all.retain(|at| at.file_name().unwrap().to_str().is_some_and(|name| name.starts_with(session) && name.ends_with(end)));
    all.sort();
    all
}

fn recovered(shown: &[String]) -> Vec<&String> {
    shown.iter().filter(|line| line.starts_with("[log recovered")).collect()
}

/// One turn, to its end.
#[track_caller]
fn turn(conn: &mut Conn, run: &Host, session: &str, generation: i64, id: &str, words: &str) {
    conn.ok(input(session, generation, id, words));
    until_said(&run.log, session, &format!("echo: {words}"));
    wait_until(|| conn.session(session).get("busy_since").is_none());
}

#[test]
fn a_host_that_was_killed_shows_every_session_again_closed_in_its_order_with_its_account_and_its_whole_history() {
    let folder = Folder::new();
    let mut run = host_of(&folder, "codex");
    let mut conn = run.conn();
    let work = account(&mut conn, "codex", "Work");
    let mut made = || new_session(&mut conn, "codex", json!({"account": work}));
    let ((first, _), (kept, generation), (gone, gone_generation)) = (made(), made(), made());
    for k in 0..3 {
        // (one turn at a time: words into a running turn are another thing)
        turn(&mut conn, &run, &kept, generation, &format!("h-{k}"), &format!("hello 한글 {k}"));
    }
    valid(&mut conn, json!({"op": "session.purge", "session": gone, "generation": gone_generation}));
    wait_until(|| registered(&folder, &kept).is_some_and(|entry| entry["provider_session"].is_string()) && written(&folder) == [first.clone(), kept.clone()]);
    assert_eq!(listed(&mut conn), [first.clone(), kept.clone()], "in the order in which they were opened");
    // the last line the host holds is on the disk
    let last = wait_for(|| lico_stage::records(&run.log, &kept).last().map(|(seq, _)| *seq).filter(|seq| conn.session(&kept)["seq"] == *seq));
    assert_eq!(files(&run, &gone, ".seg"), [PathBuf::new(); 0]);
    // the person moves a tab: before another, or last
    let mut place = |more: Value| {
        let mut request = json!({"op": "session.place", "session": first});
        request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        conn.call(request)
    };
    assert_eq!(place(json!({}))["place"], 1);
    assert_eq!(written(&folder), [kept.clone(), first.clone()], "the new order is written");
    assert_eq!(place(json!({"before": first}))["place"], 1, "before itself: where it is");
    for unknown in [json!({"session": gone}), json!({"before": gone}), json!({"before": "s0000000000000000"})] {
        assert_eq!(place(unknown.clone())["error"], "unknown_session", "a deleted session is no tab and no place: {unknown}");
    }
    assert_eq!(listed(&mut conn), [kept.clone(), first.clone()]);
    run.stop();

    let run = host_of(&folder, "codex");
    let mut conn = run.conn();
    assert_eq!(listed(&mut conn), [kept.clone(), first.clone()], "the deleted one does not come back, and the order is the one the person left");
    let entry = conn.session(&kept);
    assert_eq!(json!([entry["state"], entry["generation"], entry["account"], entry["seq"]]), json!(["disconnected", generation, work, last]));
    assert!(entry["state_at"].as_i64().unwrap() > 0 && entry.get("approvals").is_none(), "{entry}");
    let held = shown(&mut conn, &kept);
    let said = |start: &str| held.iter().filter(|line| line.starts_with(start) && line.contains("hello 한글")).cloned().collect::<Vec<_>>();
    assert_eq!(said("echo: "), (0..3).map(|k| format!("echo: hello 한글 {k}")).collect::<Vec<_>>());
    assert_eq!(said(">> "), (0..3).map(|k| format!(">> hello 한글 {k}")).collect::<Vec<_>>(), "each once");
    assert_eq!(held.iter().filter(|line| line.contains("hello 한글")).count(), 6, "{held:?}");
    assert_eq!(conn.refused(input(&kept, generation, "x", "no")), "session_disconnected", "nothing runs until a person opens it");
    let resumed = valid(&mut conn, json!({"op": "session.resume", "session": kept, "generation": generation}))["generation"].as_i64().unwrap();
    assert_eq!(resumed, generation + 1);
    turn(&mut conn, &run, &kept, resumed, "after", "after the restart");
    unbroken(&run.log, &kept);
    let entry = conn.session(&kept);
    assert_eq!(json!([entry["state"], entry["account"]]), json!(["running", work]));
    // a tab that is closed keeps its place; opened again it is the last one
    valid(&mut conn, json!({"op": "session.close", "session": kept, "generation": resumed, "hide_tab": true}));
    assert_eq!((listed(&mut conn), &conn.session(&kept)["tab_closed"]), (vec![kept.clone(), first.clone()], &json!(true)));
    let generation = conn.session(&kept)["generation"].clone();
    valid(&mut conn, json!({"op": "session.resume", "session": kept, "generation": generation}));
    assert_eq!((listed(&mut conn), conn.session(&kept).get("tab_closed")), (vec![first.clone(), kept.clone()], None));
    wait_until(|| written(&folder) == [first.clone(), kept.clone()] && registered(&folder, &kept).unwrap().get("tab_closed").is_none());
}

#[test]
fn a_torn_end_of_a_log_is_said_and_set_aside_and_never_shown_as_something_that_was_said() {
    let folder = Folder::new();
    let mut run = host_of(&folder, "codex");
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "codex", json!({}));
    for k in 0..4 {
        conn.ok(input(&session, generation, &format!("t-{k}"), &format!("line number {k}")));
    }
    wait_until(|| lines(&run.log, &session).iter().filter(|line| *line == "[turn completed]").count() == 4);
    wait_until(|| registered(&folder, &session).is_some_and(|entry| entry["provider_session"].is_string()));
    run.stop();
    // the last record is cut in the middle, as a crash during a write leaves it
    let last = files(&run, &session, ".seg").pop().unwrap();
    let whole = std::fs::read(&last).unwrap();
    std::fs::write(&last, &whole[..whole.len() - 5]).unwrap();
    let mut run = host_of(&folder, "codex");
    let mut conn = run.conn();
    let entry = conn.session(&session);
    assert_eq!(entry["state"], "disconnected");
    let held = shown(&mut conn, &session);
    assert_eq!(held.iter().filter(|line| *line == "[turn completed]").count(), 3, "the record that was cut is not shown: {held:?}");
    assert!(held.contains(&"echo: line number 3".into()), "the one before it is: {held:?}");
    let note = recovered(&held);
    let torn = note.first().and_then(|line| line.strip_prefix("[log recovered: ")).and_then(|rest| rest.split_once(" byte")).map(|(number, _)| number.parse::<u32>().unwrap());
    assert!(note.len() == 1 && torn.is_some_and(|bytes| bytes > 0), "{note:?}");
    assert_eq!(mode(&files(&run, &session, ".damaged")[0]), 0o600, "what was cut is kept beside it, for the owner alone");
    unbroken(&run.log, &session);
    let resumed = valid(&mut conn, json!({"op": "session.resume", "session": session, "generation": entry["generation"]}))["generation"].as_i64().unwrap();
    turn(&mut conn, &run, &session, resumed, "n", "continues");
    unbroken(&run.log, &session);
    run.stop();

    // bytes of something else after the last good record, and zeros as some file systems leave after a power cut
    const FOREIGN: &[u8] = b"\xff\xff\xff\x7fgarbage that claims to be a record";
    for (more, notes) in [(FOREIGN, 2), (&[0; 64][..], 3)] {
        let newest = files(&run, &session, ".seg").pop().unwrap();
        std::fs::File::options().append(true).open(newest).unwrap().write_all(more).unwrap();
        run = host_of(&folder, "codex");
        let held = shown(&mut run.conn(), &session);
        assert_eq!(recovered(&held).len(), notes, "{held:?}");
        assert!(!held.iter().any(|line| line.is_empty() || line.contains("garbage")), "{held:?}");
        unbroken(&run.log, &session);
        run.stop();
    }
    let aside: Vec<u8> = files(&run, &session, ".damaged").iter().flat_map(|at| std::fs::read(at).unwrap()).collect();
    assert!(aside.windows(FOREIGN.len()).any(|part| part == FOREIGN), "nothing is thrown away");
}

#[test]
fn a_list_of_sessions_that_cannot_be_right_stops_the_host_and_is_named() {
    let folder = Folder::new();
    folder.folder("registry");
    let socket = folder.join("second.sock");
    let entry = |session: &str, provider: &str, generation: i64| json!({"sessions": [{"session": session, "provider": provider, "generation": generation}]}).to_string();
    let forged = [entry("../../etc/x", "codex", 1), entry("s0000000000000000", "codex", 0), entry("s0000000000000000", "nothing", 1)];
    for content in forged.into_iter().chain(["{not json".into()]) {
        std::fs::write(folder.join("registry/sessions.json"), &content).unwrap();
        let mut command = Command::new(build().join("lico-host"));
        command.arg("--socket").arg(&socket).args(["--sessions", "0", "--producing", "0", "--log-dir"]).arg(folder.join("log"));
        command.arg("--accounts-dir").arg(folder.join("accounts")).arg("--registry-dir").arg(folder.join("registry"));
        command.env("HOME", folder.join("home")).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut started = proc::Proc::start(command);
        let ended = started.ends_within(std::time::Duration::from_secs(15)).unwrap_or_else(|| panic!("it runs with {content}"));
        let mut said = String::new();
        std::io::Read::read_to_string(started.0.stderr.as_mut().unwrap(), &mut said).unwrap();
        assert!(!ended.success() && said.contains("sessions.json") && !socket.exists(), "{content}: {said}");
    }
}

/// The programs of a test that run.
fn programs(folder: &Folder) -> Vec<String> {
    let of = |pid: String| {
        let command = String::from_utf8_lossy(&std::fs::read(format!("/proc/{pid}/cmdline")).ok()?).replace('\0', " ");
        (command.contains("lico-stand-in") && command.contains(folder.path().to_str()?) && !command.contains("host.sock") && !proc::ended(pid.parse().ok()?)).then_some(command)
    };
    std::fs::read_dir("/proc").unwrap().flatten().filter_map(|entry| of(entry.file_name().into_string().ok().filter(|name| name.bytes().all(|b| b.is_ascii_digit()))?)).collect()
}

#[test]
fn a_session_that_is_deleted_while_it_is_opened_again_leaves_no_program_no_log_and_no_folder() {
    let folder = Folder::new();
    let slow = lico_stage::Programs::new().with(&folder, "codex", &["--resume-delay", "1.5"]).args(&folder);
    let run = host(&folder, Start::default().args(slow));
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "codex", json!({}));
    assert_eq!(programs(&folder).len(), 1);
    conn.ok(input(&session, generation, "boom", "crash"));
    wait_until(|| conn.session(&session)["state"] == "disconnected");
    let mut other = run.conn();
    other.send(&json!({"op": "session.resume", "session": session, "generation": generation}));
    wait_until(|| !calls(&folder, "codex", "thread/resume").is_empty()); // the new program has begun, and holds its answer back
    valid(&mut conn, json!({"op": "session.purge", "session": session, "generation": generation + 1}));
    let resumed = other.read();
    assert_eq!(resumed["ok"], 0, "a deleted session is not opened: {resumed}");
    let moment = std::time::Duration::from_millis(500);
    std::thread::sleep(moment);
    assert_eq!(listed(&mut conn), [""; 0]);
    assert!(files(&run, &session, "").is_empty());
    assert!(!folder.join("workspaces").join(&session).exists());
    std::thread::sleep(moment);
    assert!(programs(&folder).is_empty(), "the program that the opening started was stopped, not left running");
}

#[test]
fn a_session_whose_account_was_removed_is_there_after_a_restart_and_says_so() {
    let folder = Folder::new();
    let run = host_of(&folder, "codex");
    let mut conn = run.conn();
    let work = account(&mut conn, "codex", "Work");
    let (session, _) = new_session(&mut conn, "codex", json!({"account": work}));
    wait_until(|| registered(&folder, &session).is_some_and(|entry| entry["account"] == work));
    valid(&mut conn, json!({"op": "account.remove", "account": work, "sessions": "detach"}));
    drop((conn, run));
    assert_eq!(registered(&folder, &session).unwrap()["account"], work, "the list names an account that is not there");
    let run = host_of(&folder, "codex");
    let entry = run.conn().session(&session);
    assert_eq!(json!([entry["state"], entry["account"], entry["account_issue"]]), json!(["disconnected", null, "account_removed"]));
}

#[test]
fn deleting_a_session_deletes_what_was_set_aside_of_its_log_too() {
    let folder = Folder::new();
    let run = host_of(&folder, "codex");
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "codex", json!({}));
    turn(&mut conn, &run, &session, generation, "x", "hello");
    std::fs::write(run.log.join(format!("{session}.{:020}.seg.damaged", 0)), "set aside earlier").unwrap();
    valid(&mut conn, json!({"op": "session.purge", "session": session, "generation": generation}));
    assert_eq!(files(&run, &session, ""), [PathBuf::new(); 0]);
}

#[test]
fn a_session_whose_turn_was_cut_is_told_once_to_go_on_when_that_is_asked_for() {
    let folder = Folder::new();
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    for kind in ["claude", "codex", "agy"] {
        let (session, generation) = new_session(&mut conn, kind, json!({"cwd": folder.path()}));
        let ended = || lines(&run.log, &session).iter().filter(|line| line.contains("[turn completed]")).count();
        let notices = || lines(&run.log, &session).iter().filter(|line| line.contains(">> [from lico |") && line.contains("| restart]")).count();
        says(&mut conn, &session, generation, "hello");
        wait_until(|| ended() == 1);
        for told in [0, 1] {
            let generation = conn.session(&session)["generation"].clone();
            valid(&mut conn, json!({"op": "session.close", "session": session, "generation": generation}));
            let mut request = json!({"op": "session.resume", "session": session, "generation": generation});
            if told == 1 {
                request["carry_on"] = true.into();
            }
            valid(&mut conn, request);
            wait_until(|| ended() == 1 + told);
            if told == 0 {
                std::thread::sleep(std::time::Duration::from_millis(400)); // (a turn that nobody asked for would begin now)
                assert_eq!(ended(), 1);
            }
            assert_eq!(notices(), told, "{kind}: only the session that was cut is told, once");
        }
    }
}

//! A session of agy: how its program is started, in which order it is spoken to, what a failed, a stopped and a waiting turn are for the person, and that nothing stays of one that ended.

use lico_stage::agy::{agy_host, agy_host_with, answers, beside, disconnected, idle, methods, opened, prompts, say, starts, touch};
use lico_stage::proc::{ended, environ};
use lico_stage::{host, lines, new_session, texts_of, wait_until, Folder, Start};
use serde_json::json;

const SIGNED_OUT: &str = "[error] agy is not signed in: open a Terminal tab, run agy, sign in, then send the message again";

fn place<'a>(all: &'a [String], line: &str) -> usize {
    all.iter().position(|l| l == line).unwrap_or_else(|| panic!("no {line:?} in {all:?}"))
}

#[test]
fn the_program_runs_in_the_folder_with_fixed_arguments_and_a_clean_environment_and_two_inputs_are_two_turns_in_order() {
    let folder = Folder::new();
    let work = folder.folder("work");
    let host = agy_host_with(&folder, &[], Start::default().env("LICO_CANARY_TOKEN", "canary-agy-5c41"));
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": work}));
    wait_until(|| !starts(&folder).is_empty());
    let start = starts(&folder).remove(0);
    let argv: Vec<&str> = start["argv"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    assert!(argv.ends_with(&["acp", "--disable-telemetry"]) && !argv.contains(&"--dangerously-skip-permissions"), "{argv:?}");
    assert_eq!(start["cwd"], work.to_str().unwrap());
    // the variables of the host, of the keyring and of tokens never reach it
    let kept = ["PATH", "LANG", "HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "TMPDIR", "LICO_SESSION"];
    assert!(start["env"].as_array().unwrap().iter().all(|name| kept.contains(&name.as_str().unwrap())), "{}", start["env"]);
    let pid = conn.agent_pid(&sid);
    assert_eq!(environ(pid)["LICO_SESSION"], sid, "the program is told which session it is");
    assert_eq!(std::fs::read_link(format!("/proc/{pid}/cwd")).unwrap(), work);
    assert_eq!(unsafe { libc::getpgid(pid) }, pid, "a group of its own, which ends as one");

    // the second is typed while the first may still be answered
    say(&mut conn, &sid, generation, "one", "alpha");
    say(&mut conn, &sid, generation, "two", "beta");
    let all = texts_of(&host.log, &sid, "echo: beta");
    let of = |start: &str| all.iter().filter(|l| l.starts_with(start)).cloned().collect::<Vec<_>>();
    assert_eq!(of(">>"), [">> alpha", ">> beta"]);
    assert_eq!(of("echo"), ["echo: alpha", "echo: beta"]);
    assert!(all.iter().any(|l| l == "[turn completed]"), "{all:?}");
    assert_eq!(methods(&folder), ["initialize", "session/new", "session/prompt", "session/prompt"]);
    assert_eq!(prompts(&folder), ["alpha", "beta"]);
    let entry = idle(&mut conn, &sid);
    assert!(entry["provider"] == "agy" && entry["model"] == "gemini-4-neon-high", "{entry}");
    let state = conn.ok(json!({"op": "input.status", "session": sid, "request_id": "two"}))["state"].take();
    assert!(state == "observed" || state == "submitted", "{state}");

    let again = say(&mut conn, &sid, generation, "one", "alpha");
    assert_eq!(again["duplicate"], true, "the same request is the same input");
    say(&mut conn, &sid, generation, "three", "gamma");
    texts_of(&host.log, &sid, "echo: gamma");
    assert_eq!(prompts(&folder), ["alpha", "beta", "gamma"]);
}

#[test]
fn a_program_that_is_signed_out_says_so_and_can_be_tried_again_and_a_slow_turn_is_not_given_up() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    say(&mut conn, &sid, generation, "out", "authfail");
    texts_of(&host.log, &sid, SIGNED_OUT);
    idle(&mut conn, &sid); // it runs on: the person signs in and sends again
    wait_until(|| conn.ok(json!({"op": "input.status", "session": sid, "request_id": "out"}))["state"] == "failed");
    say(&mut conn, &sid, generation, "again", "hello");
    texts_of(&host.log, &sid, "echo: hello");

    say(&mut conn, &sid, generation, "slow", "stall");
    texts_of(&host.log, &sid, "stalling");
    assert_eq!(conn.session(&sid)["activity"], "working");
    touch(&folder, "end");
    texts_of(&host.log, &sid, "released");
    idle(&mut conn, &sid);
}

#[test]
fn a_program_that_died_comes_back_with_the_same_conversation_and_one_that_cannot_starts_nothing_else() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    say(&mut conn, &sid, generation, "a", "remember");
    texts_of(&host.log, &sid, "echo: remember");
    say(&mut conn, &sid, generation, "boom", "crash");
    disconnected(&mut conn, &sid);
    assert!(lines(&host.log, &sid).iter().any(|l| l == "[provider disconnected]"));
    assert_eq!(conn.refused(json!({"op": "input", "session": sid, "generation": generation, "request_id": "late", "text": "x"})), "session_disconnected");
    assert_eq!(prompts(&folder), ["remember", "crash"]);

    let resumed = conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation}));
    assert_eq!(resumed["generation"], generation + 1);
    say(&mut conn, &sid, generation + 1, "b", "back");
    texts_of(&host.log, &sid, "echo: back");
    let conversations = lico_stage::calls(&folder, "agy", "session/prompt");
    let first = conversations[0]["sessionId"].as_str().unwrap().to_string();
    assert_eq!(opened(&folder), [("session/new".to_string(), None), ("session/resume".to_string(), Some(first.clone()))]);
    assert_eq!(conversations.last().unwrap()["sessionId"], first);

    say(&mut conn, &sid, generation + 1, "c", "crash");
    disconnected(&mut conn, &sid);
    touch(&folder, "die"); // the next one ends at its start
    conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation + 1}));
    wait_until(|| starts(&folder).len() == 3);
    disconnected(&mut conn, &sid);
    assert_eq!(methods(&folder).iter().filter(|m| *m == "session/new").count(), 1);
}

#[test]
fn closing_a_session_ends_a_program_that_never_answered_and_deleting_it_leaves_nothing() {
    let folder = Folder::new();
    std::fs::write(beside(&folder, "hang"), "").unwrap();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    assert_eq!(say(&mut conn, &sid, generation, "early", "hello")["state"], "accepted", "it is held until the program can take it");
    let pid = conn.agent_pid(&sid);
    wait_until(|| !methods(&folder).is_empty());
    conn.ok(json!({"op": "session.close", "session": sid, "generation": generation}));
    wait_until(|| ended(pid)); // at once, not when the time for its answer is over
    assert_eq!(methods(&folder), ["initialize"], "nothing is sent to a program that has not answered");
    conn.ok(json!({"op": "session.purge", "session": sid, "generation": generation}));
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"], json!([]));
    assert!(lines(&host.log, &sid).is_empty());
}

/// The entries of a folder; none when it is not there.
fn entries(at: std::path::PathBuf) -> Vec<String> {
    std::fs::read_dir(at).into_iter().flatten().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
}

#[test]
fn a_session_that_cannot_start_is_refused_and_leaves_nothing() {
    let folder = Folder::new();
    let work = folder.folder("work");
    let host = host(&folder, Start::default().arg("--agy").arg(folder.join("no-such-agy")));
    let mut conn = host.conn();
    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "agy", "cwd": work})), "busy");
    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "agy"})), "busy");
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"], json!([]));
    assert!(!entries(host.log.clone()).iter().any(|name| name.ends_with(".seg")));
    assert!(entries(folder.join("workspaces")).is_empty(), "{:?}", entries(folder.join("workspaces")));
}

#[test]
fn a_session_needs_a_folder_that_is_there_and_takes_no_model_effort_worktree_or_unknown_account_and_without_a_folder_has_its_own() {
    let folder = Folder::new();
    let work = folder.folder("work");
    std::fs::write(folder.join("a_file"), "x").unwrap();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    for cwd in [folder.join("missing").to_str().unwrap(), folder.join("a_file").to_str().unwrap(), "relative/path"] {
        conn.refused(json!({"op": "session.create", "kind": "agy", "cwd": cwd}));
    }
    for (name, value) in [("model", "opus"), ("effort", "high"), ("worktree_branch", "topic"), ("resume_id", "not a valid id"), ("account", "someone")] {
        let why = conn.refused(json!({"op": "session.create", "kind": "agy", "cwd": work, name: value}));
        assert!(name == "account" || ["option_unavailable", "bad_request"].contains(&why.as_str()), "{name}: {why}");
    }
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"], json!([]));
    assert!(starts(&folder).is_empty(), "a refusal starts no program");

    let (sid, generation) = new_session(&mut conn, "agy", json!({}));
    let own = std::fs::read_link(format!("/proc/{}/cwd", conn.agent_pid(&sid))).unwrap();
    assert!(own.ends_with(format!("workspaces/{sid}")) && own.is_dir(), "{}", own.display());
    conn.ok(json!({"op": "session.purge", "session": sid, "generation": generation}));
    wait_until(|| !own.exists());
}

/// M31-P07u: the agent waits for its helpers, its turn stays open for hours, and what the person writes must reach it at once.
#[test]
fn words_reach_a_turn_that_waits_and_a_stop_ends_it_with_nothing_left_behind() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    say(&mut conn, &sid, generation, "a", "stall");
    texts_of(&host.log, &sid, "stalling");
    say(&mut conn, &sid, generation, "b", "are you there");
    say(&mut conn, &sid, generation, "c", "and this");
    let all = texts_of(&host.log, &sid, "echo: and this");
    assert!(place(&all, "echo: are you there") < place(&all, "echo: and this") && !all.iter().any(|l| l.starts_with("[turn ")), "{all:?}");
    assert_eq!(conn.session(&sid)["activity"], "working", "the wait goes on");
    wait_until(|| conn.ok(json!({"op": "input.status", "session": sid, "request_id": "c"}))["state"] == "observed");
    assert_eq!(conn.ok(json!({"op": "session.interrupt", "session": sid, "generation": generation}))["state"], "stopping");
    idle(&mut conn, &sid);
    assert_eq!(lines(&host.log, &sid).into_iter().filter(|l| l.starts_with("[turn ")).collect::<Vec<_>>(), ["[turn stopped]"]);
    say(&mut conn, &sid, generation, "d", "after");
    texts_of(&host.log, &sid, "[turn completed]");
    let sent = methods(&folder);
    assert_eq!(["session/cancel", "session/prompt"].map(|m| sent.iter().filter(|s| *s == m).count()), [1, 4]);
    assert!(answers(&folder).is_empty());
}

/// M31-P10: the turn stays open while a command runs in the background.
#[test]
fn a_turn_that_only_waits_for_its_background_command_says_waiting_and_works_again_when_it_goes_on() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    say(&mut conn, &sid, generation, "a", "background");
    wait_until(|| conn.session(&sid)["waiting"] == true);
    let row = conn.session(&sid);
    assert!(row["activity"] == "working" && row["background"] == 1, "{row}");
    texts_of(&host.log, &sid, "I wait for it."); // shown now, and not below the next words of the person
    say(&mut conn, &sid, generation, "b", "are you there");
    texts_of(&host.log, &sid, "echo: are you there");
    let said = lines(&host.log, &sid);
    let at = |line: &str| said.iter().position(|one| one == line).unwrap();
    assert!(at("I wait for it.") < at(">> are you there"), "{said:?}");
    let row = conn.session(&sid);
    assert!(row["activity"] == "working" && row.get("waiting").is_none(), "it answers: {row}");
    touch(&folder, "end");
    let row = idle(&mut conn, &sid);
    assert!(row.get("waiting").is_none() && row.get("background").is_none(), "{row}");
    texts_of(&host.log, &sid, "released");
}

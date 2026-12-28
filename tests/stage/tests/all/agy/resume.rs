//! A conversation of agy comes back as itself: after the host was killed, by its number, and in one session at a time.

use lico_stage::agy::{a_conversation, agy_host, asked_line, conversation, disconnected, knows, opened, prompts, put_history, say, starts, touch};
use lico_stage::{calls, lines, new_session, registered, texts_of, wait_for, wait_until, Conn, Folder, Proc};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn resumed(conversation: &str) -> (String, Option<String>) {
    ("session/resume".into(), Some(conversation.into()))
}

fn by_number(folder: &Path, conversation: &str) -> Value {
    json!({"op": "session.create", "kind": "agy", "cwd": folder, "resume_id": conversation})
}

/// The number the program gave the conversation of a session, once the host has written it down.
fn number_of(folder: &Folder, session: &str) -> String {
    wait_for(|| registered(folder, session)?["provider_session"].as_str().map(str::to_string))
}

#[test]
fn a_killed_host_leaves_the_session_with_its_record_and_it_goes_on_with_the_same_conversation() {
    let folder = Folder::new();
    let work = folder.folder("work");
    let mut first = agy_host(&folder);
    let mut conn = first.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": work, "mode": "default"}));
    say(&mut conn, &sid, generation, "a", "remember");
    texts_of(&first.log, &sid, "echo: remember");
    let conversation = number_of(&folder, &sid);
    let last = conn.ok(json!({"op": "session.options"}))["last"].take();
    assert!(last["kind"] == "agy" && last["mode"] == "default" && last["cwd"] == work.to_str().unwrap(), "the form offers again how it was started: {last}");
    assert_eq!(calls(&folder, "agy", "session/prompt")[0]["sessionId"], conversation);
    first.stop();

    let host = agy_host(&folder);
    let mut conn = host.conn();
    let entry = conn.session(&sid);
    assert!(entry["state"] == "disconnected" && entry["generation"] == generation && entry["mode"] == "default", "{entry}");
    let all = lines(&host.log, &sid);
    assert!([">> remember", "echo: remember"].iter().all(|line| all.iter().any(|l| l == line)), "{all:?}");
    assert_eq!(starts(&folder).len(), 1, "a new host starts no program by itself");
    assert_eq!(conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation}))["generation"], generation + 1);
    texts_of(&host.log, &sid, "[provider reconnected]");
    say(&mut conn, &sid, generation + 1, "b", "back");
    let all = texts_of(&host.log, &sid, "echo: back");
    assert_eq!(opened(&folder), [("session/new".to_string(), None), resumed(&conversation)], "never a new one in its place");
    assert_eq!(calls(&folder, "agy", "session/prompt").last().unwrap()["sessionId"], conversation);
    assert_eq!(all.iter().filter(|l| *l == "echo: remember").count(), 1);
}

/// A program named `agy` that waits; a script is known by the name of its file.
fn in_a_terminal(folder: &Folder, conversation: &str) -> Proc {
    let program = folder.folder("fakebin").join("agy");
    lico_testkit::stand_in(&program, "#!/bin/sh\ni=0\nwhile [ $i -lt 600 ]; do sleep 1; i=$((i+1)); done\n");
    let mut command = Command::new(program);
    command.args(["--conversation", conversation]).current_dir(folder.path());
    Proc::start(command)
}

#[test]
fn a_conversation_named_by_its_number_opens_in_its_folder_and_one_session_holds_it_at_a_time() {
    let (folder, this, that) = (Folder::new(), a_conversation(), a_conversation());
    let work = folder.folder("work");
    knows(&folder, &[&this, &that]);
    let host = agy_host(&folder);
    let mut conn = host.conn();
    // M31-P02f: a terminal that Lico did not start has it
    let mut terminal = in_a_terminal(&folder, &this);
    assert_eq!(conn.refused(by_number(&work, &this)), "chat_running_elsewhere");
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"], json!([]));
    terminal.kill();
    let made = wait_for(|| Some(conn.call(by_number(&work, &this))).filter(|r| r["ok"] == 1)); // the list of processes is kept for 2 s
    assert!(made.get("already_open").is_none(), "{made}");
    let (sid, generation) = (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap());
    wait_until(|| opened(&folder) == [resumed(&this)]);
    say(&mut conn, &sid, generation, "a", "again");
    let all = texts_of(&host.log, &sid, "echo: again");
    assert!(!all.iter().any(|l| l.contains("earlier answer")), "what the program already said is not copied: {all:?}");
    assert_eq!(calls(&folder, "agy", "session/prompt")[0]["sessionId"], this);
    assert_eq!(starts(&folder)[0]["cwd"], work.to_str().unwrap());

    let again = conn.ok(by_number(&work, &this));
    assert!(again["session"] == sid && again["already_open"] == true && again["resumed"] == true, "{again}");
    assert_eq!(starts(&folder).len(), 1);
    let other = conn.ok(by_number(&work, &that));
    assert!(other["session"] != sid && other.get("already_open").is_none(), "{other}");
    wait_until(|| opened(&folder) == [resumed(&this), resumed(&that)]);

    // one whose program is gone goes on in its place
    say(&mut conn, &sid, generation, "boom", "crash");
    disconnected(&mut conn, &sid);
    let back = conn.ok(by_number(&work, &this));
    assert!(back["session"] == sid && back["generation"] == generation + 1 && back["already_open"] == true, "{back}");
    wait_until(|| starts(&folder).len() == 3 && opened(&folder) == [resumed(&this), resumed(&that), resumed(&this)]);
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().len(), 2);
}

#[test]
fn a_number_that_cannot_be_right_is_refused_and_one_the_program_does_not_know_never_becomes_a_new_conversation() {
    let folder = Folder::new();
    let work = folder.folder("work");
    let host = agy_host(&folder);
    let mut conn = host.conn();
    for bad in ["../x", "a b", &"x".repeat(100), "", &format!("-{}", conversation())] {
        conn.refused(by_number(&work, bad));
    }
    assert!(starts(&folder).is_empty() && conn.ok(json!({"op": "status"}))["sessions"] == json!([]));
    // a conversation whose folder is gone opens to be read, without a program (M33-P41); a new one needs its folder
    let gone = folder.join("gone");
    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "agy", "cwd": &gone})), "folder_missing");
    let read = conn.ok(by_number(&gone, &a_conversation()));
    assert_eq!(read["folder_gone"], true, "{read}");
    disconnected(&mut conn, read["session"].as_str().unwrap());
    assert!(starts(&folder).is_empty());
    let local = json!({"op": "session.create", "kind": "local", "endpoint": "127.0.0.1:9", "api": "ollama", "model": "m", "resume_id": conversation()});
    assert_eq!(conn.refused(local), "option_unavailable", "a model of this machine keeps no conversation of its own");
    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": work, "resume_id": conversation()}));
    texts_of(&host.log, &sid, "[error] agy could not bring this conversation back; start a new session");
    disconnected(&mut conn, &sid);
    assert_eq!(opened(&folder).iter().map(|(method, _)| method.as_str()).collect::<Vec<_>>(), ["session/resume", "session/load"]);
    assert!(prompts(&folder).is_empty());
}

fn cards(conn: &mut Conn) -> Vec<Value> {
    let said = conn.ok(json!({"op": "session.chats", "all": true, "agy": true}));
    said["items"].as_array().unwrap().iter().filter(|i| i["provider"] == "agy").cloned().collect()
}

#[test]
fn a_conversation_is_one_card_with_the_session_that_holds_it_and_a_session_without_a_word_is_a_card_too() {
    let folder = Folder::new();
    let work = folder.folder("work");
    put_history(&folder, &[asked_line("first words", 1_760_000_010_000, &work, conversation())]);
    knows(&folder, &[conversation()]);
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let [card] = &cards(&mut conn)[..] else { panic!("one card") };
    assert!(card["provider_session"] == conversation() && card["open_session"].is_null() && card["account"].is_null(), "{card}");
    let filed = card["updated_at"].as_f64().unwrap();

    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": work, "resume_id": conversation()}));
    let [card] = &cards(&mut conn)[..] else { panic!("one card") };
    assert!(card["provider_session"] == conversation() && card["open_session"] == sid && card["open_state"] == "running", "{card}");
    assert!(card["account"].is_null() && card["account_label"].is_null() && card["cwd"] == work.to_str().unwrap(), "{card}");
    assert_eq!(card["updated_at"], filed, "to open it is not to speak in it");
    say(&mut conn, &sid, generation, "m1", "new words");
    texts_of(&host.log, &sid, "echo: new words");
    let [card] = &cards(&mut conn)[..] else { panic!("one card") };
    assert!(card["updated_at"].as_f64().unwrap() > filed, "now it is as recent as its session: {card}");

    let (fresh, _) = new_session(&mut conn, "agy", json!({"cwd": work}));
    let number = number_of(&folder, &fresh);
    let all = cards(&mut conn);
    let theirs: Vec<_> = all.iter().filter(|c| c["open_session"] == fresh).collect();
    assert!(all.len() == 2 && theirs.len() == 1, "nothing twice: {all:?}");
    assert!(theirs[0]["provider_session"] == number && theirs[0]["account"].is_null() && theirs[0]["account_label"].is_null(), "{theirs:?}");

    conn.ok(json!({"op": "session.close", "session": sid, "generation": generation}));
    disconnected(&mut conn, &sid);
    let all = cards(&mut conn);
    let held: Vec<_> = all.iter().filter(|c| c["provider_session"] == conversation()).collect();
    assert!(held.len() == 1 && (held[0]["open_session"] != sid || held[0]["open_state"] != "running"), "the card stays and nothing runs on it: {held:?}");
}

/// A conversation that could not be opened leaves its session to be tried again.
#[test]
fn a_program_that_ends_while_it_opens_a_conversation_is_asked_for_it_again() {
    let folder = Folder::new();
    knows(&folder, &[conversation()]);
    touch(&folder, "die");
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work"), "resume_id": conversation()}));
    disconnected(&mut conn, &sid);
    std::fs::remove_file(lico_stage::agy::beside(&folder, "die")).unwrap();
    conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation}));
    wait_until(|| opened(&folder) == [resumed(conversation())]);
}

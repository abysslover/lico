//! A conversation of agy opened from its card (M25-P32, `start: false`): it is shown, and its program starts with the first words of the person.

use lico_stage::agy::{a_conversation, agy_host, idle, knows, opened, put_store, say, starts};
use lico_stage::{lines, new_session, protocol, registered, texts_of, wait_for, wait_until, wait_upto, Folder, Host, Proc};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use super::store::turns;

/// The host, and the folder of a conversation of three turns that the program keeps.
fn card(folder: &Folder, conversation: &str) -> (PathBuf, Host) {
    put_store(folder, conversation, &turns(3));
    knows(folder, &[conversation]);
    (folder.folder("work"), agy_host(folder))
}

fn shown(work: &Path, conversation: &str) -> Value {
    json!({"op": "session.create", "kind": "agy", "cwd": work, "resume_id": conversation, "start": false})
}

fn resumed(conversation: &str) -> [(String, Option<String>); 1] {
    [("session/resume".into(), Some(conversation.into()))]
}

#[test]
fn a_card_shows_the_end_of_its_conversation_and_starts_the_program_with_the_first_words() {
    let (folder, conversation) = (Folder::new(), a_conversation());
    let (work, host) = card(&folder, &conversation);
    let mut conn = host.conn();
    let asks = |start: Value| protocol::request(&json!({"op": "session.create", "kind": "claude", "start": start}));
    assert!(asks(json!(false)).is_empty() && !asks(json!(1)).is_empty(), "the flag is a boolean of the protocol");
    let made = conn.ok(shown(&work, &conversation));
    let (sid, generation) = (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap());
    wait_until(|| lines(&host.log, &sid).iter().any(|l| l.contains(">> question 2")));
    let again = conn.ok(shown(&work, &conversation));
    assert!(again["session"] == sid && again["already_open"] == true, "{again}");
    let entry = conn.session(&sid);
    assert!(entry["state"] == "disconnected" && entry["generation"] == generation, "{entry}");
    assert!(starts(&folder).is_empty(), "showing it, also twice, starts nothing");

    // what the window asks for when the person sends the first line
    assert_eq!(conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation}))["generation"], generation + 1);
    wait_until(|| opened(&folder) == resumed(&conversation));
    say(&mut conn, &sid, generation + 1, "first", "back again");
    let all = texts_of(&host.log, &sid, "echo: back again");
    assert_eq!(all.iter().filter(|l| l.contains("question 2")).count(), 1, "{all:?}");
    assert!(!all.iter().any(|l| l.contains("earlier answer")), "the program's own replay is not shown: {all:?}");
    idle(&mut conn, &sid);
}

#[test]
fn it_stays_closed_over_a_restart_of_the_host() {
    let (folder, conversation) = (Folder::new(), a_conversation());
    let (work, mut first) = card(&folder, &conversation);
    let made = first.conn().ok(shown(&work, &conversation));
    let (sid, generation) = (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap());
    wait_until(|| lines(&first.log, &sid).iter().any(|l| l.contains(">> question 2")));
    first.stop();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let entry = conn.session(&sid);
    assert!(entry["state"] == "disconnected" && entry["generation"] == generation && starts(&folder).is_empty(), "{entry}");
    conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation}));
    wait_until(|| opened(&folder) == resumed(&conversation));
}

/// A process of somebody else that has the store of the conversation open.
fn holder(folder: &Folder, conversation: &str) -> Proc {
    let store = folder.folder("elsewhere/conversations").join(format!("{conversation}.db"));
    std::fs::write(&store, "x").unwrap();
    let mut command = Command::new("sleep");
    command.arg("120").stdin(std::fs::File::open(&store).unwrap()).stdout(Stdio::null()).stderr(Stdio::null());
    Proc::start(command)
}

#[test]
fn no_program_starts_on_a_conversation_another_process_has_open_until_it_lets_go() {
    let (folder, conversation) = (Folder::new(), a_conversation());
    let (work, host) = card(&folder, &conversation);
    let mut conn = host.conn();
    let made = conn.ok(shown(&work, &conversation));
    let (sid, generation) = (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap());
    let resume = json!({"op": "session.resume", "session": sid, "generation": generation});
    let mut other = holder(&folder, &conversation);
    wait_upto(Duration::from_secs(15), || conn.session(&sid)["held_by"].is_object().then_some(()));
    let refusal = conn.call(resume.clone());
    assert!(refusal["error"] == "read_only" && protocol::refusal(&refusal).is_empty(), "{refusal}");
    let entry = conn.session(&sid);
    assert!(starts(&folder).is_empty() && entry["state"] == "disconnected" && entry["generation"] == generation, "{entry}");
    other.kill();
    wait_upto(Duration::from_secs(15), || conn.session(&sid)["held_by"].is_null().then_some(()));
    conn.ok(resume);
    wait_until(|| opened(&folder) == resumed(&conversation));
}

#[test]
fn only_a_conversation_of_agy_is_opened_without_its_program() {
    let (folder, conversation) = (Folder::new(), a_conversation());
    let (work, host) = card(&folder, &conversation);
    let mut conn = host.conn();
    for (kind, more) in [
        ("agy", json!({"start": false})),
        ("claude", json!({"start": false, "resume_id": "cl-x"})),
        ("codex", json!({"start": false, "resume_id": "cx-x"})),
        ("agy", json!({"start": 1, "resume_id": conversation})),
    ] {
        let mut request = json!({"op": "session.create", "kind": kind, "cwd": work});
        more.as_object().unwrap().iter().for_each(|(name, value)| request[name] = value.clone());
        let why = conn.refused(request.clone());
        assert!(["option_unavailable", "bad_request"].contains(&why.as_str()), "{request}: {why}");
    }
    assert!(conn.ok(json!({"op": "status"}))["sessions"] == json!([]) && starts(&folder).is_empty());
}

/// M31-P07x: agy was opened and closed with no word, and the archive refused it with `no_conversation_yet`.
#[test]
fn a_conversation_in_which_nothing_was_said_is_put_away_too() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work")}));
    let empty = wait_for(|| registered(&folder, &sid)?["provider_session"].as_str().map(str::to_string));
    let mut put = |away: bool| conn.ok(json!({"op": "session.archive", "provider": "agy", "provider_session": empty, "archived": away}));
    assert_eq!(protocol::reply("session.archive", &put(true)), [""; 0]);
    let mut conn = host.conn();
    let entry = wait_for(|| Some(conn.session(&sid)).filter(|s| s["state"] == "disconnected"));
    assert!(entry["archived"] == true && entry["tab_closed"] == true, "{entry}");
    conn.ok(json!({"op": "session.archive", "provider": "agy", "provider_session": empty, "archived": false}));
    assert!(conn.session(&sid).get("archived").is_none());
}

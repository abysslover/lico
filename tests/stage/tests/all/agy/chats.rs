//! The conversations of agy in Chats (M23-P04b, M25-P05): read from the file the program keeps of what it was asked, in one list with those of the accounts, and a click goes on with one.

use lico_stage::accounts::account;
use lico_stage::agy::{a_conversation, asked_line, opened, prompts, put_history, starts};
use lico_stage::{centre, claude_args, each, host, new_session, protocol, seeds, wait_until, Conn, Desk, Folder, Programs, Start, Window};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn kept(folder: &Folder) -> PathBuf {
    folder.join("home/.gemini/antigravity-cli/history.jsonl")
}

/// The whole list of this machine, asked with `more`.
fn ask(conn: &mut Conn, more: Value) -> Value {
    let mut request = json!({"op": "session.chats", "all": true});
    more.as_object().unwrap().iter().for_each(|(name, value)| request[name] = value.clone());
    conn.ok(request)
}

/// The conversations of the list with those of agy, in its order.
fn with_agy(conn: &mut Conn, mut more: Value) -> Vec<Value> {
    more["agy"] = true.into();
    each(&ask(conn, more)["items"], "provider_session")
}

/// A host with one conversation of an account of Claude, `cl-a1`, in the folder it returns.
fn with_one_of_claude(folder: &Folder) -> (lico_stage::Host, String, PathBuf) {
    let project = folder.folder("proj-alpha").canonicalize().unwrap();
    let host = host(folder, Start::default().arg("--text").arg("--state-dir").arg(folder.join("state")).args(claude_args(folder)));
    let who = account(&mut host.conn(), "claude", "LocalClaude");
    seeds::claude(&folder.join("state/accounts").join(&who).join("claude"), "proj-alpha", "cl-a1", project.to_str().unwrap(), "alpha question", "answer", 1_760_000_030);
    (host, who, project)
}

#[test]
fn the_conversations_of_agy_join_the_list_of_this_machine_when_they_are_asked_for_and_no_other_list() {
    let folder = Folder::new();
    let (host, who, project) = with_one_of_claude(&folder);
    let mut conn = host.conn();
    let [a, b, c] = [(); 3].map(|()| a_conversation());
    let line = |text: &str, at: u64, folder: &str, id: &str| asked_line(text, at, Path::new(folder), id);
    let mut command = line("model opus", 1_760_000_009_000, "/work/one", &a);
    command["type"] = "slash_command".into();
    let mut nameless = line("no id yet", 1_760_000_070_000, "/work/one", "");
    nameless.as_object_mut().unwrap().remove("conversationId");
    put_history(&folder, &[
        command,
        line("first of A", 1_760_000_010_000, "/work/one", &a),
        line("beta conversation", 1_760_000_050_000, "/work/two/", &b),
        line("later of A", 1_760_000_060_000, "/work/one/inner", &a),
        nameless,
        line("not a number", 1_760_000_071_000, "/work/one", "../x"),
        line("old one", 1_759_000_000_000, "/work/three", &c),
    ]);
    let without = ask(&mut conn, json!({}));
    assert!(each(&without["items"], "provider_session") == ["cl-a1"] && without["total"] == 1, "{without}");
    assert_eq!(protocol::request(&json!({"op": "session.chats", "all": true, "agy": true})), [""; 0]);
    let both = ask(&mut conn, json!({"agy": true}));
    assert_eq!(protocol::reply("session.chats", &both), [""; 0]);
    let all = [&a, &b, "cl-a1", &c].map(Value::from);
    assert_eq!(each(&both["items"], "provider_session"), all, "the newest first: A was asked last at 1_760_000_060");
    assert!(both["total"] == 4 && both["has_more"] == false);
    let of_a = &both["items"][0];
    for (field, value) in [("provider", json!("agy")), ("title", json!("first of A")), ("cwd", json!("/work/one/inner")), ("updated_at", json!(1_760_000_060)), ("global", json!(false))] {
        assert_eq!(of_a[field], value, "{field}");
    }
    for field in ["account", "open_session", "ssh_host"] {
        assert!(of_a.as_object().unwrap().contains_key(field) && of_a[field].is_null(), "{field}: {of_a}");
    }
    assert!(both["items"][1]["title"] == "beta conversation" && both["items"][1]["cwd"] == "/work/two", "a folder has no slash at its end");
    let pages = [0, 2].map(|from| with_agy(&mut conn, json!({"offset": from, "limit": 2})));
    assert_eq!(pages.concat(), all);
    // the words looked for are in the title, in the number or the name of the program
    for (words, found) in [("beta", vec![&all[1]]), (&b[19..], vec![&all[1]]), ("agy", vec![&all[0], &all[1], &all[3]])] {
        assert_eq!(with_agy(&mut conn, json!({"query": words})).iter().collect::<Vec<_>>(), found, "{words}");
    }
    assert_eq!(with_agy(&mut conn, json!({"account": who})), ["cl-a1"], "agy has no account");
    assert_eq!(ask(&mut conn, json!({"agy": false}))["total"], 1);
    assert_eq!(conn.ok(json!({"op": "session.chats", "cwd": project, "agy": true}))["total"], 1);
    assert_eq!(conn.ok(json!({"op": "session.chats", "global": true, "agy": true}))["total"], 0);
    conn.refused(json!({"op": "session.chats", "all": true, "agy": "yes"}));
}

#[test]
fn the_file_of_agy_is_read_anew_each_time_and_one_that_others_may_read_a_damaged_and_a_missing_one_are_no_conversations() {
    let folder = Folder::new();
    let (host, ..) = with_one_of_claude(&folder);
    let mut conn = host.conn();
    let id = a_conversation();
    let asked = |text: &str, at: u64| put_history(&folder, &[asked_line(text, at, Path::new("/work/no-agy-runs-here"), &id)]);
    let mode = |mode: u32| std::fs::set_permissions(kept(&folder), std::fs::Permissions::from_mode(mode)).unwrap();
    asked("one", 1_760_000_010_000);
    mode(0o600);
    assert_eq!(with_agy(&mut conn, json!({})), ["cl-a1", id.as_str()]);
    mode(0o640);
    assert_eq!(with_agy(&mut conn, json!({})), ["cl-a1"]);
    mode(0o600);
    std::fs::write(kept(&folder), "{damaged").unwrap();
    assert_eq!(with_agy(&mut conn, json!({})), ["cl-a1"]);
    std::fs::remove_file(kept(&folder)).unwrap();
    assert_eq!(with_agy(&mut conn, json!({})), ["cl-a1"]);
    asked("brand new", 1_760_000_099_000);
    mode(0o600);
    assert_eq!(with_agy(&mut conn, json!({})), [id.as_str(), "cl-a1"]);
    // M31-P02e: a line of a moment ago is no program that still writes, when none runs in that folder
    asked("/exit", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64);
    mode(0o600);
    let first = ask(&mut conn, json!({"agy": true}))["items"][0].take();
    assert!(first["provider_session"] == id.as_str() && first["running_elsewhere"] == false, "{first}");
}

/// A desk whose agy knows these conversations: a number, what was asked first, when and in which folder.
fn desk(known: &[(&str, &str, u64, &Path)]) -> Desk {
    let desk = Desk::new();
    desk.host(0, &Programs::new().with(&desk.folder, "agy", &[]).args(&desk.folder));
    let ids: Vec<&str> = known.iter().map(|k| k.0).collect();
    lico_stage::agy::knows(&desk.folder, &ids);
    put_history(&desk.folder, &known.iter().map(|(id, text, at, folder)| asked_line(text, *at, folder, id)).collect::<Vec<_>>());
    std::fs::set_permissions(kept(&desk.folder), std::fs::Permissions::from_mode(0o600)).unwrap();
    desk
}

/// The cards of agy in Chats, once the list has come and `check` holds.
fn cards(window: &Window, check: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    if window.ui()["sidebar"]["tab"] != "chats" {
        window.click(centre(&window.ui()["sidebar"]["chats_tab_rect"]));
    }
    window.when(|u| {
        let side = &u["sidebar"];
        let of_agy: Vec<Value> = side["chats_entries"].as_array()?.iter().filter(|c| c["provider"] == "agy" && c["rect"].is_array()).cloned().collect();
        (side["chats_loading"] == false && !of_agy.is_empty() && check(&of_agy)).then_some(of_agy)
    })
}

/// The card of a conversation, once it says `state`.
fn card(window: &Window, id: &str, state: &str) -> Value {
    let is = |c: &&Value| c["provider_session"] == id && c["state"] == state;
    cards(window, |all| all.iter().any(|c| is(&c))).iter().find(is).unwrap().clone()
}

fn sessions(window: &Window) -> Vec<Value> {
    window.conn().ok(json!({"op": "status"}))["sessions"].as_array().unwrap().clone()
}

fn writes(window: &Window, text: &str) {
    window.type_text(text);
    window.key("Return");
}

#[test]
fn a_click_on_a_card_of_agy_shows_the_conversation_and_the_program_starts_with_the_first_words_in_its_folder() {
    let project = Folder::new();
    let work = project.path().canonicalize().unwrap();
    let [here, gone] = [(); 2].map(|()| a_conversation());
    let desk = desk(&[(&here, "resume me", 1_760_000_010_000, &work), (&gone, "folder is gone", 1_760_000_020_000, Path::new("/nonexistent-folder-for-agy"))]);
    let window = desk.open();
    let all = cards(&window, |all| all.len() == 2);
    assert_eq!(each(&json!(all), "provider_session"), [gone.as_str(), &here], "the newest first");
    assert_eq!(each(&json!(all), "title"), ["folder is gone", "resume me"]);
    assert!(all.iter().all(|c| c["icon"] == "agy" && c["state"] == "none" && c["open_session"].is_null()), "{all:?}");

    window.click(centre(&card(&window, &here, "none")["rect"]));
    window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|rows| rows.len() == 1));
    let made = sessions(&window)[0].take();
    assert!(made["provider"] == "agy" && made["mode"] == "auto" && made["state"] == "disconnected", "{made}");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(starts(&window.folder).is_empty(), "no program before the first words (M25-P32)");
    let closed = card(&window, &here, "closed");
    assert!(closed["memory"].is_null(), "{closed}");
    writes(&window, "hello again");
    wait_until(|| prompts(&window.folder) == ["hello again"]);
    assert_eq!(opened(&window.folder), [("session/resume".to_string(), Some(here.clone()))], "and never a new conversation in its place");
    let ran_in = |n: usize| starts(&window.folder)[n]["cwd"].as_str().unwrap().to_string();
    assert_eq!(std::fs::canonicalize(ran_in(0)).unwrap(), work);
    assert_eq!(window.ui()["terminal"]["tabs"], json!([]));
    assert_eq!(window.conn().ok(json!({"op": "terminal.list"}))["terminals"], json!([]), "a session of Lico's and no terminal");
    card(&window, &here, "open");

    // its folder is gone: it goes on in one of the host's own
    window.click(centre(&card(&window, &gone, "none")["rect"]));
    wait_until(|| sessions(&window).len() == 2);
    window.click(centre(&card(&window, &gone, "closed")["rect"])); // again, while it has no program
    std::thread::sleep(Duration::from_millis(1500));
    assert!(starts(&window.folder).len() == 1 && sessions(&window).len() == 2);
    writes(&window, "and here");
    wait_until(|| starts(&window.folder).len() == 2);
    assert!(ran_in(1).contains("/workspaces/"), "{}", ran_in(1));

    // what was just spoken to goes to the top: a place read before that is the place of the other card
    cards(&window, |all| all[0]["provider_session"] == gone.as_str());
    window.click(centre(&card(&window, &here, "open")["rect"]));
    window.until(|u| u["selected"] == made["session"]);
    assert!(sessions(&window).len() == 2 && starts(&window.folder).len() == 2, "the session that has it is shown, and no third one");
}

/// The owner's report of 2026-12-25 (M31-P07i).
#[test]
fn a_session_that_another_program_makes_or_renames_is_in_the_open_list_under_its_name_at_once() {
    let project = Folder::new();
    let id = a_conversation();
    let asked = "You are the main of this project";
    let desk = desk(&[(&id, asked, 1_760_000_010_000, project.path())]);
    let mut conn = desk.conn();
    let window = desk.open();
    assert_eq!(cards(&window, |_| true)[0]["title"], asked);
    let listed = |name: &str, sid: &str| {
        window.until(|u| {
            let of_agy: Vec<&Value> = u["sidebar"]["chats_entries"].as_array().unwrap().iter().filter(|c| c["provider"] == "agy").collect();
            of_agy.len() == 1 && of_agy[0]["title"] == name && of_agy[0]["open_session"] == sid
        });
    };
    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": project.path(), "resume_id": id, "name": "CVE-Critique"}));
    listed("CVE-Critique", &sid);
    conn.ok(json!({"op": "session.rename", "session": sid, "name": "Another name"}));
    listed("Another name", &sid);
}

//! What becomes of an account: a login that fails is shown against it and never answered by another one, and its removal takes what is its own and nothing else.

use lico_stage::accounts::{account, accounts, cred, give_key, home_of, reaching};
use lico_stage::proc::Proc;
use lico_stage::{argv, claude_args, host, lines, new_session, texts_of, wait_for, wait_until, Conn, Folder, Host, Keyring, Keys, Start};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

fn claude_host(folder: &Folder, keyring: &Keyring) -> Host {
    host(folder, reaching(keyring, Start::default().args(claude_args(folder))))
}

#[track_caller]
fn say(conn: &mut Conn, (session, generation): &(String, i64), text: &str) {
    conn.ok(json!({"op": "input", "session": session, "generation": generation, "request_id": text.replace([' ', ':'], "-"), "text": text}));
}

fn count(log: &Path, session: &str, line: &str) -> usize {
    lines(log, session).iter().filter(|l| *l == line).count()
}

#[test]
fn what_is_said_in_an_account_is_kept_as_long_as_the_person_said_for_their_own() {
    let (folder, keyring) = (Folder::new(), Keyring::new(Keys::Open));
    let own = folder.folder("own-claude");
    std::fs::write(own.join("settings.json"), json!({"cleanupPeriodDays": 3650}).to_string()).unwrap();
    let host = host(&folder, reaching(&keyring, Start::default().args(claude_args(&folder)).env("CLAUDE_CONFIG_DIR", &own)));
    let mut conn = host.conn();
    let work = account(&mut conn, "claude", "Work");
    give_key(&mut conn, &keyring, &folder, &work, "canary-key-work-9d02");
    new_session(&mut conn, "claude", json!({"account": work}));
    let given = wait_for(|| argv(&folder, "claude").pop());
    let at = given.iter().position(|word| word == "--settings").unwrap_or_else(|| panic!("no settings in {given:?}"));
    assert_eq!(serde_json::from_str::<Value>(&given[at + 1]).unwrap()["cleanupPeriodDays"], 3650, "or the program deletes it after 30 days");
}

/// The command by which a program asks for its key. The name of the door is new for each process.
fn key_command(argv: &[String]) -> String {
    let at = argv.iter().position(|word| word == "--settings").unwrap_or_else(|| panic!("no settings in {argv:?}"));
    let command = serde_json::from_str::<Value>(&argv[at + 1]).unwrap()["apiKeyHelper"].as_str().unwrap().to_string();
    let (before, name) = command.split_once("lico-broker-").unwrap();
    format!("{before}lico-broker-N{}", name.trim_start_matches(|c: char| c.is_ascii_alphanumeric()))
}

#[test]
fn a_login_that_fails_is_shown_against_its_account_and_no_other_account_key_or_mode_takes_over() {
    let (folder, keyring) = (Folder::new(), Keyring::new(Keys::Open));
    let host = claude_host(&folder, &keyring);
    let mut conn = host.conn();
    let [a, b] = ["Work", "Personal"].map(|label| account(&mut conn, "claude", label));
    give_key(&mut conn, &keyring, &folder, &a, "canary-key-work-3c71");
    let one = new_session(&mut conn, "claude", json!({}));
    assert_eq!(conn.session(&one.0)["account"], a);
    say(&mut conn, &one, "authfail");
    let all = texts_of(&host.log, &one.0, "[error] authentication failed");
    let issue = "[account issue] authentication_failed"; // of the try, and of the result
    let expected = ["[person]", ">> authfail", "[session started] model=simulator", issue, issue, "[turn failed] error_during_execution", "[error] authentication failed"];
    assert_eq!(all, expected);
    let listed = accounts(&mut conn);
    assert!(listed[&a]["issue"] == "authentication_failed" && listed[&a]["issue_sessions"] == json!([one.0]) && listed[&b].get("issue").is_none(), "{listed:?}");
    let entry = conn.session(&one.0);
    assert!(entry["account_issue"] == "authentication_failed" && entry["account"] == a, "{entry}");
    assert!([&a, &b].iter().all(|who| listed[*who].get("usage") == Some(&Value::Null)), "a use that is not known is not a zero: {listed:?}");
    assert!(listed[&a]["default"] == true && listed[&b]["default"] == false);
    let again = new_session(&mut conn, "claude", json!({}));
    assert_eq!(conn.session(&again.0)["account"], a, "the default is what it was");

    say(&mut conn, &one, "crash");
    wait_until(|| conn.session(&one.0)["state"] == "disconnected");
    conn.ok(json!({"op": "session.resume", "session": one.0, "generation": one.1}));
    assert_eq!(conn.session(&one.0)["account"], a);
    let started = wait_for(|| Some(argv(&folder, "claude")).filter(|all| all.len() >= 3));
    let first = started.iter().find(|argv| argv.iter().any(|word| word == "--settings")).unwrap();
    let back = started.iter().find(|argv| argv.iter().any(|word| word == "--resume")).unwrap();
    assert_eq!(key_command(back), key_command(first), "the same key");
    for argv in &started {
        assert!(!argv.iter().any(|word| word == "--dangerously-skip-permissions" || word.contains("ANTHROPIC_API_KEY")), "{argv:?}");
    }
    // a turn that ends well clears it, and only that
    assert_eq!(accounts(&mut conn)[&a]["issue"], "authentication_failed");
    let back = (one.0.clone(), one.1 + 1);
    say(&mut conn, &back, "hello");
    texts_of(&host.log, &one.0, "echo: hello");
    wait_until(|| accounts(&mut conn)[&a].get("issue").is_none());

    for who in [&a, &b] {
        conn.ok(json!({"op": "account.remove", "account": who, "sessions": "end"}));
    }
    assert!(accounts(&mut conn).is_empty());
    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "claude"})), "unknown_account", "a program that has had accounts never runs without one again");
}

/// M25-P23: a program that is signed out says it in its answer, and the result after it says `success`.
#[test]
fn a_signed_out_program_is_a_failed_login_and_never_a_success_and_a_good_turn_clears_it() {
    let (folder, keyring) = (Folder::new(), Keyring::new(Keys::Open));
    let host = claude_host(&folder, &keyring);
    let mut conn = host.conn();
    let a = account(&mut conn, "claude", "Work");
    let one = new_session(&mut conn, "claude", json!({}));
    let issue = "[account issue] authentication_failed";
    say(&mut conn, &one, "loggedout");
    let all = texts_of(&host.log, &one.0, "[turn failed] authentication_failed");
    assert_eq!(all, ["[person]", ">> loggedout", "[session started] model=simulator", "Not logged in - Please run /login", issue, "[turn failed] authentication_failed"]);
    assert_eq!(conn.session(&one.0)["account_issue"], "authentication_failed");
    let listed = accounts(&mut conn).remove(&a).unwrap();
    assert!(listed["issue"] == "authentication_failed" && listed["issue_sessions"] == json!([one.0]), "{listed}");

    // an error that is not about the account neither names an issue nor clears the one that is known
    say(&mut conn, &one, "apierror");
    texts_of(&host.log, &one.0, "[turn failed] error");
    assert_eq!(count(&host.log, &one.0, issue), 1);
    assert_eq!(conn.session(&one.0)["account_issue"], "authentication_failed");
    say(&mut conn, &one, "hello");
    texts_of(&host.log, &one.0, "echo: hello");
    wait_until(|| conn.session(&one.0).get("account_issue").is_none());
    assert!(accounts(&mut conn)[&a].get("issue").is_none());

    // the program ends before any result: its answer has said it already
    say(&mut conn, &one, "loggedoutcut");
    wait_until(|| conn.session(&one.0)["account_issue"] == "authentication_failed");
    assert_eq!(count(&host.log, &one.0, issue), 2);
}

#[test]
fn a_removal_names_the_sessions_first_and_takes_the_key_and_the_home_of_that_account_only() {
    let (folder, keyring) = (Folder::new(), Keyring::new(Keys::Open));
    let host = claude_host(&folder, &keyring);
    let mut conn = host.conn();
    let [a, b, c] = ["Work", "Personal", "Spare"].map(|label| account(&mut conn, "claude", label));
    let secrets = ["canary-key-a-8e20", "canary-key-b-8e20", "canary-key-c-8e20"];
    let refs = [(&a, secrets[0]), (&b, secrets[1]), (&c, secrets[2])].map(|(who, secret)| give_key(&mut conn, &keyring, &folder, who, secret));
    let [a1, a2, on_b, on_c] = [&a, &a, &b, &c].map(|who| new_session(&mut conn, "claude", json!({"account": who})));
    say(&mut conn, &a1, "slow:40");
    say(&mut conn, &on_b, "slow:40");
    say(&mut conn, &a2, "history of a2");
    texts_of(&host.log, &a2.0, "echo: history of a2");
    let marker = home_of(&folder, &b).join("claude/marker.txt");
    std::fs::write(&marker, "b").unwrap();
    let key = |reference: &str| {
        let said = cred(&keyring, &folder.join("credentials"), &["helper", "--ref", reference], None);
        (said.status.code().unwrap(), String::from_utf8(said.stdout).unwrap().trim().to_string())
    };
    let gone = (4, String::new());

    let mut of_a = [a1.0.clone(), a2.0.clone()];
    of_a.sort();
    let named = conn.ok(json!({"op": "account.affected", "account": a}));
    let sorted = |all: &Value, field: Option<&str>| {
        let mut all: Vec<String> = all.as_array().unwrap().iter().map(|s| field.map_or(s, |f| &s[f]).as_str().unwrap().to_string()).collect();
        all.sort();
        all
    };
    assert_eq!(sorted(&named["sessions"], Some("session")), of_a);
    assert_eq!(sorted(&named["sessions"], Some("state")), ["running", "running"]);
    assert_eq!(conn.refused(json!({"op": "account.remove", "account": a})), "bad_request", "what happens to them must be chosen");
    assert_eq!(conn.refused(json!({"op": "account.remove", "account": a, "sessions": "whatever"})), "bad_request");
    assert_eq!(conn.refused(json!({"op": "account.remove", "account": "a000000000000", "sessions": "detach"})), "unknown_account");

    // detach: the work goes on; the account and its key go
    let removed = conn.ok(json!({"op": "account.remove", "account": a, "sessions": "detach"}));
    assert!(removed["metadata_removed"] == true && removed["credential"] == "removed" && removed["home"] == "kept", "{removed}");
    assert_eq!(removed["remote_revocation"], "not_performed", "the login at the provider is another thing, and it is said");
    assert_eq!(sorted(&removed["affected"], None), of_a);
    assert_eq!(key(&refs[0]), gone);
    assert_eq!([key(&refs[1]), key(&refs[2])], [(0, secrets[1].to_string()), (0, secrets[2].to_string())]);
    assert_eq!(accounts(&mut conn).into_keys().collect::<std::collections::BTreeSet<_>>(), [b.clone(), c.clone()].into());
    assert!(home_of(&folder, &a).exists());
    let ticks = |sid: &str| lines(&host.log, sid).iter().filter(|l| l.starts_with("tick ")).count();
    let before = ticks(&a1.0);
    assert!(before < 36, "the turn is at its end already, which says nothing of a turn that runs on");
    wait_until(|| ticks(&a1.0) > before + 3);
    assert_eq!(conn.session(&a1.0)["state"], "running");
    assert!(count(&host.log, &a2.0, "echo: history of a2") == 1 && ticks(&on_b.0) > 0);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "b");

    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "claude"})), "unknown_account", "the default went, and no other takes its place by itself");
    conn.ok(json!({"op": "account.default", "account": b}));
    let next = new_session(&mut conn, "claude", json!({}));
    assert_eq!(conn.session(&next.0)["account"], b);

    // end: its sessions and its home go with it
    let removed = conn.ok(json!({"op": "account.remove", "account": c, "sessions": "end"}));
    assert!(removed["affected"] == json!([on_c.0]) && removed["home"] == "removed", "{removed}");
    assert_eq!(conn.refused(json!({"op": "snapshot", "session": on_c.0})), "unknown_session");
    assert!(!home_of(&folder, &c).exists());
    assert!(conn.session(&on_b.0)["state"] == "running" && marker.exists());

    let renewed = give_key(&mut conn, &keyring, &folder, &b, "canary-key-b2-5f19");
    assert_eq!(key(&refs[1]), gone, "a key that is replaced is not left in the keyring");
    assert_eq!(key(&renewed), (0, "canary-key-b2-5f19".to_string()));

    keyring.lock();
    let before = accounts(&mut conn);
    for sessions in ["detach", "end"] {
        assert_eq!(conn.refused(json!({"op": "account.remove", "account": b, "sessions": sessions})), "credential_store_unavailable");
    }
    assert!(accounts(&mut conn) == before && conn.session(&on_b.0)["state"] == "running", "nothing was removed");
}

#[test]
fn a_host_that_cannot_read_its_accounts_does_not_start_instead_of_running_sessions_without_one() {
    let folder = Folder::new();
    std::fs::write(folder.folder("accounts").join("accounts.json"), "{not json").unwrap();
    let socket = folder.join("host.sock");
    let mut command = Command::new(lico_stage::build().join("lico-host"));
    command.arg("--socket").arg(&socket).args(["--sessions", "0", "--producing", "0"]).env("HOME", folder.folder("home")).env("PATH", "/usr/bin:/bin");
    command.stderr(std::fs::File::create(folder.join("said")).unwrap());
    let end = Proc::start(command).ends_within(Duration::from_secs(20)).expect("it runs without its accounts");
    let said = std::fs::read_to_string(folder.join("said")).unwrap();
    assert!(!end.success() && said.contains("accounts.json"), "{end:?} {said}");
    assert!(!socket.exists());
}

#[test]
fn sixty_four_accounts_are_kept_one_more_is_refused_and_leaves_nothing_and_a_removal_makes_room() {
    let folder = Folder::new();
    let host = host(&folder, Start::default());
    let mut conn = host.conn();
    let made: Vec<String> = (0..64).map(|i| account(&mut conn, if i % 2 == 0 { "claude" } else { "codex" }, &format!("No {i}"))).collect();
    let one_more = json!({"op": "account.create", "provider": "claude", "label": "One more"});
    assert_eq!(conn.refused(one_more.clone()), "busy");
    let listed = accounts(&mut conn);
    assert!(made.iter().all(|id| listed.contains_key(id)) && listed.values().all(|a| a["label"] != "One more"), "{listed:?}");
    conn.ok(json!({"op": "account.remove", "account": made[5], "sessions": "end"}));
    conn.ok(one_more);
}

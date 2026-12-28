//! Whether an account is signed in: its own program says it, and what happens in a turn or a sign-in changes it at once.

use lico_stage::accounts::{account, accounts, login_args};
use lico_stage::{claude_args, host, new_session, texts_of, wait_until, Computers, Conn, Folder, Host, Start};
use serde_json::{json, Value};

/// The sign-in of every program is the stand-in that wants a code; Claude is the stand-in too.
fn both_host(folder: &Folder, start: Start) -> Host {
    host(folder, start.args(login_args(&["login", "code"])).args(claude_args(folder)))
}

fn login(conn: &mut Conn, who: &str) -> Value {
    conn.ok(json!({"op": "account.login.status", "account": who}))
}

/// The program is asked now.
fn checked(conn: &mut Conn, who: &str) -> Value {
    conn.ok(json!({"op": "account.login.status", "account": who, "check": true}))["signed_in"].take()
}

/// What the list says; the list never waits for the program.
fn listed(conn: &mut Conn, who: &str) -> Value {
    accounts(conn).remove(who).unwrap()["signed_in"].take()
}

fn sign_in(conn: &mut Conn, who: &str) {
    conn.ok(json!({"op": "account.login.start", "account": who}));
    wait_until(|| login(conn, who)["needs_code"] == true);
    conn.ok(json!({"op": "account.login.input", "account": who, "code": "CANARYCODE9"}));
    wait_until(|| login(conn, who)["state"] == "succeeded");
}

#[test]
fn each_program_says_it_in_its_own_way_and_a_sign_in_that_ends_well_makes_it_true_for_that_account() {
    let folder = Folder::new();
    let host = both_host(&folder, Start::default());
    let mut conn = host.conn();
    let (claude, codex) = (account(&mut conn, "claude", "Left"), account(&mut conn, "codex", "Right"));
    assert!(accounts(&mut conn)[&claude].get("signed_in").is_some(), "the first answer may be: not known");
    wait_until(|| listed(&mut conn, &claude) == false && listed(&mut conn, &codex) == false);
    assert_eq!([checked(&mut conn, &claude), checked(&mut conn, &codex)], [json!(false), json!(false)]);
    assert_eq!(login(&mut conn, &claude)["signed_in"], false, "what is remembered, and nobody is asked");
    sign_in(&mut conn, &claude);
    wait_until(|| listed(&mut conn, &claude) == true);
    assert_eq!(listed(&mut conn, &codex), false);
    assert_eq!(checked(&mut conn, &claude), true, "the program says so too");
}

#[test]
fn a_failed_login_says_signed_out_a_good_turn_signed_in_and_a_sign_in_clears_every_session_of_the_account() {
    let folder = Folder::new();
    let host = both_host(&folder, Start::default());
    let mut conn = host.conn();
    let who = account(&mut conn, "claude", "Left");
    let all = [(); 3].map(|()| new_session(&mut conn, "claude", json!({"account": who})));
    let [first, second, third] = &all;
    let say = |conn: &mut Conn, (sid, generation): &(String, i64), text: &str| {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": text.replace(' ', "-"), "text": text}));
    };
    let failed = |conn: &mut Conn, sid: &str| wait_until(|| conn.session(sid)["account_issue"] == "authentication_failed");
    assert_eq!(checked(&mut conn, &who), false);
    say(&mut conn, first, "hello");
    texts_of(&host.log, &first.0, "echo: hello");
    wait_until(|| conn.session(&first.0)["activity"] == "idle");
    assert_eq!(listed(&mut conn, &who), true, "whatever the program said before");
    say(&mut conn, third, "loggedoutcut");
    failed(&mut conn, &third.0);
    assert_eq!(listed(&mut conn, &who), false, "said before the program ended without a result");
    say(&mut conn, first, "hello again");
    wait_until(|| listed(&mut conn, &who) == true);
    for one in [first, second] {
        say(&mut conn, one, "loggedout");
        failed(&mut conn, &one.0);
    }
    let entry = accounts(&mut conn).remove(&who).unwrap();
    assert!(entry["signed_in"] == false && entry["issue"] == "authentication_failed", "{entry}");
    let mut with_it: Vec<_> = entry["issue_sessions"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
    let mut expected = all.clone().map(|(sid, _)| sid);
    (with_it.sort(), expected.sort());
    assert_eq!(with_it, expected);

    sign_in(&mut conn, &who);
    wait_until(|| accounts(&mut conn)[&who].get("issue").is_none());
    for (sid, _) in &all {
        assert!(conn.session(sid).get("account_issue").is_none(), "also of the session whose program has ended");
    }
    assert_eq!(listed(&mut conn, &who), true);
}

/// The window lists the accounts of a computer before the person chose it, and no connection is made for that.
#[test]
fn an_account_on_another_computer_is_asked_only_when_the_person_asks() {
    let folder = Folder::new();
    let computers = Computers::new(&folder, &["gpu-box"], &[]); // it is named, and it does not answer
    let host = both_host(&folder, Start::default().arg("--ssh").arg(&computers.ssh).arg("--ssh-config").arg(&computers.config));
    let mut conn = host.conn();
    let near = account(&mut conn, "claude", "Near");
    let far = conn.ok(json!({"op": "account.create", "provider": "claude", "label": "Far", "ssh_host": "gpu-box"}))["account"].as_str().unwrap().to_string();
    for _ in 0..3 {
        assert_eq!(listed(&mut conn, &far), Value::Null, "not known, which is not signed out");
        wait_until(|| listed(&mut conn, &near) == false); // the one of this computer is asked in the background
    }
    assert_eq!(computers.calls(), [""; 0]);
    assert_eq!(checked(&mut conn, &far), Value::Null, "an answer that does not come says nothing");
    assert_eq!(computers.calls(), ["gpu-box"]);
}

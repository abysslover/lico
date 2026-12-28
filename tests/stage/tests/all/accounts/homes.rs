//! Two accounts of one program share nothing, and a session keeps the account it was started with until its program is gone.

use lico_stage::accounts::{account, accounts, cred, files_under, home_of};
use lico_stage::proc::environ;
use lico_stage::{host, lines, new_session, texts_of, wait_for, wait_until, Folder, Host, Keyring, Keys, Programs, Start};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const NOBODY: &str = "a000000000000";

fn codex_host(folder: &Folder) -> Host {
    host(folder, Start::default().args(Programs::new().with(folder, "codex", &[]).args(folder)))
}

/// What the program answered to `home`: a variable of its environment.
fn said(log: &Path, session: &str, name: &str) -> String {
    let start = format!("{name} ");
    wait_for(|| lines(log, session).into_iter().rev().find_map(|line| line.strip_prefix(&start).map(str::to_string)))
}

#[test]
fn two_accounts_of_one_program_share_no_home_no_login_file_no_environment_and_no_key() {
    let folder = Folder::new();
    let host = codex_host(&folder);
    let mut conn = host.conn();
    let all = ["Work", "Personal"].map(|label| account(&mut conn, "codex", label));
    assert_ne!(all[0], all[1]);
    let sessions = all.clone().map(|who| new_session(&mut conn, "codex", json!({"account": who})));
    let mut homes = Vec::new();
    for ((sid, generation), who) in sessions.iter().zip(&all) {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "h", "text": "home"}));
        let both = ["CODEX_HOME", "HOME"].map(|name| PathBuf::from(said(&host.log, sid, name)));
        for home in &both {
            assert!(home.starts_with(home_of(&folder, who)) && *home != home_of(&folder, who), "{}", home.display());
            assert_eq!(std::fs::metadata(home).unwrap().permissions().mode() & 0o777, 0o700, "{}", home.display());
        }
        let env = environ(conn.agent_pid(sid));
        assert_eq!(["CODEX_HOME", "HOME"].map(|name| PathBuf::from(&env[name])), both, "the process holds the home of its own account");
        homes.push(both);
    }
    assert!(homes[0][0] != homes[1][0] && homes[0][1] != homes[1][1], "{homes:?}");
    let person = ["CODEX_HOME", "HOME"].map(std::env::var_os);
    assert!(homes.iter().all(|both| both.iter().zip(&person).all(|(home, own)| own.as_deref() != Some(home.as_os_str()))), "never the home of the one who runs this");

    // the login file a program keeps is in its own home only
    for ((sid, generation), login) in sessions.iter().zip(["login-of-a", "login-of-b"]) {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "w", "text": format!("write:{login}")}));
        texts_of(&host.log, sid, "wrote");
    }
    let mut kept: Vec<_> = files_under(&folder.join("accounts")).into_iter().filter(|(path, _)| path.ends_with("auth.json")).collect();
    let mut expected: Vec<_> = homes.iter().zip(["login-of-a", "login-of-b"]).map(|(both, login)| (both[0].join("auth.json"), login.as_bytes().to_vec())).collect();
    (kept.sort(), expected.sort());
    assert_eq!(kept, expected);

    let keyring = Keyring::new(Keys::Open);
    let data = folder.join("credentials");
    let secrets = ["canary-key-account-a-91", "canary-key-account-b-47"];
    for (who, secret) in all.iter().zip(secrets) {
        let args = ["add", "--provider", "codex", "--account", who, "--kind", "api_key", "--label", &format!("key ending {}", &secret[secret.len() - 2..])];
        let done = cred(&keyring, &data, &args, Some(&format!("{secret}\n")));
        assert!(done.status.success(), "{done:?}");
    }
    let listed: Vec<Value> = serde_json::from_slice(&cred(&keyring, &data, &["list"], None).stdout).unwrap();
    assert!(listed.len() == 2 && listed[0]["ref"] != listed[1]["ref"], "{listed:?}");
    for (who, secret) in all.iter().zip(secrets) {
        let entry = listed.iter().find(|entry| entry["account"] == who.as_str()).unwrap_or_else(|| panic!("no key of {who}: {listed:?}"));
        let read = cred(&keyring, &data, &["helper", "--ref", entry["ref"].as_str().unwrap()], None);
        assert_eq!(String::from_utf8(read.stdout).unwrap().trim(), secret);
    }
}

#[test]
fn a_session_keeps_its_account_when_the_default_changes_and_is_moved_only_when_its_program_is_gone() {
    let folder = Folder::new();
    let host = codex_host(&folder);
    let mut conn = host.conn();
    let [a, b] = ["Work", "Personal"].map(|label| account(&mut conn, "codex", label));
    let other = account(&mut conn, "claude", "Other tool");
    let listed = accounts(&mut conn);
    assert!(listed[&a]["default"] == true && listed[&b]["default"] == false && listed[&other]["default"] == true, "the first of each program is its default: {listed:?}");
    let (first, generation) = new_session(&mut conn, "codex", json!({}));
    assert_eq!(conn.session(&first)["account"], a);
    let before = environ(conn.agent_pid(&first))["CODEX_HOME"].clone();
    conn.ok(json!({"op": "account.default", "account": b}));
    let (second, generation_2) = new_session(&mut conn, "codex", json!({}));
    assert!(conn.session(&second)["account"] == b && conn.session(&first)["account"] == a, "the default is for new sessions");
    let [now, new] = [&first, &second].map(|sid| environ(conn.agent_pid(sid))["CODEX_HOME"].clone());
    assert!(now == before && new != before, "{before:?} {now:?} {new:?}");

    let count = |conn: &mut lico_stage::Conn| conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().len();
    let there = count(&mut conn);
    for wrong in [NOBODY, &other] {
        assert_eq!(conn.refused(json!({"op": "session.create", "kind": "codex", "account": wrong})), "unknown_account", "{wrong}");
    }
    assert_eq!(count(&mut conn), there, "nothing was started");

    // a program that runs holds the login of its account: in a turn and between turns
    let move_to = |sid: &str, generation: i64, who: &str| json!({"op": "session.rebind", "session": sid, "generation": generation, "account": who});
    conn.ok(json!({"op": "input", "session": first, "generation": generation, "request_id": "slow", "text": "slow:30"}));
    texts_of(&host.log, &first, "tick 0");
    let pid = conn.agent_pid(&first);
    assert_eq!(conn.refused(move_to(&first, generation, &b)), "busy");
    let entry = conn.session(&first);
    assert!(entry["state"] == "running" && entry["generation"] == generation && conn.agent_pid(&first) == pid, "a refused move touches nothing: {entry}");
    conn.ok(json!({"op": "input", "session": second, "generation": generation_2, "request_id": "quiet", "text": "hello"}));
    assert_eq!(conn.refused(move_to(&second, generation_2, &a)), "busy");
    texts_of(&host.log, &second, "echo: hello");
    wait_until(|| conn.session(&second)["activity"] == "idle");
    assert_eq!(conn.refused(move_to(&second, generation_2, &a)), "busy");
    assert!(conn.session(&first)["account"] == a && conn.session(&second)["account"] == b);
    assert_eq!(conn.refused(move_to(&first, generation, NOBODY)), "unknown_account");

    let (third, generation_3) = new_session(&mut conn, "codex", json!({}));
    conn.ok(json!({"op": "input", "session": third, "generation": generation_3, "request_id": "boom", "text": "crash"}));
    wait_until(|| conn.session(&third)["state"] == "disconnected");
    let moved = conn.ok(move_to(&third, generation_3, &a));
    assert_eq!(moved["generation"], generation_3 + 1);
    let entry = conn.session(&third);
    assert!(entry["account"] == a && entry["state"] == "running", "{entry}");
    assert_eq!(conn.refused(json!({"op": "input", "session": third, "generation": generation_3, "request_id": "old", "text": "x"})), "stale_generation");
    conn.ok(json!({"op": "input", "session": third, "generation": moved["generation"], "request_id": "home", "text": "home"}));
    assert!(Path::new(&said(&host.log, &third, "CODEX_HOME")).starts_with(home_of(&folder, &a)));
}

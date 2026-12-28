//! The sign-in of an account: it runs in the folder of the account, its code reaches nothing the host keeps, and an attempt never outlives its end.

use lico_stage::accounts::{account, home_of, login_args, that_hold};
use lico_stage::{host, proc::ended, wait_for, wait_until, wait_upto, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

const URL: &str = "https://login.example.invalid/authorize?state=CANARYURLSTATE7";

fn login_host(folder: &Folder, manner: &str, more: &[&str]) -> Host {
    host(folder, Start::default().args(login_args(&["login", manner])).args(more))
}

fn login(conn: &mut Conn, what: &str, account: &str) -> Value {
    conn.call(json!({"op": format!("account.login.{what}"), "account": account}))
}

/// Types `text` into `lico account login`.
fn typed(host: &Host, account: &str, text: &str) -> (Option<i32>, String, String) {
    let mut command = Command::new(lico_stage::build().join("lico"));
    command.arg("--socket").arg(&host.socket).args(["account", "login", account]);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(text.as_bytes());
    let Output { status, stdout, stderr } = lico_stage::proc::finished(child, lico_stage::COMMAND);
    (status.code(), String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

#[test]
fn a_sign_in_runs_in_the_folder_of_the_account_and_nothing_of_it_reaches_log_registry_or_arguments() {
    let folder = Folder::new();
    let host = login_host(&folder, "code", &[]);
    let mut conn = host.conn();
    let who = account(&mut conn, "codex", "Work");
    assert_eq!(login(&mut conn, "start", &who)["ok"], 1);
    let shown = wait_for(|| Some(login(&mut conn, "status", &who)).filter(|s| s["needs_code"] == true));
    assert!(shown["url"] == URL && shown["state"] == "code", "the escape codes and the prose around the address are gone: {shown}");
    conn.ok(json!({"op": "account.login.input", "account": who, "code": "CANARYCODE9"}));
    let done = wait_for(|| Some(login(&mut conn, "status", &who)).filter(|s| s["state"] == "succeeded"));
    assert_eq!(done["exit_code"], 0);
    let own = home_of(&folder, &who);
    let seen: Value = serde_json::from_slice(&std::fs::read(own.join("home/seen.json")).unwrap()).unwrap();
    assert!(own.join("codex/auth.json").exists());
    assert_eq!(std::fs::read_to_string(own.join("home/received_code")).unwrap(), "CANARYCODE9");
    // no display, no bus, none of the variables of the host
    let allowed = ["HOME", "CODEX_HOME", "RUSTUP_HOME", "NO_COLOR", "BROWSER", "PATH", "LANG", "PWD", "SHLVL", "_", "LC_CTYPE"];
    assert!(seen["env"].as_array().unwrap().iter().all(|name| allowed.contains(&name.as_str().unwrap())), "{seen}");
    assert!(seen["cwd"] == own.join("home").to_str().unwrap() && seen["words"] == json!(["login"]), "{seen}");
    for secret in ["CANARYCODE9", "CANARYURLSTATE7"] {
        assert_eq!(that_hold(secret, &[&host.log, &folder.join("registry")]), [""; 0].map(std::path::PathBuf::from));
        assert!(!host.errors().contains(secret));
    }
    for part in ["cmdline", "environ"] {
        let data = std::fs::read(format!("/proc/{}/{part}", host.pid)).unwrap();
        assert!(!String::from_utf8_lossy(&data).contains("CANARY"), "{part}");
    }
    assert!(!conn.ok(json!({"op": "status"})).to_string().contains("CANARYCODE9"));
    // a code is refused when none was asked for
    assert_eq!(conn.refused(json!({"op": "account.login.input", "account": who, "code": "late"})), "no_code_expected");
}

#[test]
fn an_account_has_one_sign_in_at_a_time_and_its_end_ends_the_process() {
    let folder = Folder::new();
    let host = login_host(&folder, "hang", &["--login-timeout", "3"]);
    let mut conn = host.conn();
    let (a, b) = (account(&mut conn, "codex", "One"), account(&mut conn, "codex", "Two"));
    assert_eq!(login(&mut conn, "start", &a)["ok"], 1);
    assert_eq!(login(&mut conn, "start", &a)["error"], "busy");
    assert_eq!(login(&mut conn, "start", &b)["ok"], 1, "another account has its own");
    let [pid_a, pid_b]: [i32; 2] = [&a, &b].map(|who| wait_for(|| std::fs::read_to_string(home_of(&folder, who).join("home/pid")).ok()?.parse().ok()));
    assert_eq!(login(&mut conn, "cancel", &a)["ok"], 1);
    let over = wait_for(|| Some(login(&mut conn, "status", &a)).filter(|s| s["state"] == "cancelled"));
    wait_until(|| ended(pid_a)); // the process is gone, not only marked
    assert!(over["url"].is_null() && over["needs_code"] != true, "a sign-in that is over leaves no address behind: {over}");
    wait_upto(Duration::from_secs(10), || (login(&mut conn, "status", &b)["state"] == "timed_out").then_some(()));
    wait_until(|| ended(pid_b));
    assert_eq!(login(&mut conn, "start", &a)["ok"], 1, "and it can be started again");
    assert_eq!(login(&mut conn, "start", "a000000000000")["error"], "unknown_account");
}

/// M25-P23: run with `!` in a session (no keyboard) the command sent an empty code and left the attempt waiting; the next run answered `busy` and said nothing.
#[test]
fn the_command_sends_no_code_nobody_typed_and_an_attempt_left_waiting_does_not_block_the_next_one() {
    let folder = Folder::new();
    let host = login_host(&folder, "code", &[]);
    let mut conn = host.conn();
    let who = account(&mut conn, "codex", "Work");
    let (code, out, errors) = typed(&host, &who, "");
    assert!(code == Some(1) && errors.contains("no code was typed") && !(out.clone() + &errors).contains("bad_request"), "{code:?} {out} {errors}");
    wait_until(|| login(&mut conn, "status", &who)["state"] == "cancelled");
    // one that someone else left waiting
    assert_eq!(login(&mut conn, "start", &who)["ok"], 1);
    wait_until(|| login(&mut conn, "status", &who)["needs_code"] == true);
    let (code, out, errors) = typed(&host, &who, "CANARYCODE9\n");
    assert!(code == Some(0) && errors.contains("signed in") && !(out.clone() + &errors).contains("busy"), "{code:?} {out} {errors}");
}

#[test]
fn the_command_signs_an_account_in_with_a_pasted_code() {
    let folder = Folder::new();
    let host = login_host(&folder, "code", &[]);
    let who = account(&mut host.conn(), "codex", "Work");
    let (code, out, errors) = typed(&host, &who, "CANARYCODE9\n");
    assert!(code == Some(0) && errors.contains(URL) && errors.contains("signed in"), "{code:?} {out} {errors}");
    assert!(!(out + &errors).contains("CANARYCODE9"), "the code is not echoed");
    // the command of the provider answers, not a guess
    assert!(String::from_utf8(host.cli(&["account", "auth", &who]).stdout).unwrap().contains("signed_in"));
}

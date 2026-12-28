//! Accounts whose program runs on another computer, and the sign-in there: its folder is there and closed to others, and the code reaches nothing of this computer.

use super::{account_there, all, holds, mode, printed, with_http, BOX};
use lico_stage::accounts::{accounts, home_of, that_hold};
use lico_stage::{build, wait_for, wait_until, Computers, Conn, Desk, Folder, Start};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const URL: &str = "https://login.example.invalid/authorize?state=CANARYURLSTATE7";
const CODE: &str = "CANARYCODE9";

fn computers(folder: &Folder) -> Computers {
    let computers = Computers::new(folder, &[BOX, "build-srv"], &[BOX, "build-srv"]);
    for (computer, kind) in [(BOX, "claude"), ("build-srv", "codex")] {
        computers.install_sign_in(computer, kind);
    }
    computers
}

/// The folder of an account on a computer.
fn there(computers: &Computers, computer: &str, account: &str) -> PathBuf {
    computers.home(computer).join(".local/state/lico/accounts").join(account)
}

fn login(conn: &mut Conn, what: &str, account: &str, more: Value) -> Value {
    let mut request = json!({"op": format!("account.login.{what}"), "account": account});
    more.as_object().into_iter().flatten().for_each(|(name, value)| request[name] = value.clone());
    conn.ok(request)
}

fn read(at: &Path) -> String {
    std::fs::read_to_string(at).unwrap_or_else(|cause| panic!("{}: {cause}", at.display()))
}

#[test]
fn an_account_of_another_computer_is_made_in_three_ways_and_signed_in_there_in_a_closed_folder() {
    let folder = Folder::new();
    let computers = computers(&folder);
    let (host, api) = with_http(&folder, Start::default().args(computers.args()));
    let mut conn = host.conn();
    let near = conn.ok(json!({"op": "account.create", "provider": "claude", "label": "Near"}));
    assert!(near["ssh_host"].is_null(), "{near}");
    let made = printed(&host, &["account", "create", "--provider", "claude", "--label", "Cluster", "--ssh-host", BOX]);
    assert!(made["ok"] == 1 && made["ssh_host"] == BOX, "{made}");
    let (code, by_http) = api("POST", "/v1/accounts", Some(json!({"provider": "codex", "label": "BuildBot", "ssh_host": "build-srv"})));
    assert!(code == 200 && by_http["ssh_host"] == "build-srv", "{by_http}");
    let [near, claude, codex] = [&near, &made, &by_http].map(|made| made["account"].as_str().unwrap().to_string());
    for bad in ["-oProxyCommand=id", ""] {
        assert_eq!(conn.refused(json!({"op": "account.create", "provider": "claude", "label": "Bad", "ssh_host": bad})), "bad_request", "{bad:?}");
    }
    assert_eq!(api("POST", "/v1/accounts", Some(json!({"provider": "claude", "label": "Bad", "ssh_host": "-V"}))).0, 400);
    assert_eq!(conn.ok(json!({"op": "account.rename", "account": claude, "label": "GPU Cluster"}))["ssh_host"], BOX);
    let listed = accounts(&mut conn);
    let is = |id: &str| (listed[id]["label"].as_str().unwrap(), listed[id]["ssh_host"].as_str());
    assert_eq!([is(&near), is(&claude), is(&codex)], [("Near", None), ("GPU Cluster", Some(BOX)), ("BuildBot", Some("build-srv"))]);

    login(&mut conn, "start", &claude, json!({"method": "browser"}));
    let asks = wait_for(|| Some(login(&mut conn, "status", &claude, json!({}))).filter(|s| s["needs_code"] == true));
    assert!(asks["url"] == URL && asks["state"] == "code", "{asks}");
    login(&mut conn, "input", &claude, json!({"code": CODE}));
    wait_until(|| login(&mut conn, "status", &claude, json!({}))["state"] == "succeeded");
    let own = there(&computers, BOX, &claude);
    assert_eq!([&own, &own.join("home"), &own.join("claude")].map(|at| mode(at)), [0o700; 3]);
    assert_eq!(read(&own.join("home/received_code")), CODE);
    let seen: Value = serde_json::from_str(&read(&own.join("home/seen.json"))).unwrap();
    assert!(seen["words"] == json!(["auth", "login"]) && Path::new(seen["cwd"].as_str().unwrap()) == own.join("home").canonicalize().unwrap(), "{seen}");
    assert!(!seen["env"].as_array().unwrap().contains(&json!("DISPLAY")), "{seen}");
    assert!(own.join("claude/auth.json").exists() && !home_of(&folder, &claude).join("claude/auth.json").exists(), "the sign-in is there and not here");
    for secret in [CODE, "CANARYURLSTATE7"] {
        assert_eq!(that_hold(secret, &[&host.log, &folder.join("registry"), &folder.join("accounts")]), [""; 0].map(PathBuf::from));
        assert!(!host.errors().contains(secret));
    }

    // Codex on the other one, with the command: the program there says whether it is signed in
    let mut signed = || login(&mut conn, "status", &codex, json!({"check": true}))["signed_in"].clone();
    assert_eq!(signed(), false);
    let mut command = std::process::Command::new(build().join("lico"));
    command.arg("--socket").arg(&host.socket).args(["account", "login", &codex]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut typed = command.spawn().unwrap();
    typed.stdin.take().unwrap().write_all(format!("{CODE}\n").as_bytes()).unwrap();
    let done = lico_stage::proc::finished(typed, lico_stage::COMMAND);
    let said = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    assert!(done.status.success() && said.contains("signed in") && !said.contains(CODE), "{said}");
    assert_eq!(signed(), true);
    assert_eq!(read(&there(&computers, "build-srv", &codex).join("home/received_code")), CODE);
}

#[test]
fn the_window_makes_an_account_of_another_computer_and_signs_it_in_there() {
    let desk = Desk::new();
    let computers = computers(&desk.folder);
    desk.set("LICO_NO_AUTO_OPEN", "1").host(0, &computers.args());
    let mut conn = desk.conn();
    conn.ok(json!({"op": "account.create", "provider": "claude", "label": "Near"}));
    let window = desk.open();
    let title = |title: &str| window.until(|u| u["panel"]["title"] == title)["panel"].clone();
    window.key("ctrl+a");
    assert!(holds(&title("Accounts")["body"], "A  add a new account"));
    window.key("a");
    let asks = window.until(|u| u["panel"]["title"] == "New claude account" && u["panel"]["text_entry"] == true);
    assert!(holds(&asks["panel"]["body"], "local (this machine)"), "{}", asks["panel"]);
    window.key("Down");
    assert!(holds(&title("New claude account [ssh: gpu-box]")["body"], "ssh: gpu-box"));
    window.type_text("Cluster");
    window.key("Return");
    assert!(holds(&title("Account: claude / Cluster [ssh: gpu-box]")["body"], "host: ssh:gpu-box"));
    window.key("s");
    let asks = window.until(|u| u["panel"]["title"] == "Sign in: claude / Cluster [ssh: gpu-box]" && holds(&u["panel"]["body"], URL) && u["panel"]["text_entry"] == true);
    assert!(holds(&asks["panel"]["body"], "host: ssh:gpu-box"), "{}", asks["panel"]);
    window.type_text(CODE);
    let masked = window.until(|u| u["panel"]["input_len"] == CODE.len());
    assert!(masked["panel"]["input"] == "*".repeat(CODE.len()) && !masked.to_string().contains(CODE), "{}", masked["panel"]);
    window.key("Return");
    let done = window.until(|u| u["panel"]["title"] == "Account: claude / Cluster [ssh: gpu-box]" && holds(&u["panel"]["body"], "Signed in."));
    assert!(!done.to_string().contains(CODE));
    let account = accounts(&mut conn).into_iter().find(|(_, a)| a["ssh_host"] == BOX).unwrap().0;
    assert_eq!(read(&there(&computers, BOX, &account).join("home/received_code")), CODE);

    // the list of the accounts and the form of a new session name the computer
    window.key("Escape");
    assert!(holds(&title("Accounts")["body"], "claude / Cluster [ssh: gpu-box]"));
    window.key("Escape");
    window.until(|u| u["panel"].is_null());
    window.open_form();
    window.keys(&["Up", "Right"]);
    let form = window.until(|u| u["panel"]["form"]["account"] == account.as_str());
    assert!(holds(&form["panel"]["body"], "< Cluster [ssh: gpu-box] >"), "{}", form["panel"]);
}

/// An account of a computer that does not answer can be made, and no session of it.
#[test]
fn a_session_is_refused_in_words_when_its_computer_or_its_folder_is_not_there() {
    let folder = Folder::new();
    let bench = super::bench(&folder);
    let host = lico_stage::host(&folder, Start::default().args(bench.computers.args()));
    let mut conn = host.conn();
    let (away, here) = (account_there(&mut conn, "claude", "Away", "offline-box"), account_there(&mut conn, "claude", "There", BOX));
    let project = super::text(&bench.project);
    let own = bench.home.join(".local/state/lico");
    for (account, more, why) in [
        (&away, json!({}), "ssh_unreachable"),
        (&here, json!({"cwd": "/nonexistent/remote"}), "folder_missing"),
        (&here, json!({"cwd": project, "worktree_branch": "feat/remote"}), "option_unavailable"),
        (&here, json!({"cwd": own}), "folder_protected"),
    ] {
        let mut request = json!({"op": "session.create", "kind": "claude", "account": account});
        more.as_object().unwrap().iter().for_each(|(name, value)| request[name] = value.clone());
        assert_eq!(conn.refused(request), why, "{more}");
    }
    assert_eq!(all(&conn.ok(json!({"op": "status"}))["sessions"], "session"), [""; 0]);
}

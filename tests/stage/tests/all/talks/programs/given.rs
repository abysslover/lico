//! What a program is given: the desktop of the person only for the person's own sessions, a home of its own for each account, a folder of its own for each session, and a key only through the one
//! who keeps it.

use lico_stage::accounts::{self, account, that_hold};
use lico_stage::{argv, calls, claude_args, host, new_session, proc, texts_of, wait_for, wait_until, Folder, Keyring, Keys, Programs, Start};
use serde_json::json;
use std::collections::BTreeSet;

use crate::talks::common::{after, host_of, path, tells, text};

#[test]
fn a_session_of_the_persons_own_home_has_the_three_names_of_the_desktop_and_one_of_an_account_has_none() {
    for (kind, home) in [("claude", "CLAUDE_CONFIG_DIR"), ("codex", "CODEX_HOME")] {
        let folder = Folder::new();
        // made up, and nothing listens behind them: only what the program is given is asked
        let run_dir = folder.join("run");
        let names = [
            ("XDG_RUNTIME_DIR", path(&run_dir).to_string()),
            ("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/bus", run_dir.display())),
            ("SSH_AUTH_SOCK", path(&folder.join("agent.sock")).to_string()),
        ];
        let mut start = Start::default().args(Programs::new().with(&folder, kind, &[]).args(&folder));
        for (name, value) in &names {
            start = start.env(name, value);
        }
        let run = host(&folder, start);
        let mut conn = run.conn();
        let (own, _) = new_session(&mut conn, kind, json!({}));
        let given = proc::environ(conn.agent_pid(&own));
        for (name, value) in &names {
            assert_eq!(given.get(*name), Some(value), "{kind}: {name}");
        }
        assert_eq!(given.get("LICO_SESSION"), Some(&own), "{kind}");

        let work = account(&mut conn, kind, "Work");
        let (bound, _) = new_session(&mut conn, kind, json!({"account": work}));
        let given = proc::environ(conn.agent_pid(&bound));
        assert!(names.iter().all(|(name, _)| !given.contains_key(*name)), "{kind}: {given:?}");
        assert_eq!(given.get("LICO_SESSION"), Some(&bound), "{kind}");
        assert!(given[home].contains(path(&folder.join("accounts"))), "{kind}: {}", given[home]);
    }
}

#[test]
fn no_two_sessions_of_claude_share_a_program_or_a_folder_and_only_those_of_one_account_share_a_home() {
    let folder = Folder::new();
    let run = host_of(&folder, "claude");
    let mut conn = run.conn();
    let (work, personal) = (account(&mut conn, "claude", "Work"), account(&mut conn, "claude", "Personal"));
    let mut all = Vec::new();
    for of in [&work, &work, &personal, &personal] {
        let (session, _) = new_session(&mut conn, "claude", json!({"account": of}));
        let pid = conn.agent_pid(&session);
        let at = std::fs::read_link(format!("/proc/{pid}/cwd")).unwrap();
        assert!(at.ends_with(format!("workspaces/{session}")), "{}", at.display());
        let given = proc::environ(pid);
        assert!(given["CLAUDE_CONFIG_DIR"].contains(&format!("/accounts/{of}/")), "{}", given["CLAUDE_CONFIG_DIR"]);
        assert!(given["HOME"].starts_with(path(&accounts::home_of(&folder, of))), "{}", given["HOME"]);
        all.push((of, pid, at, given["CLAUDE_CONFIG_DIR"].clone(), given["HOME"].clone()));
    }
    assert_eq!(all.iter().map(|one| one.1).collect::<BTreeSet<_>>().len(), 4);
    assert_eq!(all.iter().map(|one| &one.2).collect::<BTreeSet<_>>().len(), 4);
    for (n, one) in all.iter().enumerate() {
        for other in &all[n + 1..] {
            assert_eq!(one.0 == other.0, one.3 == other.3, "{one:?} {other:?}");
            assert!(one.0 == other.0 || one.4 != other.4, "{one:?} {other:?}");
        }
    }
    // the owner's rule: permissions are skipped, and the tool that asks the person is always on
    let starts = wait_for(|| Some(argv(&folder, "claude")).filter(|starts| starts.len() >= 4)); // a program writes them after it has started
    assert_eq!(starts.len(), 4);
    for argv in starts {
        assert_eq!((after(&argv, "--permission-mode"), after(&argv, "--permission-prompt-tool")), (Some("bypassPermissions"), Some("stdio")), "{argv:?}");
    }
}

#[test]
fn no_two_sessions_of_codex_share_a_program_or_a_folder_and_each_begins_with_a_sandbox_that_only_reads() {
    let folder = Folder::new();
    let run = host_of(&folder, "codex");
    let mut conn = run.conn();
    let (work, personal) = (account(&mut conn, "codex", "Work"), account(&mut conn, "codex", "Personal"));
    let mut programs = BTreeSet::new();
    for of in [&work, &personal, &work] {
        let (session, _) = new_session(&mut conn, "codex", json!({"account": of}));
        programs.insert(conn.agent_pid(&session));
    }
    let starts = calls(&folder, "codex", "thread/start");
    assert_eq!((starts.len(), programs.len(), starts.iter().map(|p| text(&p["cwd"])).collect::<BTreeSet<_>>().len()), (3, 3, 3), "{starts:?}");
    assert!(starts.iter().all(|p| p["approvalPolicy"] == "never" && p["sandbox"] == "read-only"), "{starts:?}");
}

#[test]
fn the_key_of_an_account_reaches_claude_through_the_one_who_keeps_it_and_stands_nowhere_else() {
    const KEY: &str = "canary-key-claude-account-5d83";
    let (keyring, folder) = (Keyring::new(Keys::Open), Folder::new());
    let mut start = Start::default().args(claude_args(&folder));
    for (name, value) in keyring.env() {
        start = start.env(&name, value);
    }
    let run = host(&folder, start);
    let mut conn = run.conn();
    let of = account(&mut conn, "claude", "Key account");
    accounts::give_key(&mut conn, &keyring, &folder, &of, KEY);
    let unknown = json!({"op": "account.credential", "account": of, "credential_ref": "0".repeat(32)});
    assert_eq!(conn.refused(unknown), "bad_request", "a reference the store does not know");

    let (session, _) = new_session(&mut conn, "claude", json!({"account": of}));
    tells(&mut conn, &session, "keyenv");
    // the first letters of the sha256 of the key
    let record = texts_of(&run.log, &session, "key sha256 4815efbd9bd8");
    assert!(record.contains(&format!("key length {}", KEY.len())), "{record:?}");
    assert!(record.iter().any(|line| line.starts_with("CLAUDE_CONFIG_DIR ") && line.contains(&format!("/accounts/{of}/"))), "{record:?}");

    let pid = conn.agent_pid(&session);
    let read = |what: &str| String::from_utf8_lossy(&std::fs::read(format!("/proc/{pid}/{what}")).unwrap()).replace('\0', " ");
    let (command, given) = (read("cmdline"), proc::environ(pid));
    assert!(!command.contains(KEY) && !read("environ").contains(KEY));
    // it asks a broker of its own for its own key, and has no part of the bus of the keyring
    assert!(command.contains("apiKeyHelper") && command.contains(" broker --name lico-broker-"), "{command}");
    assert!(!given.contains_key("DBUS_SESSION_BUS_ADDRESS") && !given.contains_key("XDG_RUNTIME_DIR"), "{given:?}");
    assert_eq!(that_hold(KEY, &[folder.path(), keyring.root()]), [std::path::PathBuf::new(); 0]);
    wait_until(|| conn.session(&session)["activity"] == "idle");
}

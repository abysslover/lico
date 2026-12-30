//! The tests of the entries an account may read, against a stand-in for the credential command. No test reaches a keyring or a bus of the machine.

use super::*;
use crate::test_shared::{config, shared_with, Scratch};
use std::io::Read;
use lico_os::unix::net::UnixStream;

/// A host with one account, whose credential command says two names, and says its words to a client of the gate. The tag is short: the path of a socket may have 107 bytes.
fn host(tag: &str) -> (Scratch, Arc<Shared>, String) {
    let dir = Scratch::new(tag);
    let mut cfg = config(&dir.0);
    let script = dir.0.join("cred.sh");
    std::fs::write(&script, "case \"$*\" in *\"entries --service bank\") echo '[{\"user\":\"me\",\"changed\":1700000000}]';; *services) echo '[{\"name\":\"atlassian-api\",\"entries\":2},{\"name\":\"bank\",\"entries\":1}]';; *) echo \"$*\" >&0; cat >/dev/null;; esac\n").unwrap();
    (cfg.cred_bin, cfg.cred_args) = ("/bin/sh".into(), vec![script.to_string_lossy().into_owned()]);
    let shared = Arc::new(shared_with(cfg));
    let account = crate::accounts::of(&shared).lock().unwrap().create("claude", "Work").unwrap().id;
    (dir, shared, account)
}

fn ask(shared: &Arc<Shared>, request: Value) -> Result<Value, &'static str> {
    let request = request.as_object().unwrap();
    let op = request["op"].as_str().unwrap();
    if !Keys.valid(op, request) {
        return Err("bad_request");
    }
    let shared: Opaque = shared.clone();
    Keys.call(&shared, op, request).map(Value::Object)
}

fn gate_words(address: &str) -> String {
    let mut client = UnixStream::connect(address.strip_prefix("unix:path=").unwrap()).unwrap();
    client.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    let (mut line, mut byte) = (Vec::new(), [0u8; 1]);
    while client.read(&mut byte).is_ok_and(|n| n == 1) && byte[0] != b'\n' {
        line.push(byte[0]);
    }
    let line = String::from_utf8(line).unwrap();
    line.split_once("gate").unwrap().1.trim().to_string()
}

fn env_of(shared: &Arc<Shared>, account: &str, key: &str) -> Option<String> {
    given(shared, account).into_iter().find(|(k, _)| *k == key).map(|(_, v)| v)
}

#[test]
fn a_session_is_given_a_door_only_when_its_account_may_read_something_and_a_change_acts_at_once() {
    let (_dir, shared, account) = host("k");
    assert!(given(&shared, &account).is_empty());
    let list = ask(&shared, json!({"op": "account.keys", "account": account})).unwrap();
    assert_eq!((list["keyring"].as_str(), &list["names"][0]), (Some("ready"), &json!({"name": "atlassian-api", "entries": 2, "on": false})));
    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "bank", "on": true})).unwrap();
    let list = ask(&shared, json!({"op": "account.keys", "account": account})).unwrap();
    assert_eq!(list["names"], json!([{"name": "bank", "entries": 1, "on": true}, {"name": "atlassian-api", "entries": 2, "on": false}]), "what is allowed comes first");
    let address = env_of(&shared, &account, "DBUS_SESSION_BUS_ADDRESS").unwrap();
    assert_eq!(env_of(&shared, &account, "GH_CONFIG_DIR"), None, "non-gh service never grants GH_CONFIG_DIR");
    assert_eq!(env_of(&shared, &account, "DBUS_SESSION_BUS_ADDRESS").as_deref(), Some(address.as_str()), "one door for all its sessions");
    assert_eq!(gate_words(&address), "--service bank");
    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "atlassian-api", "on": true})).unwrap();
    assert_eq!(gate_words(&address), "--service atlassian-api --service bank", "the same address, the names of now");
    for name in ["atlassian-api", "bank"] {
        ask(&shared, json!({"op": "account.keys.set", "account": account, "name": name, "on": false})).unwrap();
    }
    assert_eq!(gate_words(&address), "", "a session that has the address finds nothing any more");
    assert!(given(&shared, &account).is_empty());
}

#[test]
fn the_names_are_kept_with_the_account_and_end_with_it() {
    let (_dir, shared, account) = host("kk");
    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "bank", "on": true})).unwrap();
    let again = crate::accounts::Accounts::load(&shared.cfg.accounts_dir).unwrap();
    assert_eq!(again.get(&account).unwrap().services, ["bank"]);
    let address = env_of(&shared, &account, "DBUS_SESSION_BUS_ADDRESS").unwrap();
    crate::admin::account_remove(&shared, &account, "end").unwrap();
    assert!(UnixStream::connect(address.strip_prefix("unix:path=").unwrap()).is_err(), "the door closed with the account");
    assert_eq!(ask(&shared, json!({"op": "account.keys", "account": account})), Err("unknown_account"));
}

#[test]
fn the_entries_of_a_service_are_told_with_their_user_and_time_and_need_no_leave_of_the_account() {
    let (_dir, shared, account) = host("ke");
    let told = ask(&shared, json!({"op": "account.keys.entries", "account": account, "name": "bank"})).unwrap();
    assert_eq!((told["keyring"].as_str(), &told["entries"]), (Some("ready"), &json!([{"user": "me", "changed": 1_700_000_000}])));
    for bad in [json!({"op": "account.keys.entries", "account": account}), json!({"op": "account.keys.entries", "account": account, "name": "bank", "on": true})] {
        assert_eq!(ask(&shared, bad.clone()), Err("bad_request"), "{bad}");
    }
}

#[test]
fn a_record_that_was_written_by_hand_brings_no_name_that_is_none() {
    let (_dir, shared, account) = host("keys_hand");
    let file = shared.cfg.accounts_dir.join("accounts.json");
    let mut record: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    record["accounts"][0]["services"] = json!(["ok", "", "a\nb", 5, " x"]);
    std::fs::write(&file, record.to_string()).unwrap();
    assert_eq!(crate::accounts::Accounts::load(&shared.cfg.accounts_dir).unwrap().get(&account).unwrap().services, ["ok"]);
}

#[test]
fn each_operation_is_one_the_host_takes_and_of_the_socket_alone() {
    for op in NAMES {
        assert!(crate::core::OPS.contains(&op), "{op} is in the host's list of operations");
        assert!(crate::admin::SOCKET_ONLY_OPS.contains(&op), "{op} is refused over POST /v1");
    }
}

#[test]
fn a_request_that_is_not_whole_and_an_account_of_another_computer_are_refused() {
    let (_dir, shared, account) = host("keys_refused");
    for bad in [
        json!({"op": "account.keys"}),
        json!({"op": "account.keys", "account": account, "name": "x"}),
        json!({"op": "account.keys.set", "account": account, "name": "x"}),
        json!({"op": "account.keys.set", "account": account, "name": "a\nb", "on": true}),
        json!({"op": "account.keys.set", "account": account, "name": "x", "on": "yes"}),
    ] {
        assert_eq!(ask(&shared, bad.clone()), Err("bad_request"), "{bad}");
    }
    let far = crate::accounts::of(&shared).lock().unwrap().create_with("codex", "Cluster", Some("gpu-box")).unwrap().id;
    assert_eq!(ask(&shared, json!({"op": "account.keys", "account": far})), Err("option_unavailable"));
}

#[test]
fn gh_config_is_synthesized_read_only_without_tokens_and_only_for_allowed_hosts() {
    let dir = Scratch::new("gh_syn");
    let owner_hosts = dir.0.join("owner_hosts.yml");
    let owner_content = concat!(
        "github.com:\n",
        "    git_protocol: https\n",
        "    oauth_token: gho_NEVER_COPY_HOST_LEVEL\n",
        "    users:\n",
        "        alice:\n",
        "            oauth_token: gho_NEVER_COPY_USER_LEVEL\n",
        "        bob:\n",
        "    user: alice\n",
        "ghe.corp.invalid:\n",
        "    git_protocol: ssh\n",
        "    users:\n",
        "        corp:\n",
        "    user: corp\n",
    );
    std::fs::write(&owner_hosts, owner_content).unwrap();
    let account_dir = dir.0.join("a1");
    std::fs::create_dir_all(&account_dir).unwrap();

    // Not allowed -> no GH_CONFIG_DIR
    let (none, hosts) = sync_gh_dir_from(&account_dir, &["bank".into()], Some(&owner_hosts));
    assert_eq!((none, hosts), (None, Vec::<String>::new()));
    assert!(!account_dir.join("gh").exists());

    // Allowed gh:github.com -> isolated read-only hosts.yml with no token and no other host
    let (gh_dir, hosts) = sync_gh_dir_from(&account_dir, &["gh:github.com".into()], Some(&owner_hosts));
    let gh_dir = gh_dir.expect("gh dir synthesized");
    assert_eq!(gh_dir, account_dir.join("gh"));
    assert_eq!(hosts, ["github.com"]);
    assert_eq!(crate::handoff::mode_of(&gh_dir), 0o700);
    assert_eq!(crate::handoff::mode_of(&gh_dir.join("hosts.yml")), 0o400);
    assert_eq!(crate::handoff::mode_of(&gh_dir.join("config.yml")), 0o400);
    let written = std::fs::read_to_string(gh_dir.join("hosts.yml")).unwrap();
    assert!(written.contains("github.com:") && written.contains("git_protocol: https") && written.contains("user: alice") && written.contains("bob:"), "{written}");
    assert!(!written.contains("oauth_token") && !written.contains("gho_") && !written.contains("NEVER_COPY"), "tokens must never be copied: {written}");
    assert!(!written.contains("ghe.corp.invalid"), "disallowed hosts must not leak: {written}");

    // Revoking removes synthesized config and leaves owner's hosts.yml untouched
    let (revoked, hosts) = sync_gh_dir_from(&account_dir, &[], Some(&owner_hosts));
    assert_eq!((revoked, hosts), (None, Vec::<String>::new()));
    assert!(!gh_dir.join("hosts.yml").exists());
    assert_eq!(std::fs::read_to_string(&owner_hosts).unwrap(), owner_content, "owner hosts.yml untouched");
}

#[test]
fn gitconfig_syncs_only_user_identity_and_opt_in_gh_helper_without_clobbering_local_or_custom() {
    let dir = Scratch::new("git_syn");
    let owner_cfg = dir.0.join("owner.gitconfig");
    std::fs::write(
        &owner_cfg,
        concat!(
            "[user]\n",
            "\tname = \"Jane \\\"JD\\\" Doe\" # comment\n",
            "\temail = jane@example.invalid\n",
            "\tsigningkey = SECRETKEY123\n",
            "[credential]\n",
            "\thelper = store --file=/secret/creds\n",
            "[url \"https://token@github.com/\"]\n",
            "\tinsteadOf = https://github.com/\n",
            "[include]\n",
            "\tpath = /secret/extra.gitconfig\n",
        ),
    )
    .unwrap();
    let home = dir.0.join("home");
    std::fs::create_dir_all(&home).unwrap();

    // Without gh allowed: only [user] name and email
    sync_gitconfig_from(&home, std::slice::from_ref(&owner_cfg), &[]);
    let first = std::fs::read_to_string(home.join(".gitconfig")).unwrap();
    assert_eq!(crate::handoff::mode_of(&home.join(".gitconfig")), 0o600);
    assert!(first.starts_with(MANAGED_GITCONFIG) && first.contains("jane@example.invalid"), "{first}");
    assert!(!first.contains("SECRETKEY123") && !first.contains("store") && !first.contains("insteadOf") && !first.contains("include"), "no host credentials or helpers leak: {first}");

    // Verify real git resolves global identity and repo-local config still overrides it
    let repo = dir.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
    };
    assert!(git(&["init"]).status.success());
    assert_eq!(String::from_utf8_lossy(&git(&["config", "user.name"]).stdout).trim(), "Jane \"JD\" Doe");
    assert_eq!(String::from_utf8_lossy(&git(&["config", "user.email"]).stdout).trim(), "jane@example.invalid");
    assert!(git(&["config", "user.name", "Local Repo"]).status.success());
    assert!(git(&["config", "user.email", "local@example.invalid"]).status.success());
    assert_eq!(String::from_utf8_lossy(&git(&["config", "user.name"]).stdout).trim(), "Local Repo", "repo-local identity must win");
    assert_eq!(String::from_utf8_lossy(&git(&["config", "user.email"]).stdout).trim(), "local@example.invalid", "repo-local identity must win");

    // With gh:github.com allowed: credential helper scoped strictly to https://github.com
    sync_gitconfig_from(&home, std::slice::from_ref(&owner_cfg), &["github.com".into()]);
    let with_gh = std::fs::read_to_string(home.join(".gitconfig")).unwrap();
    assert!(with_gh.contains("[credential \"https://github.com\"]") && with_gh.contains("!gh auth git-credential"), "{with_gh}");

    // Revoking gh removes the credential helper while preserving [user]
    sync_gitconfig_from(&home, std::slice::from_ref(&owner_cfg), &[]);
    let after = std::fs::read_to_string(home.join(".gitconfig")).unwrap();
    assert!(!after.contains("credential") && after.contains("jane@example.invalid"), "{after}");

    // Custom non-managed .gitconfig written by the owner is never overwritten
    std::fs::write(home.join(".gitconfig"), "[user]\n\tname = Custom\n").unwrap();
    sync_gitconfig_from(&home, std::slice::from_ref(&owner_cfg), &["github.com".into()]);
    assert_eq!(std::fs::read_to_string(home.join(".gitconfig")).unwrap(), "[user]\n\tname = Custom\n");
}

#[test]
fn account_removal_cleans_up_read_only_gh_config_without_error() {
    let (dir, shared, account) = host("gh_rm");
    let owner_hosts = dir.0.join("owner_hosts.yml");
    std::fs::write(&owner_hosts, "github.com:\n    git_protocol: https\n    users:\n        demo:\n    user: demo\n").unwrap();
    let folder = crate::accounts::of(&shared).lock().unwrap().folder(&account);
    let (gh_dir, _) = sync_gh_dir_from(&folder, &["gh:github.com".into()], Some(&owner_hosts));
    let gh_dir = gh_dir.unwrap();
    assert_eq!(crate::handoff::mode_of(&gh_dir.join("hosts.yml")), 0o400);
    crate::admin::account_remove(&shared, &account, "end").unwrap();
    assert!(!folder.exists(), "account folder with read-only gh config removed cleanly");
}

#[test]
fn gh_host_of_service_and_expand_door_services_pair_refreshable_entries() {
    assert_eq!(gh_host_of_service("gh:github.com").as_deref(), Some("github.com"));
    assert_eq!(gh_host_of_service("gh:_refreshable:github.com").as_deref(), Some("github.com"));
    assert_eq!(gh_host_of_service("gh:GitHub.COM").as_deref(), Some("github.com"));
    assert_eq!(gh_host_of_service("gh:_refreshable:GitHub.COM").as_deref(), Some("github.com"));
    assert_eq!(gh_host_of_service("gh:_refreshable:"), None);
    assert_eq!(gh_host_of_service("gh:_unknown:github.com"), None);
    assert_eq!(gh_host_of_service("other"), None);

    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(expand_door_services(&s(&["gh:github.com"])), s(&["gh:github.com", "gh:_refreshable:github.com"]));
    assert_eq!(expand_door_services(&s(&["gh:_refreshable:github.com"])), s(&["gh:_refreshable:github.com", "gh:github.com"]));
    assert_eq!(expand_door_services(&s(&["bank", "atlassian-api"])), s(&["bank", "atlassian-api"]));
    assert_eq!(
        expand_door_services(&s(&["gh:github.com", "bank", "gh:github.com", "gh:_refreshable:github.com"])),
        s(&["gh:github.com", "bank", "gh:_refreshable:github.com"])
    );

    let cap = lico_creds::gate::MAX_NAMES;
    let mut full: Vec<String> = (0..cap).map(|i| format!("svc-{i}")).collect();
    full[0] = "gh:github.com".into();
    let expanded = expand_door_services(&full);
    assert_eq!(expanded.len(), cap);
    assert!(!expanded.contains(&"gh:_refreshable:github.com".to_string()));
}

#[test]
fn sync_gh_dir_and_door_accept_refreshable_gh_service() {
    let (dir, shared, account) = host("gh_ref");
    let owner_hosts = dir.0.join("owner_hosts.yml");
    std::fs::write(&owner_hosts, "github.com:\n    git_protocol: https\n    users:\n        demo:\n    user: demo\n").unwrap();
    let account_dir = dir.0.join("a_ref");
    std::fs::create_dir_all(&account_dir).unwrap();
    let (gh_dir, hosts) = sync_gh_dir_from(&account_dir, &["gh:_refreshable:github.com".into()], Some(&owner_hosts));
    assert!(gh_dir.is_some());
    assert_eq!(hosts, ["github.com"]);

    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "gh:github.com", "on": true})).unwrap();
    let address = env_of(&shared, &account, "DBUS_SESSION_BUS_ADDRESS").unwrap();
    assert_eq!(gate_words(&address), "--service gh:github.com --service gh:_refreshable:github.com");
}

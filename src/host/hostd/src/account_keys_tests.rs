//! The tests of the entries an account may read, against a stand-in for the credential command. No test reaches a keyring or a bus of the machine.

use super::*;
use crate::test_shared::{config, shared_with, Scratch};
use std::io::Read;
use std::os::unix::net::UnixStream;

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

#[test]
fn a_session_is_given_a_door_only_when_its_account_may_read_something_and_a_change_acts_at_once() {
    let (_dir, shared, account) = host("k");
    assert_eq!(given(&shared, &account), None);
    let list = ask(&shared, json!({"op": "account.keys", "account": account})).unwrap();
    assert_eq!((list["keyring"].as_str(), &list["names"][0]), (Some("ready"), &json!({"name": "atlassian-api", "entries": 2, "on": false})));
    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "bank", "on": true})).unwrap();
    let list = ask(&shared, json!({"op": "account.keys", "account": account})).unwrap();
    assert_eq!(list["names"], json!([{"name": "bank", "entries": 1, "on": true}, {"name": "atlassian-api", "entries": 2, "on": false}]), "what is allowed comes first");
    let (name, address) = given(&shared, &account).unwrap();
    assert_eq!(name, "DBUS_SESSION_BUS_ADDRESS");
    assert_eq!(given(&shared, &account).unwrap().1, address, "one door for all its sessions");
    assert_eq!(gate_words(&address), "--service bank");
    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "atlassian-api", "on": true})).unwrap();
    assert_eq!(gate_words(&address), "--service atlassian-api --service bank", "the same address, the names of now");
    for name in ["atlassian-api", "bank"] {
        ask(&shared, json!({"op": "account.keys.set", "account": account, "name": name, "on": false})).unwrap();
    }
    assert_eq!(gate_words(&address), "", "a session that has the address finds nothing any more");
    assert_eq!(given(&shared, &account), None);
}

#[test]
fn the_names_are_kept_with_the_account_and_end_with_it() {
    let (_dir, shared, account) = host("kk");
    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "bank", "on": true})).unwrap();
    let again = crate::accounts::Accounts::load(&shared.cfg.accounts_dir).unwrap();
    assert_eq!(again.get(&account).unwrap().services, ["bank"]);
    let address = given(&shared, &account).unwrap().1;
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

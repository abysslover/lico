//! The keys of accounts are in the keyring of the desktop and nowhere else, and without an open keyring nothing is kept at all.

use lico_stage::accounts::{cred, cred_in, that_hold};
use lico_stage::{Folder, Keyring, Keys};
use serde_json::Value;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const CANARY: &str = "canary-key-7f3e9a41c0d25b86";
const NOWHERE: [PathBuf; 0] = [];

#[test]
fn a_key_stays_in_the_keyring_and_no_output_file_argument_or_environment_holds_it() {
    let (folder, keyring) = (Folder::new(), Keyring::new(Keys::Open));
    let data = folder.path();
    let run = |args: &[&str], given: Option<&str>| {
        let done = cred(&keyring, data, args, given);
        let said = [done.stdout, done.stderr].map(|said| String::from_utf8(said).unwrap());
        (done.status.code().unwrap(), said)
    };
    let typed = format!("{CANARY}\n");
    let (code, added) = run(&["add", "--provider", "claude", "--account", "a-7c1e", "--kind", "api_key", "--label", "key ending c0d2"], Some(&typed));
    assert_eq!(code, 0, "{added:?}");
    let reference = serde_json::from_str::<Value>(&added[0]).unwrap()["ref"].as_str().unwrap().to_string();
    // a key is never an argument: every program of this computer can read those
    let (code, refused) = run(&["add", "--provider", "claude", "--account", "a-1", "--kind", "api_key", "--label", "x", "--secret", CANARY], None);
    assert_eq!(code, 2, "{refused:?}");
    let (code, got) = run(&["helper", "--ref", &reference], None);
    assert!(code == 0 && got[0].trim() == CANARY, "it is given to the one who asks for it by its reference");
    assert_eq!(keyring.items(), 1);
    let (_, listed) = run(&["list"], None);
    for said in added.iter().chain(&refused).chain(&listed) {
        assert!(!said.contains(CANARY));
    }

    let file = data.join("credentials.json");
    let kept: Vec<Value> = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(kept.len(), 1);
    let mut names: Vec<_> = kept[0].as_object().unwrap().keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(names, ["account", "created", "kind", "masked_label", "provider", "ref"]);
    assert!(kept[0]["ref"] == reference.as_str() && kept[0]["masked_label"] == "key ending c0d2" && kept[0]["ref"] != kept[0]["account"], "{kept:?}");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(that_hold(CANARY, &[data, keyring.root()]), NOWHERE);
    for pid in keyring.pids() {
        for part in ["cmdline", "environ"] {
            let read = std::fs::read(format!("/proc/{pid}/{part}")).unwrap();
            assert!(!String::from_utf8_lossy(&read).contains(CANARY), "{pid} {part}");
        }
    }

    assert_eq!(run(&["remove", "--ref", &reference], None).0, 0);
    assert_eq!(run(&["helper", "--ref", &reference], None).0, 4);
    assert_eq!(keyring.items(), 0, "it is gone from the keyring too");
    assert_eq!(serde_json::from_slice::<Vec<Value>>(&std::fs::read(&file).unwrap()).unwrap(), [Value::Null; 0]);
}

/// Without a keyring to put it in, a key is refused with what to do about it, and it is written nowhere.
#[track_caller]
fn refused(env: &[(String, OsString)], root: &Path, data: &Path, word: &str) {
    let said = cred_in(env, data, &["status"], None);
    let state: Value = serde_json::from_slice(&said.stdout).unwrap();
    assert!(said.status.code() == Some(3) && state["keyring"] != "ready" && state["action"].as_str().unwrap().contains(word), "{word}: {state}");
    let added = cred_in(env, data, &["add", "--provider", "claude", "--account", "a-1", "--kind", "api_key", "--label", "key ending"], Some(&format!("{CANARY}\n")));
    assert!(added.status.code() == Some(3) && added.stdout.is_empty() && String::from_utf8_lossy(&added.stderr).contains(word), "{word}: {added:?}");
    assert!(!data.join("credentials.json").exists());
    assert_eq!(that_hold(CANARY, &[data, root]), NOWHERE);
}

#[test]
fn without_an_open_keyring_a_key_is_refused_with_what_to_do_and_is_written_nowhere() {
    let folder = Folder::new();
    let data = folder.path();
    let none = Keyring::new(Keys::None);
    let no_bus: Vec<_> = none.env().into_iter().filter(|(name, _)| name != "DBUS_SESSION_BUS_ADDRESS").collect();
    refused(&no_bus, none.root(), data, "session bus");
    refused(&none.env(), none.root(), data, "Secret Service");
    let empty = Keyring::new(Keys::Empty);
    refused(&empty.env(), empty.root(), data, "no default keyring");
    let locked = Keyring::new(Keys::Open);
    locked.lock();
    refused(&locked.env(), locked.root(), data, "is locked");
}

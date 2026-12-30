//! Unit tests for `account_keys_verify` and plaintext-disallowed guards (`M33-P79`).

use super::*;
use crate::account_keys::{ensure_doors_all, given, sync_gh_all, Keys};
use crate::core::Shared;
use crate::test_shared::{config, shared_with, Scratch};
use lico_driver::{Opaque, Ops};
use lico_os::unix::net::UnixStream;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct EnvRestore(Vec<(&'static str, Option<std::ffi::OsString>)>);

impl EnvRestore {
    fn set(pairs: &[(&'static str, Option<&Path>)]) -> Self {
        let mut prev = Vec::new();
        for &(k, v) in pairs {
            prev.push((k, std::env::var_os(k)));
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
        Self(prev)
    }
}

impl Drop for EnvRestore {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..) {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }
}

fn setup(tag: &str, cred_script: &str) -> (Scratch, Arc<Shared>, String) {
    let dir = Scratch::new(tag);
    let mut cfg = config(&dir.0);
    let script = dir.0.join("cred.sh");
    std::fs::write(&script, cred_script).unwrap();
    (cfg.cred_bin, cfg.cred_args) = ("/bin/sh".into(), vec![script.to_string_lossy().into_owned()]);
    let shared = Arc::new(shared_with(cfg));
    let account = crate::accounts::of(&shared).lock().unwrap().create("claude", "Work").unwrap().id;
    (dir, shared, account)
}

fn ask(shared: &Arc<Shared>, req: Value) -> Result<Value, &'static str> {
    let map = req.as_object().unwrap();
    let op = map["op"].as_str().unwrap();
    if !Keys.valid(op, map) {
        return Err("bad_request");
    }
    let opq: Opaque = shared.clone();
    Keys.call(&opq, op, map).map(Value::Object)
}

fn write_exec(path: &Path, body: &str) {
    lico_testkit::stand_in(path, body);
}

#[test]
fn handover_stop_and_ensure_doors_all_reopens_deleted_keys_sock() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, shared, account) = setup(
        "kv_ho",
        "case \"$*\" in *\"entries --service gh:github.com\") echo '[{\"user\":\"abysslover\",\"changed\":1}]';; *services) echo '[{\"name\":\"gh:github.com\",\"entries\":1}]';; *) cat >/dev/null;; esac\n",
    );
    let gh_cfg = dir.0.join("owner_gh");
    std::fs::create_dir_all(&gh_cfg).unwrap();
    std::fs::write(gh_cfg.join("hosts.yml"), "github.com:\n    user: abysslover\n    git_protocol: https\n").unwrap();
    let _env = EnvRestore::set(&[("GH_CONFIG_DIR", Some(&gh_cfg))]);

    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "gh:github.com", "on": true})).unwrap();
    let addr = given(&shared, &account)
        .into_iter()
        .find(|(k, _)| *k == "DBUS_SESSION_BUS_ADDRESS")
        .unwrap()
        .1;
    let sock = PathBuf::from(addr.strip_prefix("unix:path=").unwrap());
    assert!(UnixStream::connect(&sock).is_ok());

    // Simulate live hostd handover (`Keys::stop` unlinks keys.sock).
    Keys.stop();
    assert!(!sock.exists(), "stop must unlink keys.sock");

    ensure_doors_all(&shared);
    assert!(sock.exists(), "ensure_doors_all must reopen keys.sock");
    assert!(UnixStream::connect(&sock).is_ok(), "reopened socket must accept connections");

    // Simulate external socket deletion while doors map still holds entry.
    std::fs::remove_file(&sock).unwrap();
    assert!(!given(&shared, &account).is_empty());
    assert!(sock.exists(), "given must reopen vanished socket");

    // Live hosts.yml update resyncs token-free copy across all allowed accounts.
    let fake_tok = concat!("gh", "o_must_never_be_copied");
    std::fs::write(
        gh_cfg.join("hosts.yml"),
        format!("github.com:\n    oauth_token: {fake_tok}\n    user: newuser\n    git_protocol: ssh\n"),
    )
    .unwrap();
    sync_gh_all(&shared);
    let synced = std::fs::read_to_string(sock.parent().unwrap().join("gh/hosts.yml")).unwrap();
    assert!(synced.contains("newuser") && synced.contains("ssh"));
    assert!(!synced.contains(fake_tok) && !synced.contains("oauth_token"));
}

#[test]
fn verify_reports_valid_401_duplicates_plaintext_disallowed_and_no_secret_leak() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, shared, account) = setup(
        "kv_vr",
        "case \"$*\" in *\"entries --service gh:github.com\") echo '[{\"user\":\"\",\"changed\":1},{\"user\":\"abysslover\",\"changed\":2}]';; *services) echo '[{\"name\":\"gh:github.com\",\"entries\":2}]';; *) cat >/dev/null;; esac\n",
    );
    let gh_cfg = dir.0.join("owner_gh");
    let gitcfg = dir.0.join("owner_gitconfig");
    let gh_bin = dir.0.join("fake_gh.sh");
    std::fs::create_dir_all(&gh_cfg).unwrap();
    std::fs::write(gh_cfg.join("hosts.yml"), "github.com:\n    user: abysslover\n    git_protocol: https\n").unwrap();
    std::fs::write(&gitcfg, "[credential]\n\thelper = store\n").unwrap();
    let fake_tok = concat!("gh", "p_secret999");
    write_exec(
        &gh_bin,
        &format!("#!/bin/sh\necho \"github.com\"\necho \"  Logged in to github.com account abysslover (keyring)\"\necho \"  token: {fake_tok}\"\nexit 0\n"),
    );
    let _env = EnvRestore::set(&[
        ("GH_CONFIG_DIR", Some(&gh_cfg)),
        ("GIT_CONFIG_GLOBAL", Some(&gitcfg)),
        ("LICO_GH_BIN", Some(&gh_bin)),
    ]);

    // Before allowing: not_allowed.
    let na = ask(&shared, json!({"op": "account.keys.verify", "account": account, "host": "github.com"})).unwrap();
    assert_eq!(na["state"], "not_allowed");
    assert_eq!(na["host_auth"]["git_credential_helper"], "store");
    assert_eq!(na["duplicate_entries"], true);

    // Allow and verify valid (zero secret leak + duplicate warning).
    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "gh:github.com", "on": true})).unwrap();
    let ok = ask(&shared, json!({"op": "account.keys.verify", "account": account, "host": "github.com"})).unwrap();
    assert_eq!(ok["valid"], true);
    assert_eq!(ok["state"], "valid");
    assert_eq!(ok["user"], "abysslover");
    assert!(!ok.to_string().contains(fake_tok), "verify reply must never leak tokens");
    assert!(ok["detail"].as_str().unwrap().contains("Multiple keyring entries"));

    // 401 response maps cleanly to invalid_401.
    write_exec(
        &gh_bin,
        "#!/bin/sh\necho \"X Failed to log in to github.com account abysslover (default)\" >&2\necho \"HTTP 401: Bad credentials\" >&2\nexit 1\n",
    );
    let bad = ask(&shared, json!({"op": "account.keys.verify", "account": account, "host": "github.com"})).unwrap();
    assert_eq!(bad["valid"], false);
    assert_eq!(bad["state"], "invalid_401");
}

#[test]
fn plaintext_only_gh_host_is_refused_in_set_and_verify() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, shared, account) = setup(
        "kv_pt",
        "case \"$*\" in *\"entries --service\"*) echo '[]';; *services) echo '[]';; *) cat >/dev/null;; esac\n",
    );
    let gh_cfg = dir.0.join("owner_gh");
    std::fs::create_dir_all(&gh_cfg).unwrap();
    let fake_tok = concat!("gh", "o_plaintext123");
    std::fs::write(
        gh_cfg.join("hosts.yml"),
        format!("github.com:\n    oauth_token: {fake_tok}\n    user: abysslover\n"),
    )
    .unwrap();
    let _env = EnvRestore::set(&[("GH_CONFIG_DIR", Some(&gh_cfg))]);

    assert_eq!(
        ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "gh:github.com", "on": true})),
        Err("plaintext_disallowed")
    );
    let ver = ask(&shared, json!({"op": "account.keys.verify", "account": account, "host": "github.com"})).unwrap();
    assert_eq!(ver["valid"], false);
    assert_eq!(ver["state"], "plaintext_disallowed");
    assert_eq!(ver["host_auth"]["gh_plaintext_token"], true);
    assert!(!ver.to_string().contains(fake_tok));
}

#[test]
fn git_credential_helper_detection_handles_gh_store_other_none() {
    let dir = Scratch::new("kv_gc");
    let cfg = dir.0.join("gitconfig");
    std::fs::write(&cfg, "[credential \"https://github.com\"]\n\thelper =\n\thelper = !gh auth git-credential\n").unwrap();
    assert_eq!(detect_git_credential_helper(&[cfg.clone()], "github.com"), "gh");
    std::fs::write(&cfg, "[credential]\n\thelper = store\n").unwrap();
    assert_eq!(detect_git_credential_helper(&[cfg.clone()], "github.com"), "store");
    std::fs::write(&cfg, "[credential]\n\thelper = cache\n").unwrap();
    assert_eq!(detect_git_credential_helper(&[cfg.clone()], "github.com"), "other");
    std::fs::write(&cfg, "[user]\n\tname = dev\n").unwrap();
    assert_eq!(detect_git_credential_helper(&[cfg], "github.com"), "none");
}

#[test]
fn verify_and_set_succeed_when_only_refreshable_gh_entry_exists_in_keyring() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, shared, account) = setup(
        "kv_rf",
        "case \"$*\" in *\"entries --service gh:_refreshable:github.com\") echo '[{\"user\":\"abysslover\",\"changed\":3}]';; *\"entries --service gh:github.com\") echo '[]';; *services) echo '[{\"name\":\"gh:_refreshable:github.com\",\"entries\":1}]';; *) cat >/dev/null;; esac\n",
    );
    let gh_cfg = dir.0.join("owner_gh");
    let gh_bin = dir.0.join("fake_gh.sh");
    std::fs::create_dir_all(&gh_cfg).unwrap();
    let fake_tok = concat!("gh", "o_should_ignore_when_keyring_exists");
    std::fs::write(
        gh_cfg.join("hosts.yml"),
        format!("github.com:\n    oauth_token: {fake_tok}\n    user: abysslover\n    git_protocol: https\n"),
    )
    .unwrap();
    write_exec(
        &gh_bin,
        "#!/bin/sh\necho \"github.com\"\necho \"  Logged in to github.com account abysslover (keyring)\"\nexit 0\n",
    );
    let _env = EnvRestore::set(&[("GH_CONFIG_DIR", Some(&gh_cfg)), ("LICO_GH_BIN", Some(&gh_bin))]);

    ask(&shared, json!({"op": "account.keys.set", "account": account, "name": "gh:github.com", "on": true})).unwrap();
    let ver = ask(&shared, json!({"op": "account.keys.verify", "account": account, "host": "github.com"})).unwrap();
    assert_eq!(ver["valid"], true);
    assert_eq!(ver["state"], "valid");
    assert_eq!(ver["host_auth"]["gh_keyring"], true);
    assert_eq!(ver["duplicate_entries"], false);
    assert!(!ver.to_string().contains(fake_tok));

    let ver_svc = ask(&shared, json!({"op": "account.keys.verify", "account": account, "service": "gh:_refreshable:github.com"})).unwrap();
    assert_eq!(ver_svc["valid"], true);
    assert_eq!(ver_svc["host"], "github.com");

    assert_eq!(
        ask(&shared, json!({"op": "account.keys.verify", "account": account, "service": "gh:_unknown:github.com"})),
        Err("bad_request")
    );
}

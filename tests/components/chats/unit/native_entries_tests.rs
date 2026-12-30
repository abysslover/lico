//! The Native entries (class L0, a private state folder): only homes that are off are listed here, so that no test counts the chats of the real machine's own homes; the
//! count of a home that is on is pinned on a private home by the tests of the Native account (`tests/stage/tests/all/accounts/native.rs`).

use super::*;
use lico_core::core::{Config, Shared};
use lico_host_fs::host_settings::{update_settings, Patch};
use lico_host_guard::handoff::Scratch;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::{Mutex, RwLock};
use std::time::Instant;

pub(crate) fn test_shared(dir: &Path) -> Shared {
    std::fs::create_dir_all(dir.join("log")).unwrap();
    std::fs::create_dir_all(dir.join("accounts")).unwrap();
    Shared {
        cfg: Config {
            login_bin: None, login_args: Vec::new(), login_timeout: 60, log_dir: dir.join("log"), agent: PathBuf::new(),
            retain: 500, window: 20, queue_bytes: 1 << 20, payload: 4096, max_sessions: 8, codex: PathBuf::new(), codex_args: Vec::new(),
            claude: PathBuf::new(), claude_args: Vec::new(), cred_bin: PathBuf::new(), cred_args: Vec::new(), job_bin: PathBuf::new(),
            cred_dir: dir.join("cred"), workspace_root: dir.join("work"), handoff_dir: dir.join("handoff"),
            accounts_dir: dir.join("accounts"), registry_dir: dir.join("registry"), ssh_bin: PathBuf::new(), ssh_config: None, text: true, realistic_text: false,
        },
        sessions: RwLock::new(Vec::new()),
        views: Mutex::new(HashMap::new()),
        started: Instant::now(),
        pending_creates: AtomicUsize::new(0),
        accounts: Default::default(),
        logins: Default::default(),
        clip: Default::default(),
        calls: Default::default(),
        panes: Default::default(),
    }
}

#[test]
fn a_native_home_that_is_off_is_listed_with_its_fixed_id_its_label_and_no_count_of_chats() {
    let scratch = Scratch::new("native_entries_off");
    let shared = test_shared(&scratch.0);
    std::fs::create_dir_all(&shared.cfg.handoff_dir).unwrap();
    update_settings(&shared.cfg.handoff_dir, Patch { native_claude: Some("off"), native_codex: Some("off"), ..Default::default() }).unwrap();
    let listed = entries(&shared);
    assert_eq!(listed.len(), 2);
    for (entry, (id, provider)) in listed.iter().zip([("native-claude", "claude"), ("native-codex", "codex")]) {
        assert_eq!((entry["account"].as_str(), entry["provider"].as_str()), (Some(id), Some(provider)));
        assert_eq!((entry["state"].as_str(), entry["chosen"].as_str()), (Some("off"), Some("off")), "{provider}");
        assert_eq!(entry["chats"], Value::Null, "a home that is off is not counted: {provider}");
        let label = entry["label"].as_str().unwrap();
        assert!(label.starts_with("Native (") && label.ends_with(')'), "{label}");
        assert_eq!(entry.as_object().unwrap().len(), 6, "account, provider, label, state, chosen, chats and nothing else");
    }
}

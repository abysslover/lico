//! Public contract of `lico-chats`: native entries, chat indexing/collection via `AccountsPort`, and record checking.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::Instant;

use lico_chats::chats::{clean_title, latest_chat, norm_path, sentence, session_chats, valid_query, MAX_LIMIT};
use lico_chats::claude_home::home_of;
use lico_chats::native::{id_of, provider_of, State, CLAUDE_ID, CODEX_ID};
use lico_chats::native_entries;
use lico_chats::readback::{history, stamps};
use lico_chats::records::check::{check, render};
use lico_chats::{AccountInfo, AccountsPort};
use lico_core::core::{Config, Shared};
use serde_json::{json, Map};

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "lico-chats-contract-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct StubAccounts {
    list: Vec<AccountInfo>,
}

impl AccountsPort for StubAccounts {
    fn account_exists(&self, _shared: &Shared, id: &str) -> bool {
        self.list.iter().any(|a| a.id == id)
    }

    fn provider_home(&self, _shared: &Shared, id: &str) -> Option<PathBuf> {
        self.list.iter().find(|a| a.id == id).and_then(|a| a.provider_home.clone())
    }

    fn ssh_host(&self, _shared: &Shared, id: &str) -> Option<String> {
        self.list.iter().find(|a| a.id == id).and_then(|a| a.ssh_host.clone())
    }

    fn snapshot(&self, _shared: &Shared) -> Vec<AccountInfo> {
        self.list.clone()
    }
}

fn shared_in(dir: &Path) -> Shared {
    std::fs::create_dir_all(dir.join("log")).unwrap();
    std::fs::create_dir_all(dir.join("accounts")).unwrap();
    std::fs::create_dir_all(dir.join("work")).unwrap();
    std::fs::create_dir_all(dir.join("handoff")).unwrap();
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
fn native_constants_and_path_helpers_match_contract() {
    assert_eq!(id_of("claude"), Some(CLAUDE_ID));
    assert_eq!(id_of("codex"), Some(CODEX_ID));
    assert_eq!(provider_of(CLAUDE_ID), Some("claude"));
    assert_eq!(provider_of(CODEX_ID), Some("codex"));
    assert_eq!(State::Off.word(), "off");
    assert_eq!(norm_path("/a/b/"), "/a/b");
    assert_eq!(norm_path("/"), "/");
    assert_eq!(clean_title("  fix parser ", "claude", "c12345678"), "fix parser");
    assert!(valid_query(&json!("hello")));
    assert_eq!(MAX_LIMIT, 100);
}

#[test]
fn session_chats_and_latest_work_through_accounts_port() {
    let dir = Scratch::new("port");
    let shared = shared_in(&dir.0);
    let claude_home = dir.0.join("acc_claude");
    let proj = claude_home.join("projects/-work-proj");
    let work = dir.0.join("repo");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    let sid = "11111111-2222-3333-4444-555555556666";
    let work_canon = std::fs::canonicalize(&work).unwrap();
    let rec = json!({
        "type": "user",
        "cwd": work_canon.to_string_lossy(),
        "message": {"role": "user", "content": "audit the parser"}
    });
    std::fs::write(proj.join(format!("{sid}.jsonl")), format!("{rec}\n")).unwrap();

    let port = StubAccounts {
        list: vec![AccountInfo {
            id: "a111111".into(),
            provider: "claude".into(),
            label: "Work".into(),
            ssh_host: None,
            provider_home: Some(claude_home.clone()),
        }],
    };
    assert_eq!(home_of(&shared, Some("a111111"), &port), Some(claude_home));
    assert_eq!(home_of(&shared, Some("missing"), &port), None);

    let mut req = Map::new();
    req.insert("cwd".into(), json!(work_canon.to_string_lossy()));
    req.insert("account".into(), json!("a111111"));
    let reply = session_chats(&shared, &req, &port).unwrap();
    assert_eq!(reply["total"], json!(1));
    assert_eq!(reply["items"][0]["provider_session"], json!(sid));
    assert_eq!(reply["items"][0]["title"], json!("audit the parser"));

    let latest = latest_chat(&shared, "claude", Some("a111111"), &work_canon.to_string_lossy(), None, &port).unwrap().unwrap();
    assert_eq!(latest.provider_session, sid);

    let other_hint = json!({"total": 1, "by_account": [{"account": "a111111", "label": "Work", "chats": 1}]});
    assert!(sentence(&other_hint).unwrap().contains("Work: 1"));

    assert_eq!(history(&shared, "missing", 0, 10, &port).err(), Some("unknown_session"));
    assert_eq!(stamps(&shared, "missing", 0, 10, &port).err(), Some("unknown_session"));
    lico_host_fs::host_settings::update_settings(
        &shared.cfg.handoff_dir,
        lico_host_fs::host_settings::Patch {
            native_claude: Some("off"),
            native_codex: Some("off"),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(native_entries::entries(&shared).len(), 2);

    let tally = check("claude", &dir.0.join("empty"));
    assert!(render(&[tally], false).contains("claude: 0 conversations"));
}

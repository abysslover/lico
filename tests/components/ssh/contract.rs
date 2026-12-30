//! Contract tests for `lico-ssh` exercising public APIs across `ssh`, `ssh_remote`, `policy`, and `llm`.

use lico_core::core::{Config, Shared};
use lico_core::kept::Settings;
use lico_ssh::policy::HostPort;
use lico_ssh::{llm, ssh, ssh_remote};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

struct TestPort;

impl HostPort for TestPort {
    fn provider_variable(&self, provider: &str) -> Option<&'static str> {
        match provider {
            "codex" => Some("CODEX_HOME"),
            "claude" => Some("CLAUDE_CONFIG_DIR"),
            "agy" => Some("HOME"),
            _ => None,
        }
    }
    fn valid_model(&self, text: &str) -> bool {
        !text.is_empty() && text.len() <= 60 && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    }
    fn valid_effort(&self, text: &str) -> bool {
        !text.is_empty() && text.len() <= 16 && text.bytes().all(|b| b.is_ascii_lowercase())
    }
    fn max_entries(&self) -> usize {
        10_000
    }
    fn max_preview_bytes(&self) -> usize {
        64 * 1024
    }
    fn is_html_name(&self, name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        lower.ends_with(".html") || lower.ends_with(".htm")
    }
    fn uses_system_opener(&self, name: &str) -> bool {
        name.ends_with(".pdf")
    }
    fn decode_utf8_preview<'a>(&self, raw: &'a [u8], _truncated: bool) -> Option<&'a str> {
        std::str::from_utf8(raw).ok()
    }
    fn sanitize_preview_text(&self, raw: &str) -> String {
        raw.to_string()
    }
}

fn test_shared(dir: &Path) -> Shared {
    std::fs::create_dir_all(dir.join("log")).unwrap();
    let cfg = Config {
        login_bin: None,
        login_args: Vec::new(),
        login_timeout: 5,
        log_dir: dir.join("log"),
        agent: PathBuf::from("/bin/true"),
        retain: 64,
        window: 64,
        queue_bytes: 65536,
        payload: 64,
        max_sessions: 8,
        codex: PathBuf::from("/bin/true"),
        codex_args: Vec::new(),
        claude: PathBuf::from("/bin/true"),
        claude_args: Vec::new(),
        cred_bin: PathBuf::from("/bin/true"),
        cred_args: Vec::new(),
        cred_dir: dir.join("cred"),
        job_bin: PathBuf::from("/bin/true"),
        workspace_root: dir.join("work"),
        handoff_dir: dir.join("handoff"),
        accounts_dir: dir.join("accounts"),
        registry_dir: dir.join("registry"),
        ssh_bin: PathBuf::from("/usr/bin/ssh"),
        ssh_config: None,
        text: false,
        realistic_text: false,
    };
    Shared {
        cfg,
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
fn ssh_validation_and_remote_commands_respect_host_port_and_batch_mode() {
    let dir = std::env::temp_dir().join(format!("lico_ssh_contract_{}", lico_util::random::random_hex(6)));
    let shared = test_shared(&dir);
    assert!(ssh::valid_ssh_host("gpu-node-01"));
    assert!(!ssh::valid_ssh_host("-oProxyCommand=id"));

    let port = TestPort;
    assert_eq!(
        ssh_remote::prepare_remote(&shared, "gpu-node-01", "synthetic", Settings { model: Some("bad".into()), ..Settings::default() }, &port),
        Err("option_unavailable")
    );
    let cmd = ssh_remote::remote_login_command(&shared, "gpu-node-01", "acct_1", "claude", &["login"], &port).unwrap();
    let args: Vec<String> = cmd.get_args().map(|s| s.to_string_lossy().into_owned()).collect();
    assert!(args.windows(2).any(|w| w == ["--", "gpu-node-01"]), "{args:?}");
    assert!(args.contains(&"BatchMode=yes".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn llm_run_against_empty_proc_root_returns_structured_report() {
    let dir = std::env::temp_dir().join(format!("lico_llm_contract_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let out = llm::run(&dir, false, Duration::from_secs(1));
    assert_eq!(out["supported"], false);
    assert_eq!(out["reason"], "proc_unreadable");
    assert!(out["endpoints"].is_array());
    let _ = std::fs::remove_dir_all(&dir);
}

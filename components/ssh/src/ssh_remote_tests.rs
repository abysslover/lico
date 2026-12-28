use super::*;

#[test]
fn shell_quote_and_remote_validators_reject_unsafe_inputs() {
    assert_eq!(shell_quote("simple"), "'simple'");
    assert_eq!(shell_quote("a b'c"), "'a b'\\''c'");
    assert!(valid_account_id("a012345abcdef"));
    assert!(!valid_account_id(""));
    assert!(!valid_account_id("../bad"));
    assert!(!valid_account_id("a;rm"));
    assert_eq!(map_remote_err("folder_protected\n", "folder_unreadable"), "folder_protected");
    assert_eq!(map_remote_err("unexpected", "file_unreadable"), "file_unreadable");
}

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
        text.len() <= 60 && text.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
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

pub(crate) fn test_shared(dir: &Path, ssh_bin: std::path::PathBuf) -> Arc<Shared> {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicUsize;
    use std::sync::RwLock;
    std::fs::create_dir_all(dir.join("log")).unwrap();
    let cfg = lico_core::core::Config {
        login_bin: None,
        login_args: Vec::new(),
        login_timeout: 60,
        log_dir: dir.join("log"),
        agent: PathBuf::new(),
        retain: 500,
        window: 20,
        queue_bytes: 1 << 20,
        payload: 4096,
        max_sessions: 8,
        codex: PathBuf::new(),
        codex_args: Vec::new(),
        claude: PathBuf::new(),
        claude_args: Vec::new(),
        cred_bin: PathBuf::new(),
        cred_args: Vec::new(),
        job_bin: PathBuf::new(),
        cred_dir: dir.join("cred"),
        workspace_root: dir.join("work"),
        handoff_dir: dir.join("handoff"),
        accounts_dir: dir.join("accounts"),
        registry_dir: dir.join("registry"),
        ssh_bin,
        ssh_config: None,
        text: true,
        realistic_text: false,
    };
    Arc::new(Shared {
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
    })
}

#[test]
fn prepare_remote_validates_options_and_trims_name() {
    let dir = std::env::temp_dir().join(format!("lico_ssh_prepare_{}", lico_util::random::random_hex(6)));
    let shared = test_shared(&dir, std::path::PathBuf::new());
    let port = TestPort;
    let base = Settings::default();
    assert_eq!(
        prepare_remote(&shared, "h", "claude", Settings { worktree_branch: Some("b".into()), ..base.clone() }, &port),
        Err("option_unavailable")
    );
    assert_eq!(
        prepare_remote(&shared, "h", "synthetic", Settings { resume_id: Some("01234567-89ab-cdef-0123-456789abcdef".into()), ..base.clone() }, &port),
        Err("option_unavailable")
    );
    assert_eq!(
        prepare_remote(&shared, "h", "claude", Settings { resume_id: Some("../bad".into()), ..base.clone() }, &port),
        Err("bad_request")
    );
    assert_eq!(
        prepare_remote(&shared, "h", "synthetic", Settings { cwd: Some("/work".into()), ..base.clone() }, &port),
        Err("option_unavailable")
    );
    assert_eq!(
        prepare_remote(&shared, "h", "synthetic", Settings { model: Some("sonnet".into()), ..base.clone() }, &port),
        Err("option_unavailable")
    );
    assert_eq!(
        prepare_remote(&shared, "h", "synthetic", Settings { effort: Some("high".into()), ..base.clone() }, &port),
        Err("option_unavailable")
    );
    let codex = prepare_remote(&shared, "h", "codex", Settings { model: Some("sim-large".into()), effort: Some("ultra".into()), ..base.clone() }, &port).unwrap();
    assert_eq!((codex.model.as_deref(), codex.effort.as_deref()), (Some("sim-large"), Some("ultra")), "Codex takes both with each turn (M31-P07y)");
    assert_eq!(prepare_remote(&shared, "h", "codex", Settings { model: Some("bad model!".into()), ..base.clone() }, &port), Err("bad_request"));
    assert_eq!(
        prepare_remote(&shared, "h", "claude", Settings { model: Some("bad model!".into()), ..base.clone() }, &port),
        Err("bad_request")
    );
    assert_eq!(
        prepare_remote(&shared, "h", "claude", Settings { effort: Some("BAD!".into()), ..base.clone() }, &port),
        Err("bad_request")
    );
    let blank = prepare_remote(&shared, "h", "claude", Settings { name: Some("   ".into()), ..base.clone() }, &port).unwrap();
    assert_eq!(blank.name, None);
    let named = prepare_remote(
        &shared,
        "h",
        "claude",
        Settings {
            name: Some("  worker  ".into()),
            resume_id: Some("01234567-89ab-cdef-0123-456789abcdef".into()),
            model: Some("sonnet".into()),
            effort: Some("high".into()),
            ..base
        },
        &port,
    )
    .unwrap();
    assert_eq!(named.name.as_deref(), Some("worker"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn folder_list_and_read_apply_host_port_classification() {
    let dir = std::env::temp_dir().join(format!("lico_ssh_fs_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let mock_ssh = dir.join("mock_ssh.sh");
    lico_testkit::stand_in(
        &mock_ssh,
        "#!/bin/sh\n\
         cmd=\"\"\n\
         while [ $# -gt 0 ]; do cmd=\"$1\"; shift; done\n\
         case \"$cmd\" in\n\
           *list*)\n\
             printf 'LICO_JSON={\"cwd\":\"/work\",\"parent\":\"/\",\"items\":[[\"notes.html\",\"file\",12],[\"doc.pdf\",\"file\",99,1700000000],[\"sub\",\"dir\",0]]}\\n' ;;\n\
           *)\n\
             printf 'LICO_JSON={\"path\":\"/work/a.txt\",\"cwd\":\"/work\",\"size\":5,\"hex\":\"68656c6c6f\"}\\n' ;;\n\
         esac\n",
    );
    let shared = test_shared(&dir.join("state"), mock_ssh);
    let port = TestPort;

    let listed = folder_list(&shared, "gpu-box", "/work", false, &port).unwrap();
    assert_eq!(listed["cwd"], "/work");
    assert_eq!(listed["entries"][0]["name"], "sub");
    assert_eq!(listed["entries"][1]["external"], true);
    assert_eq!(listed["entries"][2]["is_html"], true);
    assert_eq!(listed["entries"][1]["modified"], 1_700_000_000);
    assert!(listed["entries"][2].get("modified").is_none(), "what the other side does not say is not made up");

    let read = folder_read(&shared, "gpu-box", "/work/a.txt", &port).unwrap();
    assert_eq!(read["text"], "hello");
    assert_eq!(read["binary"], false);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_answer_that_arrives_after_its_command_ended_is_not_dropped() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "(sleep 0.6; echo said) & exit 0"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    assert_eq!(run_made(cmd, None, 100, 5), Ok((true, "said\n".to_string())), "a busy computer may read it late");
}

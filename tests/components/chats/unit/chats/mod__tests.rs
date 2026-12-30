use super::*;

#[test]
fn a_remembered_page_is_an_item_of_the_browser_with_its_title_or_else_its_cut_address_and_the_query_matches_it() {
    use lico_pages::{Page, MAX_TITLE};
    let long = format!("https://long.test/{}", "x".repeat(500));
    let bare = page_item(Page { address: long.clone(), title: String::new(), time: 7 });
    assert_eq!((bare.provider.as_str(), bare.provider_session.as_str(), bare.updated_at, bare.global), ("browser", long.as_str(), 7, false));
    assert!(bare.title.starts_with("https://long.test/") && bare.title.chars().count() == MAX_TITLE, "no title: the address, cut to a title's length");
    let titled = page_item(Page { address: "https://a.test/Docs".into(), title: "Guide".into(), time: 1 });
    assert_eq!(titled.title, "Guide");
    for hit in ["", "guide", "a.test/docs", "browser"] {
        assert!(matches_query(&titled, hit), "{hit:?}");
    }
    assert!(!matches_query(&titled, "other"));
}

#[test]
fn codex_stem_filters_handle_real_shapes() {
    let uuid = "019a7654-1234-7000-8000-abcdef123456";
    assert_eq!(
        codex_stem_id(&format!("rollout-2026-11-12T10-00-00-{uuid}")).as_deref(),
        Some(uuid)
    );
    assert_eq!(codex_stem_id("th-alpha-1").as_deref(), Some("th-alpha-1"));
    assert_eq!(codex_stem_id("-bad"), None);
}

const COMMAND: &str = "<command-name>/model</command-name>\n            <command-message>model</command-message>\n            <command-args></command-args>";
const WAKE_UP: &str = "You have 1 orchestration message. Run `orca orchestration check --terminal term_1`.";

#[test]
fn markup_and_orcas_wake_up_are_no_line_that_can_title_a_chat() {
    for line in [COMMAND, WAKE_UP, "<local-command-stdout>Kept model</local-command-stdout>", "<task-notification>x</task-notification>", "<teammate-message id=\"y\">x</teammate-message>"] {
        assert_eq!(derive_auto_title(line), None, "{line}");
    }
    assert_eq!(derive_auto_title(&format!("{COMMAND}\nthe real question")).as_deref(), Some("the real question"), "the lines of markup are passed over as a slash line is");
    assert_eq!(derive_auto_title("You have 3 apples").as_deref(), Some("You have 3 apples"));
    assert_eq!(clean_title(WAKE_UP, "agy", "11111111-aaaa"), "agy (11111111)", "a chat of nothing else has the provider and the id for a title");
}

#[test]
fn closing_or_reconnecting_an_old_claude_session_never_moves_it_above_a_more_recently_spoken_chat() {
    use lico_core::core::{Config, Shared};
    use lico_core::session::Session;
    use std::sync::{atomic::AtomicUsize, Arc, Mutex, RwLock};
    struct DummyPort(PathBuf);
    impl crate::port::AccountsPort for DummyPort {
        fn snapshot(&self, _: &Shared) -> Vec<crate::port::AccountInfo> {
            vec![crate::port::AccountInfo { id: "a1".into(), provider: "claude".into(), label: "Work".into(), ssh_host: None, provider_home: Some(self.0.clone()) }]
        }
        fn account_exists(&self, _: &Shared, id: &str) -> bool { id == "a1" }
        fn ssh_host(&self, _: &Shared, _: &str) -> Option<String> { None }
        fn provider_home(&self, _: &Shared, id: &str) -> Option<PathBuf> { (id == "a1").then(|| self.0.clone()) }
    }
    let dir = std::env::temp_dir().join(format!("lico_chats_sort_{}", lico_util::random::random_hex(6)));
    let home = dir.join("claude_home");
    let proj = dir.join("proj");
    std::fs::create_dir_all(home.join("projects").join("p")).unwrap();
    std::fs::create_dir_all(&proj).unwrap();
    let old_ts = lico_util::time::parse_iso8601_ts("2026-10-01T10:00:00Z").unwrap();
    let new_ts = lico_util::time::parse_iso8601_ts("2026-11-01T10:00:00Z").unwrap();
    let p_old = home.join("projects").join("p").join("cl-old.jsonl");
    let p_new = home.join("projects").join("p").join("cl-new.jsonl");
    std::fs::write(&p_old, format!("{{\"type\":\"user\",\"cwd\":\"{}\",\"timestamp\":\"2026-10-01T10:00:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"old\"}}}}\n", proj.display())).unwrap();
    std::fs::write(&p_new, format!("{{\"type\":\"user\",\"cwd\":\"{}\",\"timestamp\":\"2026-11-01T10:00:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"new\"}}}}\n", proj.display())).unwrap();
    let cfg = Config {
        login_bin: None, login_args: vec![], login_timeout: 1, log_dir: dir.join("log"), agent: PathBuf::new(), retain: 0, window: 64, queue_bytes: 65536, payload: 1024, max_sessions: 16,
        codex: PathBuf::new(), codex_args: vec![], claude: PathBuf::new(), claude_args: vec![], cred_bin: PathBuf::new(), cred_args: vec![], cred_dir: dir.join("cred"), job_bin: PathBuf::new(),
        workspace_root: dir.join("ws"), handoff_dir: dir.join("ho"), accounts_dir: dir.join("acc"), registry_dir: dir.join("reg"), ssh_bin: PathBuf::new(), ssh_config: None, text: false, realistic_text: false,
    };
    let mut s_old = Session::new("s0000000000000001".into(), false, &cfg.log_dir, 0, 64);
    s_old.provider = "claude";
    s_old.account = Some("a1".into());
    s_old.codex_thread = Some("cl-old".into());
    s_old.settings.cwd = Some(proj.to_string_lossy().into_owned());
    s_old.last_active_at = old_ts;
    // Close and reconnect with zero new messages -> state_at becomes now, last_active_at stays old_ts.
    s_old.set_state(State::Disconnected);
    s_old.set_state(State::Running);
    s_old.set_state(State::Disconnected);
    assert_eq!(s_old.last_active_at, old_ts);
    let shared = Shared {
        cfg, sessions: RwLock::new(vec![Arc::new(Mutex::new(s_old))]), views: Mutex::new(HashMap::new()), started: std::time::Instant::now(), pending_creates: AtomicUsize::new(0),
        accounts: Default::default(), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default(),
    };
    let req = obj(json!({"all": true}));
    let collected = collect(&shared, &req, &DummyPort(home)).unwrap();
    let order: Vec<(&str, u64)> = collected.items.iter().map(|i| (i.provider_session.as_str(), i.updated_at)).collect();
    assert_eq!(order, [("cl-new", new_ts), ("cl-old", old_ts)], "closing/reconnecting old session must not jump it above cl-new");
    let _ = std::fs::remove_dir_all(&dir);
}

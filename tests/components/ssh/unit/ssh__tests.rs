use super::*;

fn dummy_shared_with_ssh(root: &Path, ssh_bin: PathBuf, ssh_config: Option<PathBuf>) -> Shared {
    use std::collections::HashMap;
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Mutex, RwLock};
    use std::time::Instant;
    for sub in ["log", "accounts", "cred", "work", "handoff", "registry"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    let cfg = lico_core::core::Config {
        login_bin: None,
        login_args: Vec::new(),
        login_timeout: 5,
        log_dir: root.join("log"),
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
        cred_dir: root.join("cred"),
        job_bin: PathBuf::from("/bin/true"),
        workspace_root: root.join("work"),
        handoff_dir: root.join("handoff"),
        accounts_dir: root.join("accounts"),
        registry_dir: root.join("registry"),
        ssh_bin,
        ssh_config,
        text: true,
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
fn valid_ssh_host_rejects_flags_wildcards_spaces_and_accepts_aliases() {
    for bad in ["", "-oProxyCommand=id", "-p", ".leading", "_leading", "*", "gpu-*", "box?", "!neg", "user@box", "box/path", "two words"] {
        assert!(!valid_ssh_host(bad), "expected invalid: {bad}");
    }
    let too_long = "a".repeat(129);
    assert!(!valid_ssh_host(&too_long));
    for good in ["gpu-box", "build_srv_02", "node1.lab.internal", "a", &"b".repeat(128)] {
        assert!(valid_ssh_host(good), "expected valid: {good}");
    }
}

#[test]
fn ssh_config_parser_handles_includes_wildcards_match_blocks_and_deduplicates() {
    let dir = std::env::temp_dir().join(format!("lico-ssh-cfg-{}", lico_util::random::random_hex(6)));
    let ssh_dir = dir.join("dot_ssh");
    let conf_d = ssh_dir.join("conf.d");
    std::fs::create_dir_all(&conf_d).unwrap();

    std::fs::write(
        conf_d.join("10_cluster.conf"),
        "# Included cluster hosts\nHost gpu-box train-01\n  HostName 10.20.0.5\n  User researcher\n  Port=2222\n",
    )
    .unwrap();
    let outside = dir.join("outside.conf");
    std::fs::write(&outside, "Host symlinked-host\n  HostName 10.99.99.99\n").unwrap();
    lico_os::unix::fs::symlink(&outside, conf_d.join("20_link.conf")).unwrap();

    let main_cfg = ssh_dir.join("config");
    std::fs::write(
        &main_cfg,
        "Include conf.d/*.conf\n\n\
         Host *.internal !bad-node -flaglike\n\
           User ignored\n\n\
         Host build-srv gpu-box\n\
           HostName build.example.invalid\n\n\
         Match host build-srv exec \"true\"\n\
           User match_only_user\n\n\
         Host *\n\
           User fallback_user\n\
           Port 2200\n",
    )
    .unwrap();

    let shared = dummy_shared_with_ssh(&dir.join("state"), PathBuf::from("/bin/false"), Some(main_cfg));
    let found = discover_hosts(&shared);
    assert_eq!(
        found,
        vec![
            SshHost {
                host: "gpu-box".into(),
                hostname: Some("10.20.0.5".into()),
                user: Some("researcher".into()),
                port: Some(2222),
            },
            SshHost {
                host: "train-01".into(),
                hostname: Some("10.20.0.5".into()),
                user: Some("researcher".into()),
                port: Some(2222),
            },
            SshHost {
                host: "build-srv".into(),
                hostname: Some("build.example.invalid".into()),
                user: Some("fallback_user".into()),
                port: Some(2200),
            },
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ssh_check_reports_providers_handles_failures_and_reaps_timeouts() {
    let dir = std::env::temp_dir().join(format!("lico-ssh-chk-{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let mock_ssh = dir.join("mock_ssh.sh");
    lico_testkit::stand_in(
        &mock_ssh,
        "#!/bin/sh\n\
         host=\"\"\n\
         while [ $# -gt 0 ]; do\n\
           if [ \"$1\" = \"--\" ]; then host=\"$2\"; shift 2; break; fi\n\
           shift\n\
         done\n\
         case \"$host\" in\n\
           gpu-box)\n\
             printf 'LICO_HOME=/remote/alice\\nLICO_PROV=claude\\nLICO_PROV=codex\\n'\n\
             exit 0 ;;\n\
           hang-box)\n\
             setsid sleep 1.5 &\n\
             sleep 10\n\
             exit 0 ;;\n\
           *)\n\
             echo 'ssh: connect to host offline-box port 22: Connection refused' >&2\n\
             exit 255 ;;\n\
         esac\n",
    );

    let shared = dummy_shared_with_ssh(&dir.join("state"), mock_ssh, None);
    assert_eq!(ssh_check(&shared, "-bad"), Err("bad_request"));

    let ok_res = ssh_check_within(&shared, "gpu-box", Duration::from_secs(2)).unwrap();
    assert_eq!(ok_res["reachable"], json!(true));
    assert_eq!(ok_res["providers"], json!(["claude", "codex"]));
    assert_eq!(ok_res["home"], json!("/remote/alice"));
    assert_eq!(ok_res["error"], Value::Null);

    let down_res = ssh_check_within(&shared, "offline-box", Duration::from_secs(2)).unwrap();
    assert_eq!(down_res["reachable"], json!(false));
    assert_eq!(down_res["providers"], json!([]));
    assert!(down_res["error"].as_str().unwrap().contains("Connection refused"));

    let t0 = Instant::now();
    let hung_res = ssh_check_within(&shared, "hang-box", Duration::from_millis(180)).unwrap();
    assert!(t0.elapsed() < Duration::from_secs(2));
    assert_eq!(hung_res["reachable"], json!(false));
    assert_eq!(hung_res["error"], json!("timed out"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ssh_tunnel_command_forwards_loopback_and_rejects_bad_host() {
    let dir = std::env::temp_dir().join(format!("lico_ssh_tun_{}", std::process::id()));
    let shared = dummy_shared_with_ssh(&dir, PathBuf::from("/usr/bin/ssh"), None);
    assert!(ssh_tunnel_command(&shared, "-bad", 1234, "127.0.0.1:8000".parse().unwrap(), 5).is_err());

    let v4 = ssh_tunnel_command(&shared, "gpu-box", 43210, "0.0.0.0:8000".parse().unwrap(), 5).unwrap();
    let args: Vec<String> = v4.get_args().map(|s| s.to_string_lossy().into_owned()).collect();
    assert!(args.windows(2).any(|w| w == ["-L", "127.0.0.1:43210:127.0.0.1:8000"]), "{args:?}");
    assert!(args.contains(&"-N".to_string()) && args.contains(&"ExitOnForwardFailure=yes".to_string()), "{args:?}");

    let v6 = ssh_tunnel_command(&shared, "gpu-box", 43211, "[::]:8000".parse().unwrap(), 5).unwrap();
    let args6: Vec<String> = v6.get_args().map(|s| s.to_string_lossy().into_owned()).collect();
    assert!(args6.windows(2).any(|w| w == ["-L", "127.0.0.1:43211:[::1]:8000"]), "{args6:?}");
}

#[test]
fn ssh_terminal_command_validates_host_and_quotes_remote_cwd() {
    let dir = std::env::temp_dir().join(format!("lico_ssh_term_{}", std::process::id()));
    let shared = dummy_shared_with_ssh(&dir, PathBuf::from("/usr/bin/ssh"), None);
    assert_eq!(ssh_terminal_command(&shared, "-bad", None).err(), Some("bad_request"));
    assert_eq!(ssh_terminal_command(&shared, "gpu-box", Some("rel/path")).err(), Some("bad_request"));

    let home = ssh_terminal_command(&shared, "gpu-box", Some("~")).unwrap();
    let h_args: Vec<String> = home.get_args().map(|s| s.to_string_lossy().into_owned()).collect();
    assert!(h_args.contains(&"-t".to_string()) && h_args.ends_with(&["--".to_string(), "gpu-box".to_string()]), "{h_args:?}");

    let sub = ssh_terminal_command(&shared, "gpu-box", Some("/srv/it's here")).unwrap();
    let s_args: Vec<String> = sub.get_args().map(|s| s.to_string_lossy().into_owned()).collect();
    assert_eq!(s_args.last().map(String::as_str), Some("cd -- '/srv/it'\\''s here' || true; exec \"${SHELL:-/bin/sh}\" -l"), "{s_args:?}");
}

//! Offline loopback fake-server tests for `provider_install` (`M34-P09`): zero real internet downloads.

use super::*;
use crate::handoff::Scratch;
use std::io::Write as _;
use std::net::TcpListener;
use lico_os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

struct FakeServer {
    addr: String,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl FakeServer {
    fn start(status_line: &'static str, body: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (hits_bg, stop_bg) = (hits.clone(), stop.clone());
        let handle = std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        hits_bg.fetch_add(1, Ordering::SeqCst);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut req = [0u8; 2048];
                        let _ = stream.read(&mut req);
                        let resp = format!(
                            "HTTP/1.1 {status_line}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        Self { addr: format!("http://127.0.0.1:{port}"), hits, stop, handle: Some(handle) }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.addr, path)
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn test_env(root: &Path, overrides: &[(&str, String)]) -> InstallEnv {
    let home = root.join("home");
    let state = root.join("state");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let mut url_map = HashMap::new();
    for (k, v) in overrides {
        url_map.insert((*k).to_string(), v.clone());
    }
    InstallEnv {
        state_dir: state,
        // Keep system tools (`curl`, `sh`, `bash`, `chmod`, `mkdir`, `sleep`) reachable while hiding
        // any real provider binaries installed in the developer's home directory.
        path_env: Some(OsString::from("/usr/bin:/bin")),
        pathext: None,
        home_dir: Some(home),
        local_appdata: None,
        appdata: None,
        claude_program: PathBuf::from("claude"),
        codex_program: PathBuf::from("codex"),
        agy_program: PathBuf::from("agy"),
        url_override: Some(url_map),
        allow_test_loopback: true,
    }
}

fn wait_until(mgr: &InstallManager, provider: &str, env: &InstallEnv, timeout: Duration, pred: impl Fn(&Map<String, Value>) -> bool) -> Map<String, Value> {
    let deadline = Instant::now() + timeout;
    loop {
        let st = mgr.status_entry(provider, env).unwrap();
        if pred(&st) {
            return st;
        }
        assert!(Instant::now() < deadline, "timed out waiting on {provider}: {st:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn happy_path_downloads_installs_cleans_staging_and_is_discovered_immediately() {
    let scratch = Scratch::new("provider_install_happy");
    let script = "#!/bin/sh\nset -e\nmkdir -p \"$HOME/.local/bin\"\ncat > \"$HOME/.local/bin/claude\" <<'EOF'\n#!/bin/sh\necho fake-claude\nEOF\nchmod +x \"$HOME/.local/bin/claude\"\n".to_string();
    let server = FakeServer::start("200 OK", script);
    let env = test_env(&scratch.0, &[("claude", server.url("/install.sh"))]);
    let mgr = InstallManager::new(&env);

    // Before install: idle and not installed.
    let before = mgr.status_entry("claude", &env).unwrap();
    assert_eq!(before["state"], "idle");
    assert_eq!(before["installed"], false);
    assert_eq!(before["installed_path"], Value::Null);
    assert_eq!(before["manual_cmd"], spec_for("claude").unwrap().manual_cmd);

    // Start install.
    let started = mgr.start("claude", env.clone()).unwrap();
    assert_eq!(started["status"], "installing");
    assert_eq!(started["provider"], "claude");

    // Wait for completion.
    let done = wait_until(&mgr, "claude", &env, Duration::from_secs(10), |s| s["state"] == "done");
    let expected_bin = env.home_dir.as_ref().unwrap().join(".local").join("bin").join("claude");
    assert_eq!(done["installed"], true);
    assert_eq!(done["installed_path"], expected_bin.to_string_lossy().as_ref());
    assert_eq!(server.hits(), 1);
    assert!(!env.staging_dir("claude").exists(), "staging directory must be cleaned up on completion");

    // Immediately discoverable via lico_os::find_program_with without host restart.
    let extras = lico_os::default_program_dirs(env.home_dir.as_deref(), None, None);
    assert_eq!(lico_os::find_program_with(Path::new("claude"), env.path_env.as_deref(), None, &extras), Some(expected_bin));

    // Codex non-interactive env variable is passed to the installer script.
    let codex_script = "#!/bin/sh\nset -e\n[ \"$CODEX_NON_INTERACTIVE\" = \"1\" ] || exit 42\nmkdir -p \"$HOME/.local/bin\"\nprintf '#!/bin/sh\\necho fake-codex\\n' > \"$HOME/.local/bin/codex\"\nchmod +x \"$HOME/.local/bin/codex\"\n".to_string();
    let codex_server = FakeServer::start("200 OK", codex_script);
    let codex_env = test_env(&scratch.0.join("codex"), &[("codex", codex_server.url("/codex.sh"))]);
    let codex_mgr = InstallManager::new(&codex_env);
    assert_eq!(codex_mgr.start("codex", codex_env.clone()).unwrap()["status"], "installing");
    let codex_done = wait_until(&codex_mgr, "codex", &codex_env, Duration::from_secs(10), |s| s["state"] == "done");
    assert_eq!(codex_done["installed"], true);
    assert!(!codex_env.staging_dir("codex").exists());
}

#[test]
fn already_installed_returns_immediately_without_hitting_server() {
    let scratch = Scratch::new("provider_install_already");
    let server = FakeServer::start("200 OK", "#!/bin/sh\nexit 1\n".to_string());
    let env = test_env(&scratch.0, &[("agy", server.url("/install.sh"))]);
    let bin_dir = env.home_dir.as_ref().unwrap().join(".local").join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let existing = bin_dir.join("agy");
    std::fs::write(&existing, b"#!/bin/sh\necho existing\n").unwrap();
    std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mgr = InstallManager::new(&env);
    let rep = mgr.start("agy", env.clone()).unwrap();
    assert_eq!(rep["status"], "already_installed");
    assert_eq!(rep["installed"], true);
    assert_eq!(rep["installed_path"], existing.to_string_lossy().as_ref());
    assert_eq!(server.hits(), 0, "must never fetch or overwrite an existing installation");
    assert!(!env.staging_dir("agy").exists());
}

#[test]
fn cancel_mid_install_terminates_child_tree_cleans_staging_and_reports_cancelled() {
    let scratch = Scratch::new("provider_install_cancel");
    let marker = scratch.0.join("running.marker");
    let script = format!(
        "#!/bin/sh\ntouch '{}'\nsleep 30 &\nwait\n",
        marker.to_string_lossy()
    );
    let server = FakeServer::start("200 OK", script);
    let env = test_env(&scratch.0, &[("claude", server.url("/slow.sh"))]);
    let mgr = InstallManager::new(&env);

    assert_eq!(mgr.start("claude", env.clone()).unwrap()["status"], "installing");

    // Duplicate start while running is idempotent and does not spawn a second download.
    let dup = mgr.start("claude", env.clone()).unwrap();
    assert_eq!(dup["status"], "installing");

    // Wait until the child script is actually executing.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !marker.exists() {
        assert!(Instant::now() < deadline, "slow installer never started");
        std::thread::sleep(Duration::from_millis(20));
    }
    let mid = mgr.status_entry("claude", &env).unwrap();
    assert_eq!(mid["state"], "running");
    assert_eq!(server.hits(), 1, "duplicate start must not re-fetch");

    // Cancel mid-install.
    let cancelled = mgr.cancel("claude", &env).unwrap();
    assert_eq!(cancelled["state"], "cancelled");
    assert_eq!(cancelled["installed"], false);
    assert!(!env.staging_dir("claude").exists(), "staging directory must be cleaned up on cancel");
}

#[test]
fn server_error_and_nonzero_exit_clean_staging_and_return_reason_with_manual_cmd() {
    let scratch = Scratch::new("provider_install_fail");

    // 1. HTTP 500 server failure.
    let err_server = FakeServer::start("500 Internal Server Error", "boom".to_string());
    let env1 = test_env(&scratch.0.join("http500"), &[("claude", err_server.url("/install.sh"))]);
    let mgr1 = InstallManager::new(&env1);
    assert_eq!(mgr1.start("claude", env1.clone()).unwrap()["status"], "installing");
    let failed1 = wait_until(&mgr1, "claude", &env1, Duration::from_secs(10), |s| s["state"] == "failed");
    assert!(!failed1["detail"].as_str().unwrap_or("").is_empty(), "failure must include clear reason");
    assert_eq!(failed1["manual_cmd"], spec_for("claude").unwrap().manual_cmd);
    assert!(!env1.staging_dir("claude").exists(), "staging directory must be cleaned up on download error");

    // 2. Non-zero exit from installer script.
    let exit_server = FakeServer::start("200 OK", "#!/bin/sh\necho 'checksum verification failed' >&2\nexit 7\n".to_string());
    let env2 = test_env(&scratch.0.join("exit7"), &[("agy", exit_server.url("/install.sh"))]);
    let mgr2 = InstallManager::new(&env2);
    assert_eq!(mgr2.start("agy", env2.clone()).unwrap()["status"], "installing");
    let failed2 = wait_until(&mgr2, "agy", &env2, Duration::from_secs(10), |s| s["state"] == "failed");
    let detail = failed2["detail"].as_str().unwrap_or("");
    assert!(detail.contains("7") && detail.contains("checksum verification failed"), "detail={detail}");
    assert_eq!(failed2["manual_cmd"], spec_for("agy").unwrap().manual_cmd);
    assert!(!env2.staging_dir("agy").exists(), "staging directory must be cleaned up on installer failure");
}

#[test]
fn non_https_urls_are_rejected_and_official_specs_are_https() {
    for p in PROVIDERS {
        let spec = spec_for(p).unwrap();
        assert!(spec.url.starts_with("https://"), "{p} url must be https: {}", spec.url);
        assert!(validate_url(spec.url, false).is_ok(), "{p} official url must pass validation");
        assert!(!spec.manual_cmd.is_empty());
    }
    for bad in [
        "http://claude.ai/install.sh",
        "http://127.0.0.1:8080/install.sh",
        "file:///etc/passwd",
        "ftp://example.com/install.sh",
        "https://",
        "https://user@claude.ai/install.sh",
        "https://claude.ai/install.sh\nrm -rf /",
    ] {
        assert!(validate_url(bad, false).is_err(), "production validation must reject {bad}");
    }
    // Even with test loopback enabled, non-loopback HTTP and non-HTTP schemes stay rejected.
    assert!(validate_url("http://127.0.0.1:12345/install.sh", true).is_ok());
    assert!(validate_url("http://example.com/install.sh", true).is_err());
    assert!(validate_url("file:///tmp/x", true).is_err());

    // Starting an install with a non-HTTPS URL fails immediately without spawning anything.
    let scratch = Scratch::new("provider_install_non_https");
    let mut env = test_env(&scratch.0, &[("claude", "http://claude.ai/install.sh".into())]);
    env.allow_test_loopback = false;
    let mgr = InstallManager::new(&env);
    assert_eq!(mgr.start("claude", env.clone()).err(), Some("bad_request"));
    assert!(!env.staging_dir("claude").exists());
}

#[test]
fn ipc_validation_socket_only_and_status_summary_work() {
    let map = |v: Value| v.as_object().cloned().unwrap();
    assert!(valid("provider.install", &map(json!({"op": "provider.install", "provider": "claude"}))));
    assert!(valid("provider.install", &map(json!({"op": "provider.install", "v": 1, "id": "r1", "provider": "codex"}))));
    assert!(!valid("provider.install", &map(json!({"op": "provider.install"}))));
    assert!(!valid("provider.install", &map(json!({"op": "provider.install", "provider": "other"}))));
    assert!(!valid("provider.install", &map(json!({"op": "provider.install", "provider": "agy", "url": "https://evil.example"}))));

    assert!(valid("provider.install.status", &map(json!({"op": "provider.install.status"}))));
    assert!(valid("provider.install.status", &map(json!({"op": "provider.install.status", "provider": "agy"}))));
    assert!(!valid("provider.install.status", &map(json!({"op": "provider.install.status", "provider": "bad"}))));

    assert!(valid("provider.install.cancel", &map(json!({"op": "provider.install.cancel", "provider": "codex"}))));
    assert!(!valid("provider.install.cancel", &map(json!({"op": "provider.install.cancel"}))));

    // All three ops must be listed in core::OPS and restricted to SOCKET_ONLY_OPS.
    for op in NAMES {
        assert!(crate::core::OPS.contains(&op), "missing from core::OPS: {op}");
        assert!(crate::admin::SOCKET_ONLY_OPS.contains(&op), "must be socket-only: {op}");
    }

    // Dispatch over HTTP must refuse with bad_request, while socket dispatch works.
    let scratch = Scratch::new("provider_install_ipc");
    let shared = crate::test_shared::shared(&scratch.0);
    let status_req = map(json!({"op": "provider.install.status"}));
    assert_eq!(crate::ipc::dispatch_request(&shared, "provider.install.status", &status_req, true), Some(Err("bad_request")));
    let reply = crate::ipc::dispatch_request(&shared, "provider.install.status", &status_req, false).unwrap().unwrap();
    assert!(reply.get("installed").and_then(Value::as_object).is_some());
    assert!(reply.get("installs").and_then(Value::as_object).is_some());

    // `status` reply includes `providers_installed` booleans for claude, codex, agy.
    let st = crate::ipc::dispatch_request(&shared, "status", &map(json!({"op": "status"})), false).unwrap().unwrap();
    let pi = st.get("providers_installed").and_then(Value::as_object).expect("providers_installed in status");
    for p in PROVIDERS {
        assert!(pi.get(p).and_then(Value::as_bool).is_some(), "missing bool for {p}");
    }

    // CLI request builders for `lico provider install|status|cancel`.
    assert_eq!(lico_cli::provider_cli::request(&["install", "claude"]).unwrap(), json!({"op": "provider.install", "provider": "claude"}));
    assert_eq!(lico_cli::provider_cli::request(&["status"]).unwrap(), json!({"op": "provider.install.status"}));
    assert_eq!(lico_cli::provider_cli::request(&["status", "codex"]).unwrap(), json!({"op": "provider.install.status", "provider": "codex"}));
    assert_eq!(lico_cli::provider_cli::request(&["cancel", "agy"]).unwrap(), json!({"op": "provider.install.cancel", "provider": "agy"}));
    assert!(lico_cli::provider_cli::request(&["install", "other"]).is_err());
    assert!(lico_cli::provider_cli::request(&["unknown"]).is_err());
}

#[test]
fn installer_exiting_zero_without_creating_binary_reports_failed_with_manual_cmd() {
    let scratch = Scratch::new("provider_install_noop");
    let server = FakeServer::start("200 OK", "#!/bin/sh\nexit 0\n".to_string());
    let env = test_env(&scratch.0, &[("codex", server.url("/noop.sh"))]);
    let mgr = InstallManager::new(&env);
    assert_eq!(mgr.start("codex", env.clone()).unwrap()["status"], "installing");
    let failed = wait_until(&mgr, "codex", &env, Duration::from_secs(10), |s| s["state"] == "failed");
    assert_eq!(failed["installed"], false);
    assert!(failed["detail"].as_str().unwrap_or("").contains("not found"));
    assert_eq!(failed["manual_cmd"], spec_for("codex").unwrap().manual_cmd);
    assert!(!env.staging_dir("codex").exists());
}

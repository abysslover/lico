//! Offline unit tests for `gh_refresh`: host validation, base64/RFC3339 parsing, leeway boundaries,
//! cooldown, lock/timestamp file permissions, and subprocess environment isolation using a fake script.

use super::*;
use crate::test_support::folder;
use lico_os::unix::fs::PermissionsExt;

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < input.len() {
        let a = input[i];
        let b = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let c = if i + 2 < input.len() { input[i + 2] } else { 0 };
        let n = (u32::from(a) << 16) | (u32::from(b) << 8) | u32::from(c);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if i + 1 < input.len() { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if i + 2 < input.len() { TABLE[(n & 63) as usize] as char } else { '=' });
        i += 3;
    }
    out
}

#[test]
fn refreshable_host_validates_strictly() {
    assert_eq!(refreshable_host("gh:_refreshable:github.com"), Some("github.com"));
    assert_eq!(refreshable_host("gh:_refreshable:ghe.example.com:8443"), Some("ghe.example.com:8443"));
    assert_eq!(refreshable_host("gh:_refreshable:sub_1.host-2.org"), Some("sub_1.host-2.org"));
    for bad in [
        "gh:github.com",
        "gh:_refreshable:",
        "gh:_refreshable:.",
        "gh:_refreshable:..",
        "gh:_refreshable:a..b",
        "gh:_refreshable:-host",
        "gh:_refreshable:a/b",
        "gh:_refreshable:a\\b",
        "gh:_refreshable:a b",
        "gh:_refreshable:a\nb",
        "gh:_refreshable:host\u{1b}",
        "gh:_refreshable:é.com",
    ] {
        assert_eq!(refreshable_host(bad), None, "{bad:?}");
    }
    let too_long = format!("gh:_refreshable:{}", "a".repeat(254));
    assert_eq!(refreshable_host(&too_long), None);
}

#[test]
fn sanitized_host_is_collision_free() {
    assert_eq!(sanitized_host("github.com"), "github.com");
    assert_ne!(sanitized_host("a:b"), sanitized_host("a_b"));
}

#[test]
fn rfc3339_parser_handles_nano_offsets_and_leap_years() {
    assert_eq!(parse_rfc3339_unix("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_rfc3339_unix("1970-01-01t00:00:00z"), Some(0));
    assert_eq!(parse_rfc3339_unix("2026-12-31T09:24:00.123456789Z"), Some(1798709040));
    assert_eq!(parse_rfc3339_unix("2026-12-31T18:24:00+09:00"), Some(1798709040));
    assert_eq!(parse_rfc3339_unix("2026-12-31T04:24:00-05:00"), Some(1798709040));
    assert!(parse_rfc3339_unix("2024-02-29T12:00:00Z").is_some());
    assert!(parse_rfc3339_unix("2000-02-29T12:00:00Z").is_some());
    for bad in [
        "2023-02-29T12:00:00Z",
        "1900-02-29T12:00:00Z",
        "2026-13-01T00:00:00Z",
        "2026-00-01T00:00:00Z",
        "2026-01-32T00:00:00Z",
        "2026-01-01T24:00:00Z",
        "2026-01-01T00:60:00Z",
        "2026-01-01T00:00:60Z",
        "2026-01-01T00:00:00.Z",
        "2026-01-01 00:00:00Z",
        "2026-01-01T00:00:00+25:00",
        "2026-01-01T00:00:00",
        "not-a-timestamp",
    ] {
        assert_eq!(parse_rfc3339_unix(bad), None, "{bad}");
    }
}

#[test]
fn needs_refresh_enforces_leeway_formats_and_fail_safe() {
    let now = 1798708440i64; // 2026-12-31T09:14:00Z
    // 600s before 09:24:00Z -> at exact leeway boundary (true)
    let boundary = r#"{"access_token":"tok-a","refresh_token":"tok-r","expires_at":"2026-12-31T09:24:00.123456Z"}"#;
    assert!(needs_refresh(boundary.as_bytes(), now, SKEW_SECS));
    assert!(needs_refresh(boundary.as_bytes(), now + 1, SKEW_SECS)); // 599s remaining
    assert!(!needs_refresh(boundary.as_bytes(), now - 1, SKEW_SECS)); // 601s remaining

    // go-keyring-base64: wrapper with embedded newline
    let wrapped = format!("go-keyring-base64:{}\n", b64_encode(boundary.as_bytes()));
    assert!(needs_refresh(wrapped.as_bytes(), now, SKEW_SECS));
    assert!(!needs_refresh(wrapped.as_bytes(), now - 1, SKEW_SECS));

    // Missing or null expires_at -> refresh
    assert!(needs_refresh(br#"{"access_token":"a","refresh_token":"r"}"#, now, SKEW_SECS));
    assert!(needs_refresh(br#"{"access_token":"a","refresh_token":"r","expires_at":null}"#, now, SKEW_SECS));

    // Integer unix seconds
    let unix_fresh = format!(r#"{{"access_token":"a","refresh_token":"r","expires_at":{}}}"#, now + 601);
    let unix_stale = format!(r#"{{"access_token":"a","refresh_token":"r","expires_at":{}}}"#, now + 599);
    assert!(!needs_refresh(unix_fresh.as_bytes(), now, SKEW_SECS));
    assert!(needs_refresh(unix_stale.as_bytes(), now, SKEW_SECS));

    // Fail-safe cases -> false
    for bad in [
        b"plain-token".as_slice(),
        b"go-keyring-base64:!!!bad!!!",
        b"go-keyring-base64:abc",
        b"go-keyring-base64:AAAA==AA",
        br#"{"access_token":"a"}"#,
        br#"{"refresh_token":"r"}"#,
        br#"{"access_token":123,"refresh_token":"r"}"#,
        br#"{"access_token":"a","refresh_token":"r","expires_at":true}"#,
        br#"{"access_token":"a","refresh_token":"r","expires_at":"bad"}"#,
        br#"["not","an","object"]"#,
    ] {
        assert!(!needs_refresh(bad, now, SKEW_SECS), "{:?}", String::from_utf8_lossy(bad));
    }
}

#[test]
fn host_refresher_enforces_env_hygiene_modes_and_cooldown() {
    let dir = folder("ghr");
    let log = dir.join("invoked.log");
    let script = dir.join("fake-gh.sh");
    let body = format!(
        "#!/bin/sh\n\
         echo \"ARGS=$*\" >> \"{log}\"\n\
         echo \"GH_PROMPT_DISABLED=$GH_PROMPT_DISABLED\" >> \"{log}\"\n\
         echo \"BROWSER=$BROWSER\" >> \"{log}\"\n\
         echo \"GIT_TERMINAL_PROMPT=$GIT_TERMINAL_PROMPT\" >> \"{log}\"\n\
         echo \"GH_TOKEN=$GH_TOKEN\" >> \"{log}\"\n\
         echo \"GITHUB_TOKEN=$GITHUB_TOKEN\" >> \"{log}\"\n\
         echo \"GH_ENTERPRISE_TOKEN=$GH_ENTERPRISE_TOKEN\" >> \"{log}\"\n\
         echo \"GITHUB_ENTERPRISE_TOKEN=$GITHUB_ENTERPRISE_TOKEN\" >> \"{log}\"\n\
         echo \"HOME=$HOME\" >> \"{log}\"\n\
         echo \"GH_CONFIG_DIR=$GH_CONFIG_DIR\" >> \"{log}\"\n\
         exit 0\n",
        log = log.display()
    );
    std::fs::write(&script, body).unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o700);
    std::fs::set_permissions(&script, perms).unwrap();

    // Test script runs in its own child process env? Avoid mutating global env concurrently by
    // checking guaranteed values set by HostGhRefresher itself.
    let mut refresher = HostGhRefresher::with_program(&dir, 60, script, 5);
    assert!(refresher.lock_host("../bad").is_none());
    assert!(!refresher.try_refresh("../bad"));

    let guard = refresher.lock_host("github.com").expect("lock acquired");
    assert!(refresher.try_refresh("github.com"));
    // Second attempt immediately hits cooldown.
    assert!(!refresher.try_refresh("github.com"));
    drop(guard);

    let lock_mode = std::fs::metadata(refresher.lock_path("github.com")).unwrap().permissions().mode() & 0o777;
    let ts_mode = std::fs::metadata(refresher.ts_path("github.com")).unwrap().permissions().mode() & 0o777;
    assert_eq!(lock_mode, 0o600);
    assert_eq!(ts_mode, 0o600);

    let recorded = std::fs::read_to_string(&log).unwrap();
    let invocations = recorded.lines().filter(|l| l.starts_with("ARGS=")).count();
    assert_eq!(invocations, 1, "{recorded}");
    assert!(recorded.contains("ARGS=auth status --hostname github.com"));
    assert!(recorded.contains("GH_PROMPT_DISABLED=1"));
    assert!(recorded.contains("BROWSER=false"));
    assert!(recorded.contains("GIT_TERMINAL_PROMPT=0"));
    assert!(recorded.contains("GH_TOKEN=\n"));
    assert!(recorded.contains("GITHUB_TOKEN=\n"));
    assert!(recorded.contains("GH_ENTERPRISE_TOKEN=\n"));
    assert!(recorded.contains("GITHUB_ENTERPRISE_TOKEN=\n"));

    // Simulate elapsed cooldown: refresh runs again.
    let old_ts = refresher.now_unix() - 61;
    std::fs::write(refresher.ts_path("github.com"), old_ts.to_string()).unwrap();
    let guard = refresher.lock_host("github.com").expect("lock acquired");
    assert!(refresher.try_refresh("github.com"));
    drop(guard);
    let recorded2 = std::fs::read_to_string(&log).unwrap();
    assert_eq!(recorded2.lines().filter(|l| l.starts_with("ARGS=")).count(), 2);

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn host_gh_refresher_timeout_reaps_without_killing_and_extends_cooldown() {
    use std::os::unix::fs::PermissionsExt;

    let unique = format!(
        "lico-gh-timeout-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    );
    let dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("slow-gh");
    let done = dir.join("finished");
    let body = format!("#!/bin/sh\nsleep 0.25\necho done > \"{}\"\nexit 0\n", done.display());
    std::fs::write(&script, body).unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o700);
    std::fs::set_permissions(&script, perms).unwrap();

    let mut refresher = HostGhRefresher::with_program(&dir, 60, script, 0);
    let guard = refresher.lock_host("github.com").expect("lock acquired");
    assert!(!refresher.try_refresh("github.com"));
    // Immediate retry must be suppressed by cooldown extended at timeout.
    assert!(!refresher.try_refresh("github.com"));
    drop(guard);

    // Wait briefly so the slow child finishes naturally (proving it was NOT killed) and is reaped.
    for _ in 0..30 {
        if done.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(done.exists(), "slow refresh child must finish naturally instead of being killed");
    std::thread::sleep(std::time::Duration::from_millis(50));
    std::fs::remove_dir_all(&dir).unwrap();
}

//! Non-secret host Git/GitHub auth-mode detection and `account.keys.verify` IPC handler (`M33-P79`).
//!
//! Security invariants:
//! - OS keyring only: plaintext GitHub auth (`credential.helper=store`, `~/.git-credentials`, or
//!   plaintext `oauth_token` in `hosts.yml`) is never read, copied, or supported.
//! - Zero secret leakage: only metadata (booleans, entry counts, helper verb, sanitized status,
//!   and GitHub username) is returned.

use serde_json::{json, Map, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use super::{
    allowed, ensure_door_for, in_the_keyring, owner_gh_hosts_path, owner_git_config_paths,
    parse_gh_hosts, sync_gh_dir_from, sync_gitconfig_from, valid_gh_host,
};
use crate::core::Shared;

const VERIFY_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostAuthInfo {
    pub gh_keyring: bool,
    pub duplicate_entries: bool,
    pub gh_plaintext_token: bool,
    pub git_credential_helper: &'static str,
    pub ssh_keys_present: bool,
    pub ssh_agent: bool,
}

pub(crate) fn valid_request(request: &Map<String, Value>) -> bool {
    let text = |key: &str| request.get(key).and_then(Value::as_str);
    request
        .keys()
        .all(|k| matches!(k.as_str(), "op" | "v" | "id" | "account" | "host" | "service"))
        && text("account").is_some_and(|id| !id.is_empty() && id.len() <= 64)
        && request.get("host").is_none_or(|v| v.as_str().is_some_and(valid_gh_host))
        && request
            .get("service")
            .is_none_or(|v| v.as_str().is_some_and(|s| s.strip_prefix("gh:").is_some_and(valid_gh_host)))
}

fn target_host(request: &Map<String, Value>) -> Result<String, &'static str> {
    if let Some(h) = request.get("host").and_then(Value::as_str) {
        if !valid_gh_host(h) {
            return Err("bad_request");
        }
        return Ok(h.to_ascii_lowercase());
    }
    if let Some(s) = request.get("service").and_then(Value::as_str) {
        let host = s.strip_prefix("gh:").filter(|h| valid_gh_host(h)).ok_or("bad_request")?;
        return Ok(host.to_ascii_lowercase());
    }
    Ok("github.com".to_string())
}

/// Detects only the credential helper verb (`"gh" | "store" | "other" | "none"`) from owner gitconfig.
/// Never reads `.git-credentials` or any URL/token.
pub(crate) fn detect_git_credential_helper(paths: &[PathBuf], host: &str) -> &'static str {
    let mut saw_gh = false;
    let mut saw_other = false;
    let target_url = format!("https://{host}");
    for path in paths {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        let mut matches_section = false;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                let header = rest.split(']').next().unwrap_or("").trim();
                let lower = header.to_ascii_lowercase();
                if lower == "credential" {
                    matches_section = true;
                } else if let Some(inner) = lower
                    .strip_prefix("credential ")
                    .map(str::trim)
                    .and_then(|s| s.strip_prefix('"'))
                    .and_then(|s| s.strip_suffix('"'))
                {
                    matches_section = inner == target_url || inner.trim_end_matches('/') == target_url;
                } else {
                    matches_section = false;
                }
                continue;
            }
            if !matches_section {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else { continue };
            if !key.trim().eq_ignore_ascii_case("helper") {
                continue;
            }
            let val = val.split(['#', ';']).next().unwrap_or("").trim().trim_matches('"');
            if val.is_empty() {
                continue;
            }
            let lower = val.to_ascii_lowercase();
            let first_word = lower.trim_start_matches('!').split_whitespace().next().unwrap_or("");
            if first_word == "store" {
                return "store";
            }
            if lower.contains("gh auth git-credential") {
                saw_gh = true;
            } else {
                saw_other = true;
            }
        }
    }
    if saw_gh {
        "gh"
    } else if saw_other {
        "other"
    } else {
        "none"
    }
}

/// Checks only filename existence of standard SSH key files via `stat` (never opens or reads them).
fn ssh_keys_present() -> bool {
    let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from) else {
        return false;
    };
    let ssh_dir = home.join(".ssh");
    ["id_ed25519", "id_rsa", "id_ecdsa"]
        .iter()
        .any(|name| std::fs::symlink_metadata(ssh_dir.join(name)).is_ok())
}

pub(crate) fn probe_host_auth(shared: &Shared, host: &str) -> HostAuthInfo {
    let service = format!("gh:{host}");
    let (entries, _) = in_the_keyring(shared, &["entries", "--service", &service], "user", "changed");
    let gh_plaintext_token = owner_gh_hosts_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|text| parse_gh_hosts(&text).get(host).is_some_and(|h| h.has_plaintext_token))
        .unwrap_or(false);
    let git_credential_helper = detect_git_credential_helper(&owner_git_config_paths(), host);
    HostAuthInfo {
        gh_keyring: !entries.is_empty(),
        duplicate_entries: entries.len() > 1,
        gh_plaintext_token,
        git_credential_helper,
        ssh_keys_present: ssh_keys_present(),
        ssh_agent: std::env::var_os("SSH_AUTH_SOCK").is_some_and(|v| !v.is_empty()),
    }
}

fn reply_json(
    account: &str,
    host: &str,
    valid: bool,
    state: &str,
    user: Option<&str>,
    detail: &str,
    auth: &HostAuthInfo,
) -> Map<String, Value> {
    json!({
        "ok": true,
        "account": account,
        "host": host,
        "valid": valid,
        "state": state,
        "user": user,
        "detail": detail,
        "duplicate_entries": auth.duplicate_entries,
        "host_auth": {
            "gh_keyring": auth.gh_keyring,
            "gh_plaintext_token": auth.gh_plaintext_token,
            "git_credential_helper": auth.git_credential_helper,
            "ssh_keys_present": auth.ssh_keys_present,
            "ssh_agent": auth.ssh_agent,
        }
    })
    .as_object()
    .cloned()
    .unwrap_or_default()
}

pub(crate) fn handle(shared: &Arc<Shared>, account: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
    let host = target_host(request)?;
    let service = format!("gh:{host}");
    let auth = probe_host_auth(shared, &host);

    if auth.gh_plaintext_token && !auth.gh_keyring {
        let detail = format!("Plaintext GitHub token is disallowed; run `gh auth login -h {host}` to store credentials in the OS keyring.");
        return Ok(reply_json(account, &host, false, "plaintext_disallowed", None, &detail, &auth));
    }

    let (names, folder, home) = allowed(shared, account);
    if !names.iter().any(|n| n.eq_ignore_ascii_case(&service)) {
        let detail = format!("{service} is not allowed for this account.");
        return Ok(reply_json(account, &host, false, "not_allowed", None, &detail, &auth));
    }

    let owner_hosts = owner_gh_hosts_path();
    let (gh_dir, gh_hosts) = sync_gh_dir_from(&folder, &names, owner_hosts.as_deref());
    if let Some(home) = home.as_deref() {
        sync_gitconfig_from(home, &owner_git_config_paths(), &gh_hosts);
    }

    let Some(door_addr) = ensure_door_for(shared, account) else {
        return Ok(reply_json(
            account,
            &host,
            false,
            "door_missing",
            None,
            "Keyring door socket could not be opened for this account.",
            &auth,
        ));
    };
    let Some(gh_dir) = gh_dir else {
        let detail = format!("No host entry found for {host}; run `gh auth login -h {host}`.");
        return Ok(reply_json(account, &host, false, "error", None, &detail, &auth));
    };

    let gh_bin = std::env::var_os("LICO_GH_BIN")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("gh"));
    let (code, combined) = match run_gh_status(&gh_bin, &host, &gh_dir, &door_addr, home.as_deref()) {
        Ok(res) => res,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(reply_json(account, &host, false, "gh_missing", None, "`gh` CLI is not installed.", &auth));
        }
        Err(_) => {
            return Ok(reply_json(account, &host, false, "error", None, "Failed to run `gh auth status`.", &auth));
        }
    };

    let (valid, state, user, mut detail) = parse_gh_status(code, &combined, &host);
    if auth.duplicate_entries && !detail.is_empty() {
        detail.push_str(" Multiple keyring entries exist for this host; remove stale entries.");
    }
    Ok(reply_json(account, &host, valid, state, user.as_deref(), &detail, &auth))
}

fn run_gh_status(
    gh_bin: &Path,
    host: &str,
    gh_dir: &Path,
    door_addr: &str,
    account_home: Option<&Path>,
) -> Result<(Option<i32>, String), std::io::Error> {
    let mut cmd = Command::new(gh_bin);
    cmd.args(["auth", "status", "--hostname", host])
        .env("GH_CONFIG_DIR", gh_dir)
        .env("DBUS_SESSION_BUS_ADDRESS", door_addr)
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env_remove("XDG_RUNTIME_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(h) = account_home.filter(|p| p.is_dir()) {
        cmd.env("HOME", h);
    }

    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_t = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let err_t = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stderr {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });

    let started = std::time::Instant::now();
    let exit_code;
    loop {
        if let Some(status) = child.try_wait()? {
            exit_code = status.code();
            break;
        }
        if started.elapsed() >= VERIFY_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Ok((None, "timeout".to_string()));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let mut combined = String::new();
    if let Ok(b) = out_t.join() {
        combined.push_str(&String::from_utf8_lossy(&b));
    }
    if let Ok(b) = err_t.join() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&String::from_utf8_lossy(&b));
    }
    Ok((exit_code, sanitize_output(&combined)))
}

fn sanitize_output(raw: &str) -> String {
    let prefixes = [
        concat!("gh", "p_"),
        concat!("gh", "o_"),
        concat!("gh", "u_"),
        concat!("gh", "s_"),
        concat!("gh", "r_"),
        concat!("git", "hub_pat_"),
    ];
    let mut out = String::with_capacity(raw.len());
    for word in raw.split_whitespace() {
        if prefixes.iter().any(|p| word.contains(p)) {
            out.push_str("[redacted]");
        } else {
            out.push_str(word);
        }
        out.push(' ');
    }
    out.trim_end().to_string()
}

pub(crate) fn parse_gh_status(code: Option<i32>, combined: &str, host: &str) -> (bool, &'static str, Option<String>, String) {
    if combined == "timeout" {
        return (false, "error", None, format!("Timed out verifying {host} via `gh auth status`."));
    }
    let user = extract_gh_user(combined);
    let lower = combined.to_ascii_lowercase();
    if code == Some(0) {
        let msg = match &user {
            Some(u) => format!("Valid ({u}) via OS keyring door."),
            None => format!("Valid for {host} via OS keyring door."),
        };
        return (true, "valid", user, msg);
    }
    if lower.contains("401") || lower.contains("bad credentials") || lower.contains("token in default is invalid") {
        return (
            false,
            "invalid_401",
            user,
            format!("HTTP 401: keyring token rejected for {host}. Re-run `gh auth login -h {host}`."),
        );
    }
    (false, "error", user, format!("`gh auth status` failed for {host}."))
}

fn extract_gh_user(text: &str) -> Option<String> {
    for marker in ["account ", " as "] {
        if let Some(pos) = text.find(marker) {
            let rest = &text[pos + marker.len()..];
            let token = rest
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.');
            if !token.is_empty() && token.len() <= 64 && token != "default" && token != "invalid." {
                return Some(token.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "account_keys_verify_tests.rs"]
mod tests;

//! Non-blocking `account.keys.verify` UI state, status badges, and plaintext-disallowed guidance for `Accounts -> Keys` (`M33-P79`).
//! Plaintext Git/GitHub auth (`credential.helper=store`, plaintext `oauth_token`) is never offered or supported; only OS-keyring auth is accepted.

use serde_json::{json, Value};

use super::super::jobs::AsyncJob;
use super::super::App;
use super::Services;

const VERIFY_SECONDS: u64 = 10;

/// Non-secret verification summary for a single `gh:<host>` entry.
#[derive(Clone, Debug, PartialEq)]
pub struct VerifyBadge {
    pub valid: bool,
    pub state: String,
    pub user: String,
    pub detail: String,
    pub duplicate_entries: bool,
    pub gh_keyring: bool,
    pub gh_plaintext_token: bool,
    pub git_credential_helper: String,
}

impl VerifyBadge {
    pub fn from_reply(reply: &Value) -> VerifyBadge {
        let ha = &reply["host_auth"];
        VerifyBadge {
            valid: reply["valid"] == json!(true),
            state: reply["state"].as_str().unwrap_or("error").to_string(),
            user: reply["user"].as_str().unwrap_or("").to_string(),
            detail: reply["detail"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| reply["error"].as_str().filter(|s| !s.is_empty()))
                .unwrap_or("")
                .to_string(),
            duplicate_entries: reply["duplicate_entries"] == json!(true),
            gh_keyring: ha["gh_keyring"] == json!(true),
            gh_plaintext_token: ha["gh_plaintext_token"] == json!(true),
            git_credential_helper: ha["git_credential_helper"].as_str().unwrap_or("none").to_string(),
        }
    }

    pub fn badge_text(&self) -> String {
        if self.valid {
            return if self.user.is_empty() { "Valid".into() } else { format!("Valid ({})", self.user) };
        }
        match self.state.as_str() {
            "invalid_401" => "Invalid (401)".into(),
            "plaintext_disallowed" => "Plaintext disallowed".into(),
            "door_missing" => "Door missing".into(),
            "not_allowed" => "Not allowed".into(),
            "gh_missing" => "gh missing".into(),
            _ => "Error".into(),
        }
    }

    pub fn guidance(&self, host: &str) -> Option<String> {
        if self.state == "plaintext_disallowed" || self.gh_plaintext_token || self.git_credential_helper == "store" {
            return Some(plaintext_guidance(host));
        }
        if self.duplicate_entries {
            return Some(format!("Duplicate keyring entries found for gh:{host}; remove stale entries in the OS keyring."));
        }
        if !self.valid && !self.detail.is_empty() {
            return Some(self.detail.clone());
        }
        None
    }

    pub fn to_json(&self, verifying: bool) -> Value {
        json!({
            "valid": self.valid,
            "state": self.state,
            "user": self.user,
            "duplicate_entries": self.duplicate_entries,
            "verifying": verifying,
            "badge": if verifying { "Verifying...".to_string() } else { self.badge_text() },
        })
    }
}

pub(super) fn plaintext_guidance(host: &str) -> String {
    format!("Plaintext auth is not supported in Lico. Run: gh auth login -h {host} (OS keyring)")
}

pub(super) fn gh_host_of(service: &str) -> Option<&str> {
    let raw = service.strip_prefix("gh:_refreshable:").or_else(|| service.strip_prefix("gh:"))?;
    (!raw.is_empty() && !raw.starts_with('_')).then_some(raw)
}

pub(super) fn badge_suffix(s: &Services, service: &str) -> String {
    let Some(host) = gh_host_of(service) else { return String::new() };
    if s.verify_busy.as_deref() == Some(host) {
        return "  [Verifying...]".into();
    }
    match s.verify_results.get(host) {
        Some(b) => format!("  [{}]", b.badge_text()),
        None => String::new(),
    }
}

pub(super) fn verify_target(s: &Services, filter: &str) -> Option<String> {
    let (page, focus, _) = s.page(filter);
    if let Some(&i) = page.get(focus % super::PAGE) {
        if let Some(host) = gh_host_of(&s.names[i].0) {
            return Some(host.to_string());
        }
    }
    if s.names.iter().any(|(n, _, _)| n == "gh:github.com" || n == "gh:_refreshable:github.com") {
        return Some("github.com".into());
    }
    s.names.iter().find_map(|(n, _, _)| gh_host_of(n).map(str::to_string))
}

pub(super) fn verify_action_line(s: &Services, filter: &str) -> Option<(String, String)> {
    let host = verify_target(s, filter)?;
    let line = if s.verify_busy.as_deref() == Some(host.as_str()) {
        format!("Verifying gh:{host}...")
    } else {
        format!("Verify gh:{host}   V")
    };
    Some((host, line))
}

impl App {
    /// Fires a non-blocking `account.keys.verify` call for `gh:<host>`, deduplicating while in-flight.
    pub(crate) fn services_verify(&mut self, host: &str) {
        let account = self.ui.panel.as_ref().map(|p| p.account.clone()).unwrap_or_default();
        if account.is_empty() || host.is_empty() {
            return;
        }
        let next_req = self.ui.async_seq.wrapping_add(1).max(1);
        let Some(s) = self.services_mut() else { return };
        if s.verify_busy.is_some() {
            return;
        }
        s.verify_busy = Some(host.to_string());
        s.verify_req_id = next_req;
        s.host_auth_notice = None;
        self.dirty = true;
        let host_owned = host.to_string();
        let account_owned = account.clone();
        let req = json!({"op": "account.keys.verify", "account": account, "host": host_owned});
        self.spawn_host_call(req, VERIFY_SECONDS, move |req_id| AsyncJob::ServicesVerify {
            req_id,
            account: account_owned,
            host: host_owned,
        });
    }

    /// Absorbs the reply of `account.keys.verify`; drops stale or wrong-account replies.
    pub(crate) fn on_services_verify_done(&mut self, req_id: u64, account: &str, host: &str, reply: Value) {
        if self.ui.panel.as_ref().is_none_or(|p| p.account != account) {
            return;
        }
        let Some(s) = self.services_mut() else { return };
        if s.verify_req_id != req_id {
            return;
        }
        s.verify_busy = None;
        let badge = VerifyBadge::from_reply(&reply);
        let notice = badge.guidance(host);
        s.verify_results.insert(host.to_string(), badge);
        s.host_auth_notice = notice;
        if let Some(p) = self.ui.panel.as_mut() {
            p.notice.clear();
        }
        self.dirty = true;
    }

    /// Non-secret verification summary for the window dump (`panel.json`).
    pub(crate) fn services_json(&self) -> Value {
        let Some(s) = self.services_ref() else { return Value::Null };
        let mut results = serde_json::Map::new();
        for (host, badge) in &s.verify_results {
            let busy = s.verify_busy.as_deref() == Some(host.as_str());
            results.insert(host.clone(), badge.to_json(busy));
        }
        json!({
            "verifying": s.verify_busy,
            "verify": results,
            "host_auth_notice": s.host_auth_notice,
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/services_verify_ui_tests.rs"]
mod tests;

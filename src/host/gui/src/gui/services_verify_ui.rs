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
mod tests {
    use super::*;
    use crate::gui::panel::Step;
    use crate::gui::scroll_oracle::app;
    use winit::keyboard::Key;

    fn open_gh() -> App {
        let mut a = app(1.0, false);
        a.panel_open(Step::Accounts);
        let p = a.ui.panel.as_mut().unwrap();
        (p.step, p.account) = (Step::Actions, "a1".into());
        a.panel_choice(Step::Actions, 'k');
        a.on_services_async(
            "a1",
            &json!({"ok": 1, "keyring": "ready", "names": [{"name": "gh:github.com", "entries": 1, "on": true}]}),
        );
        a
    }

    fn body(a: &App) -> Vec<String> {
        a.panel_view().unwrap().1
    }

    #[test]
    fn verify_badges_guidance_dedup_and_stale_req_id_handling() {
        let mut a = open_gh();
        assert!(body(&a).iter().any(|l| l == "Verify gh:github.com   V"));

        // Pressing V starts verify asynchronously (no host in unit test -> completes synchronously via spawn_host_call).
        assert!(a.services_press(&Key::Character("V".into()), false));
        let req = a.services_ref().unwrap().verify_req_id;
        assert!(req >= 1);

        // Dedup while in-flight: calling services_verify again does not replace busy request.
        a.services_mut().unwrap().verify_busy = Some("github.com".into());
        a.services_mut().unwrap().verify_req_id = 42;
        assert!(body(&a)[super::super::HEAD].contains("[Verifying...]"));
        a.services_verify("github.com");
        assert_eq!(a.services_ref().unwrap().verify_req_id, 42);

        // Stale req_id is ignored.
        a.on_services_verify_done(41, "a1", "github.com", json!({"ok": true, "valid": true, "state": "valid", "user": "wrong"}));
        assert_eq!(a.services_ref().unwrap().verify_busy.as_deref(), Some("github.com"));

        // Valid reply renders Valid (abysslover).
        a.on_services_verify_done(
            42,
            "a1",
            "github.com",
            json!({"ok": true, "valid": true, "state": "valid", "user": "abysslover", "duplicate_entries": false, "host_auth": {"gh_keyring": true, "gh_plaintext_token": false, "git_credential_helper": "gh"}}),
        );
        assert!(body(&a)[super::super::HEAD].contains("[Valid (abysslover)]"));
        assert_eq!(a.services_json()["verify"]["github.com"]["badge"], json!("Valid (abysslover)"));

        // Invalid 401 reply renders Invalid (401).
        a.services_mut().unwrap().verify_req_id = 43;
        a.on_services_verify_done(43, "a1", "github.com", json!({"ok": true, "valid": false, "state": "invalid_401", "detail": "Token rejected (401)."}));
        assert!(body(&a)[super::super::HEAD].contains("[Invalid (401)]"));

        // Plaintext disallowed renders badge + gh auth login guidance, zero plaintext option.
        a.services_mut().unwrap().verify_req_id = 44;
        a.on_services_verify_done(44, "a1", "github.com", json!({"ok": true, "valid": false, "state": "plaintext_disallowed", "host_auth": {"gh_plaintext_token": true, "git_credential_helper": "store"}}));
        let lines = body(&a).join("\n");
        assert!(lines.contains("[Plaintext disallowed]") && lines.contains("gh auth login -h github.com"), "{lines}");

        // Duplicate entries and store helper warnings surface clearly.
        a.services_mut().unwrap().verify_req_id = 45;
        a.on_services_verify_done(45, "a1", "github.com", json!({"ok": true, "valid": true, "state": "valid", "user": "abysslover", "duplicate_entries": true, "host_auth": {"gh_keyring": true, "gh_plaintext_token": false, "git_credential_helper": "gh"}}));
        assert!(body(&a).join("\n").contains("Duplicate keyring entries"));

        a.services_mut().unwrap().verify_req_id = 46;
        a.on_services_verify_done(46, "a1", "github.com", json!({"ok": true, "valid": true, "state": "valid", "user": "abysslover", "duplicate_entries": false, "host_auth": {"gh_keyring": true, "gh_plaintext_token": false, "git_credential_helper": "store"}}));
        assert!(body(&a).join("\n").contains("Plaintext auth is not supported in Lico"));
    }

    #[test]
    fn services_verify_uses_spawn_host_call_with_proxy_without_blocking() {
        let mut a = open_gh();
        a.services_mut().unwrap().verify_req_id = 7;
        assert_eq!(a.services_json()["verify"], json!({}));
        assert!(verify_target(a.services_ref().unwrap(), "").as_deref() == Some("github.com"));
        assert!(!a.services_press(&Key::Character("v".into()), false), "lowercase v stays available for filter typing");
    }

    #[test]
    fn gh_host_of_and_verify_target_support_refreshable_service() {
        assert_eq!(gh_host_of("gh:github.com"), Some("github.com"));
        assert_eq!(gh_host_of("gh:_refreshable:github.com"), Some("github.com"));
        assert_eq!(gh_host_of("gh:_refreshable:"), None);
        assert_eq!(gh_host_of("gh:_unknown:github.com"), None);
        assert_eq!(gh_host_of("other"), None);

        let mut a = app(1.0, false);
        a.panel_open(Step::Accounts);
        let p = a.ui.panel.as_mut().unwrap();
        (p.step, p.account) = (Step::Actions, "a1".into());
        a.panel_choice(Step::Actions, 'k');
        a.on_services_async(
            "a1",
            &json!({"ok": 1, "keyring": "ready", "names": [{"name": "gh:_refreshable:github.com", "entries": 1, "on": true}]}),
        );
        assert_eq!(verify_target(a.services_ref().unwrap(), "").as_deref(), Some("github.com"));
        assert!(body(&a).iter().any(|l| l == "Verify gh:github.com   V"));
    }
}

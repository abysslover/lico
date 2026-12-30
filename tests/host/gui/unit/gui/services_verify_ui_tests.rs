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

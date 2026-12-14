//! Contract tests for `lico-host-guard` exercising public APIs across modules.

use lico_host_guard::{account_issue, call_limits, guard, handoff, inbox_read, offered_probe, quota, slash, tokens};
use serde_json::{json, Map, Value};
use std::time::Instant;

#[test]
fn handoff_store_and_inbox_read_roundtrip_via_public_api() {
    let dir = handoff::Scratch::new("guard-contract");
    let root = dir.0.join("handoff");
    let receiver = "s0123456789abcdef";
    let stored = handoff::store(&root, receiver, "20261214", "120000", "s111111", "message", b"hello contract").unwrap();
    assert_eq!(handoff::mode_of(&root), 0o700);
    assert_eq!(handoff::mode_of(&stored), 0o600);

    let mut args = Map::new();
    args.insert("path".into(), json!(stored.to_str().unwrap()));
    assert_eq!(inbox_read::number(&args, "offset"), Ok(None));

    handoff::remove_inbox(&root, receiver);
    assert!(!root.join(receiver).exists());
}

#[test]
fn call_limits_window_and_cards_work_through_public_exports() {
    let mut w = call_limits::Window::default();
    let now = Instant::now();
    for _ in 0..call_limits::PER_MINUTE {
        assert!(w.take("s1", now).is_ok());
    }
    assert!(w.take("s1", now).is_err());
    let line = call_limits::card_line("send", "hello world", 0);
    assert!(line.chars().count() <= call_limits::CARD_CHARS);
    assert!(call_limits::takes_part("claude"));
    assert!(!call_limits::takes_part("local"));
}

#[test]
fn guard_quota_tokens_slash_and_account_issue_expose_expected_contracts() {
    guard::record("c_s1", Some("guard"));
    assert_eq!(guard::closed_by("c_s1"), Some("guard"));
    assert_eq!(guard::auto_note(512), "[memory 512 MB: closed and resumed automatically]");
    guard::clear("c_s1");

    assert_eq!(quota::usage_json("c_unseen"), Value::Null);
    quota::observe_codex(
        "c_acct",
        &json!({"rateLimits": {"primary": {"usedPercent": 10, "windowDurationMins": 300}}}),
    );
    assert_eq!(quota::usage_json("c_acct")["short_remaining_pct"], json!(90));
    quota::forget("c_acct");

    tokens::observe_claude_assistant(
        "c_tok",
        &json!({"type": "assistant", "message": {"id": "m1", "usage": {"input_tokens": 10, "output_tokens": 5}}}),
    );
    assert_eq!(tokens::persisted_pair("c_tok"), Some((10, 5)));
    tokens::forget("c_tok");

    assert_eq!(slash::command("/compact now"), Some("compact"));
    assert_eq!(account_issue::named(&json!({"error": "rate_limit"})), Some("rate_limit"));
    assert!(offered_probe::CACHE.models("agy", Vec::new).is_empty());
}

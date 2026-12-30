use super::*;

#[test]
fn claude_get_usage_parses_0_to_100_percent_and_iso8601_resets_at() {
    observe_claude_usage("ut-cusage-null", &json!({"rate_limits_available": false, "rate_limits": null}));
    assert_eq!(usage_json("ut-cusage-null"), Value::Null);
    assert_eq!(entry("ut-cusage-null"), None);

    // 0.6% used must stay ~99% remaining (never scaled by 100 as if it were a 0..1 fraction!).
    observe_claude_usage(
        "ut-cusage-1",
        &json!({
            "rate_limits_available": true,
            "subscription_type": "max",
            "rate_limits": {
                "five_hour": {"utilization": 0.6, "resets_at": "2026-11-12T05:00:00.123456+00:00"},
                "seven_day": {"utilization": 18.4, "resets_at": "2026-11-17T08:00:00Z"}
            }
        }),
    );
    let u = usage_json("ut-cusage-1");
    assert_eq!(u["short_remaining_pct"], json!(99));
    assert_eq!(u["weekly_remaining_pct"], json!(82));
    assert_eq!(u["short_resets_at"], json!(1_794_459_600));
    assert_eq!(u["weekly_resets_at"], json!(1_794_902_400));
    forget("ut-cusage-1");
}

#[test]
fn agy_says_a_week_and_five_hours_of_its_own_models_and_a_word_it_does_not_know_changes_nothing() {
    let bucket = |window: &str, left: f64, more: &str| -> Value { serde_json::from_str(&format!(r#"{{"id": "x", "window": "{window}", "remaining_fraction": {left}{more}}}"#)).unwrap() };
    let said = |buckets: Vec<Value>| json!({"command": {"data": {"groups": [{"name": "Gemini Models", "buckets": buckets}, {"name": "Claude and GPT models", "buckets": [bucket("weekly", 0.0, "")]}]}}});
    observe_agy("ut-agy", &said(vec![bucket("weekly", 0.864, r#", "reset_time": "2026-11-17T08:00:00Z""#), bucket("5h", 0.98, "")]));
    let u = usage_json("ut-agy");
    assert_eq!((&u["weekly_remaining_pct"], &u["weekly_resets_at"], &u["short_remaining_pct"], u.get("short_resets_at")), (&json!(86), &json!(1_794_902_400), &json!(98), None));
    observe_agy("ut-agy", &said(vec![bucket("weekly", 0.5, r#", "disabled": true"#), bucket("5h", 7.0, "")]));
    observe_agy("ut-agy", &json!({"error": "not signed in"}));
    let u = usage_json("ut-agy");
    assert_eq!((&u["weekly_remaining_pct"], &u["short_remaining_pct"]), (&json!(86), &json!(100)));
    observe_agy("", &said(vec![bucket("5h", 1.0, "")]));
    assert_eq!(session_key("agy", None), "__unbound_agy__");
    assert_eq!((session_key("local", None), usage_json("")), (String::new(), Value::Null));
    forget("ut-agy");
}

#[test]
fn the_limits_outlive_the_host_and_what_was_heard_since_is_not_taken_back() {
    let state = std::env::temp_dir().join(format!("lico_limits_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&state).unwrap();
    let file = state.join("limits.json");
    std::fs::write(&file, r#"{"ut-kept": {"updated_at": 5, "weekly_remaining_pct": 40, "weekly_resets_at": 9}, "ut-heard": {"updated_at": 5, "short_remaining_pct": 1}}"#).unwrap();
    put("ut-heard", None, Some((70, None)));
    open(&state);
    assert_eq!(usage_json("ut-kept"), json!({"updated_at": 5, "weekly_remaining_pct": 40, "weekly_resets_at": 9}));
    assert_eq!(usage_json("ut-heard")["short_remaining_pct"], 70);
    put("ut-kept", Some((39, None)), None);
    keep();
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!((&kept["ut-kept"]["weekly_remaining_pct"], &kept["ut-kept"]["weekly_resets_at"], &kept["ut-heard"]["short_remaining_pct"]), (&json!(39), &json!(9), &json!(70)));
    assert_eq!(lico_os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions()) & 0o777, 0o600);
    *KEPT.lock().unwrap() = None;
    for key in ["ut-kept", "ut-heard"] {
        forget(key);
    }
    std::fs::remove_dir_all(&state).unwrap();
}

#[test]
fn codex_and_claude_rate_limits_merge_cleanly_while_unreported_stays_null() {
    assert_eq!(usage_json("ut-unreported"), Value::Null);
    observe_codex("ut-empty-codex", &json!({"rateLimits": {}}));
    assert_eq!(usage_json("ut-empty-codex"), Value::Null);

    observe_codex(
        "ut-codex-1",
        &json!({
            "rateLimits": {
                "primary": {"usedPercent": 12, "windowDurationMins": 300, "resetsAt": 1794400000},
                "secondary": {"usedPercent": 35, "windowDurationMins": 10080, "resetsAt": 1794900000}
            }
        }),
    );
    let u1 = usage_json("ut-codex-1");
    assert_eq!(u1["weekly_remaining_pct"], json!(65));
    assert_eq!(u1["short_remaining_pct"], json!(88));
    assert_eq!(u1["weekly_resets_at"], json!(1794900000));

    // Sparse rolling update (`primary` only) preserves previously observed `weekly_remaining_pct`.
    observe_codex("ut-codex-1", &json!({"rateLimits": {"primary": {"usedPercent": 25, "windowDurationMins": 300}}}));
    let u2 = usage_json("ut-codex-1");
    assert_eq!(u2["weekly_remaining_pct"], json!(65));
    assert_eq!(u2["short_remaining_pct"], json!(75));
    forget("ut-codex-1");
    assert_eq!(usage_json("ut-codex-1"), Value::Null);

    // Claude allowed event without utilization must not fabricate a percentage.
    observe_claude("ut-claude-1", &json!({"type": "rate_limit_event", "rate_limit_info": {"status": "allowed", "rateLimitType": "seven_day"}}));
    assert_eq!(usage_json("ut-claude-1"), Value::Null);

    // Flat fraction + nested windows + rejected status.
    observe_claude(
        "ut-claude-1",
        &json!({"type": "rate_limit_event", "rate_limit_info": {"status": "allowed_warning", "rateLimitType": "seven_day", "utilization": 0.86, "resetsAt": 1794950000}}),
    );
    assert_eq!(usage_json("ut-claude-1")["weekly_remaining_pct"], json!(14));
    observe_claude(
        "ut-claude-2",
        &json!({"type": "rate_limit_event", "rate_limit_info": {"seven_day": {"utilization": 0.32, "resetsAt": 1794950000}, "five_hour": {"status": "rejected"}}}),
    );
    let u3 = usage_json("ut-claude-2");
    assert_eq!(u3["weekly_remaining_pct"], json!(68));
    assert_eq!(u3["short_remaining_pct"], json!(0));
    forget("ut-claude-1");
    forget("ut-claude-2");
}

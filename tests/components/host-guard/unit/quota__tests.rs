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

#[test]
fn codex_reset_credits_parse_preserve_and_update_cleanly() {
    let key = "ut-codex-credits";
    forget(key);

    // Credits-only payload is reported as telemetry even without rate-limit windows.
    observe_codex(
        key,
        &json!({
            "rateLimitResetCredits": {
                "availableCount": 2,
                "credits": [
                    {"id": "cr-used", "status": "redeemed", "expiresAt": 1_800_000_000},
                    {"id": "cr-1", "status": "available", "expiresAt": 1_800_500_000},
                    {"id": "cr-2", "status": "available", "expiresAt": "2026-12-01T00:00:00Z"},
                    {"id": "cr-3", "status": "available", "expiresAt": null}
                ]
            }
        }),
    );
    let e = entry(key).expect("credits-only entry must be stored");
    assert_eq!(e.reset_credits_available, Some(2));
    assert_eq!(e.reset_credits_claimable, Some(2));
    assert_eq!(e.reset_credits_next_id.as_deref(), Some("cr-1"));
    assert_eq!(e.reset_credits_expires_at, Some(1_796_083_200));
    assert!(e.reset_credits_can_consume);
    assert!(entries_snapshot().contains_key(key));

    let u = usage_json(key);
    assert_eq!(u["reset_credits_available"], json!(2));
    assert_eq!(u["reset_credits_claimable"], json!(2));
    assert_eq!(u["reset_credits_next_id"], json!("cr-1"));
    assert_eq!(u["reset_credits_expires_at"], json!(1_796_083_200));
    assert_eq!(u["reset_credits_can_consume"], json!(true));

    // Update omitting rateLimitResetCredits preserves existing reset credit fields.
    observe_codex(key, &json!({"rateLimits": {"primary": {"usedPercent": 40, "windowDurationMins": 300}}}));
    let u2 = usage_json(key);
    assert_eq!(u2["short_remaining_pct"], json!(60));
    assert_eq!(u2["reset_credits_available"], json!(2));
    assert_eq!(u2["reset_credits_next_id"], json!("cr-1"));
    assert_eq!(u2["reset_credits_can_consume"], json!(true));

    // Post-consume payload with 0 available clears next_id and expires_at.
    observe_codex(key, &json!({"rateLimitResetCredits": {"availableCount": 0, "credits": []}}));
    let u3 = usage_json(key);
    assert_eq!(u3["reset_credits_available"], json!(0));
    assert_eq!(u3["reset_credits_claimable"], json!(0));
    assert!(u3.get("reset_credits_next_id").is_none());
    assert!(u3.get("reset_credits_expires_at").is_none());
    assert_eq!(u3["reset_credits_can_consume"], json!(true));
    forget(key);
}

#[test]
fn agy_banked_resets_and_absent_key_semantics() {
    let key = "ut-agy-credits";
    forget(key);

    // Absent banked_resets leaves reset_credits_* untouched/None.
    observe_agy(
        key,
        &json!({
            "command": {"data": {"groups": [{"name": "Gemini", "buckets": [{"window": "5h", "remaining_fraction": 0.5}]}]}}
        }),
    );
    let u0 = usage_json(key);
    assert_eq!(u0["short_remaining_pct"], json!(50));
    assert!(u0.get("reset_credits_available").is_none());
    assert!(u0.get("reset_credits_can_consume").is_none());

    // Present banked_resets array populates count, claimable count, next_id, earliest expire_time, and can_consume=false.
    observe_agy(
        key,
        &json!({
            "command": {"data": {"banked_resets": [
                {"reset_id": "locked-1", "claimable": false, "expire_time": 1_790_000_000},
                {"reset_id": "agy-r1", "claimable": true, "expire_time": "2026-12-10T00:00:00Z"},
                {"reset_id": "agy-r2", "claimable": true, "expire_time": 1_796_000_000}
            ]}}
        }),
    );
    let u1 = usage_json(key);
    assert_eq!(u1["reset_credits_available"], json!(3));
    assert_eq!(u1["reset_credits_claimable"], json!(2));
    assert_eq!(u1["reset_credits_next_id"], json!("agy-r1"));
    assert_eq!(u1["reset_credits_expires_at"], json!(1_796_000_000));
    assert_eq!(u1["reset_credits_can_consume"], json!(false));

    // Subsequent update without banked_resets preserves previously observed banked_resets.
    observe_agy(
        key,
        &json!({"command": {"data": {"groups": [{"name": "Gemini", "buckets": [{"window": "5h", "remaining_fraction": 0.8}]}]}}}),
    );
    let u2 = usage_json(key);
    assert_eq!(u2["short_remaining_pct"], json!(80));
    assert_eq!(u2["reset_credits_available"], json!(3));
    assert_eq!(u2["reset_credits_claimable"], json!(2));
    assert_eq!(u2["reset_credits_can_consume"], json!(false));

    // Credits-only agy entry is also surfaced even before any bucket is observed.
    let only_key = "ut-agy-credits-only";
    forget(only_key);
    observe_agy(only_key, &json!({"command": {"data": {"banked_resets": []}}}));
    assert_eq!(usage_json(only_key)["reset_credits_available"], json!(0));
    assert_eq!(usage_json(only_key)["reset_credits_claimable"], json!(0));
    assert_eq!(usage_json(only_key)["reset_credits_can_consume"], json!(false));
    forget(key);
    forget(only_key);
}

#[test]
fn claude_usage_parses_resets_left_total_and_limits_json_restores_credits() {
    let k1 = "ut-claude-credits-nested";
    let k2 = "ut-claude-credits-flat";
    forget(k1);
    forget(k2);

    observe_claude_usage(k1, &json!({"cedar_ember": {"resets_left_total": 4}}));
    assert_eq!(usage_json(k1)["reset_credits_available"], json!(4));
    assert_eq!(usage_json(k1)["reset_credits_can_consume"], json!(false));

    observe_claude_usage(k2, &json!({"rate_limits": {"five_hour": {"utilization": 20}}, "resets_left_total": 1}));
    assert_eq!(usage_json(k2)["short_remaining_pct"], json!(80));
    assert_eq!(usage_json(k2)["reset_credits_available"], json!(1));
    assert_eq!(usage_json(k2)["reset_credits_can_consume"], json!(false));

    let state = std::env::temp_dir().join(format!("lico_limits_cr_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&state).unwrap();
    let file = state.join("limits.json");
    std::fs::write(
        &file,
        json!({
            "ut-old-fmt": {"updated_at": 10, "weekly_remaining_pct": 55},
            "ut-new-fmt": {
                "updated_at": 11,
                "short_remaining_pct": 30,
                "reset_credits_available": 2,
                "reset_credits_claimable": 1,
                "reset_credits_next_id": "cr-99",
                "reset_credits_expires_at": 1_800_000_000,
                "reset_credits_can_consume": true
            }
        })
        .to_string(),
    )
    .unwrap();
    forget("ut-old-fmt");
    forget("ut-new-fmt");
    open(&state);
    let old_u = usage_json("ut-old-fmt");
    assert_eq!(old_u["weekly_remaining_pct"], json!(55));
    assert!(old_u.get("reset_credits_available").is_none());
    let new_u = usage_json("ut-new-fmt");
    assert_eq!(new_u["short_remaining_pct"], json!(30));
    assert_eq!(new_u["reset_credits_available"], json!(2));
    assert_eq!(new_u["reset_credits_claimable"], json!(1));
    assert_eq!(new_u["reset_credits_next_id"], json!("cr-99"));
    assert_eq!(new_u["reset_credits_expires_at"], json!(1_800_000_000));
    assert_eq!(new_u["reset_credits_can_consume"], json!(true));

    *KEPT.lock().unwrap() = None;
    for k in [k1, k2, "ut-old-fmt", "ut-new-fmt"] {
        forget(k);
    }
    std::fs::remove_dir_all(&state).unwrap();
}

#[test]
fn agy_parses_both_gemini_and_third_party_groups_clears_full_reset_and_roundtrips_limits_json() {
    let key = "ut-agy-3p";
    forget(key);

    // Primary Gemini + third-party Claude/GPT in standard order, including 3p-* ids and ISO reset times.
    observe_agy(
        key,
        &json!({
            "command": {"data": {"groups": [
                {"name": "Gemini Models", "buckets": [
                    {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.113, "reset_time": "2027-01-04T23:12:31Z"},
                    {"id": "gemini-5h", "window": "5h", "remaining_fraction": 0.939, "reset_time": "2027-01-01T04:28:05Z"}
                ]},
                {"name": "Claude and GPT models", "buckets": [
                    {"id": "3p-weekly", "window": "weekly", "remaining_fraction": 0.704, "reset_time": "2027-01-05T10:00:00Z"},
                    {"id": "3p-5h", "window": "5h", "remaining_fraction": 0.452, "reset_time": "2027-01-01T02:15:00Z"}
                ]}
            ]}}
        }),
    );
    let u = usage_json(key);
    assert_eq!(u["weekly_remaining_pct"], json!(11));
    assert_eq!(u["short_remaining_pct"], json!(94));
    assert_eq!(u["third_party_weekly_remaining_pct"], json!(70));
    assert_eq!(u["third_party_weekly_resets_at"], json!(parse_iso8601_ts("2027-01-05T10:00:00Z").unwrap()));
    assert_eq!(u["third_party_short_remaining_pct"], json!(45));
    assert_eq!(u["third_party_short_resets_at"], json!(parse_iso8601_ts("2027-01-01T02:15:00Z").unwrap()));

    // Round-trip through limits.json (keep -> forget -> open).
    let state = std::env::temp_dir().join(format!("lico_limits_3p_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&state).unwrap();
    open(&state);
    keep();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(state.join("limits.json")).unwrap()).unwrap();
    assert_eq!(saved[key]["third_party_weekly_remaining_pct"], json!(70));
    assert_eq!(saved[key]["third_party_short_remaining_pct"], json!(45));
    forget(key);
    assert_eq!(usage_json(key), Value::Null);
    open(&state);
    let restored = usage_json(key);
    assert_eq!(restored["third_party_weekly_remaining_pct"], json!(70));
    assert_eq!(restored["third_party_weekly_resets_at"], json!(parse_iso8601_ts("2027-01-05T10:00:00Z").unwrap()));
    assert_eq!(restored["third_party_short_remaining_pct"], json!(45));
    assert_eq!(restored["third_party_short_resets_at"], json!(parse_iso8601_ts("2027-01-01T02:15:00Z").unwrap()));
    *KEPT.lock().unwrap() = None;
    std::fs::remove_dir_all(&state).unwrap();

    // Reversed order + full 100% bucket omitting reset_time clears obsolete past reset timestamp.
    observe_agy(
        key,
        &json!({
            "command": {"data": {"groups": [
                {"name": "Claude and GPT models", "buckets": [
                    {"id": "3p-weekly", "window": "weekly", "remaining_fraction": 1},
                    {"id": "3p-5h", "window": "5h", "remaining_fraction": 1}
                ]},
                {"name": "Gemini Models", "buckets": [
                    {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.50, "reset_time": "2027-01-04T23:12:31Z"}
                ]}
            ]}}
        }),
    );
    let u2 = usage_json(key);
    assert_eq!(u2["weekly_remaining_pct"], json!(50));
    assert_eq!(u2["third_party_weekly_remaining_pct"], json!(100));
    assert_eq!(u2["third_party_short_remaining_pct"], json!(100));
    assert!(u2.get("third_party_weekly_resets_at").is_none());
    assert!(u2.get("third_party_short_resets_at").is_none());

    // Third-party-only entry counts as having data.
    let tp_only = "ut-agy-3p-only";
    forget(tp_only);
    observe_agy(
        tp_only,
        &json!({"command": {"data": {"groups": [{"name": "Sonnet Pool", "buckets": [{"id": "x-5h", "window": "5h", "remaining_fraction": 0.33}]}]}}}),
    );
    assert_eq!(usage_json(tp_only)["short_remaining_pct"], json!(33));
    forget(tp_only);
    forget(key);
}

use super::*;
use crate::handoff::Scratch;
use lico_os::unix::fs::PermissionsExt;
use std::path::PathBuf;

fn write_fake_codex(dir: &std::path::Path, outcome: &str, before_credits: u32, after_credits: u32, used_after: u32) -> PathBuf {
    let script = dir.join(format!("fake_codex_{outcome}_{before_credits}_{after_credits}.sh"));
    let body = format!(
        r#"#!/bin/sh
out="{outcome}"
before={before_credits}
after={after_credits}
used_after={used_after}
consumed=0
log_file="$(dirname "$0")/rpc_{outcome}.log"
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$log_file"
  case "$line" in
    *'"method":"initialize"'*|*'"method": "initialize"'*)
      printf '%s\n' '{{"id":1,"result":{{"userAgent":"fake-codex"}}}}'
      ;;
    *'"method":"initialized"'*|*'"method": "initialized"'*)
      ;;
    *'"method":"account/rateLimitResetCredit/consume"'*|*'"method": "account/rateLimitResetCredit/consume"'*)
      consumed=1
      printf '{{"id":2,"result":{{"outcome":"%s"}}}}\n' "$out"
      ;;
    *'"method":"account/rateLimits/read"'*|*'"method": "account/rateLimits/read"'*)
      id=2
      count=$before
      used=90
      if [ "$consumed" -eq 1 ]; then
        id=3
        count=$after
        used=$used_after
      fi
      if [ "$count" -gt 0 ]; then
        credits='[{{"id":"cr-next","status":"available","expiresAt":1800000000}}]'
      else
        credits='[]'
      fi
      printf '{{"id":%d,"result":{{"rateLimits":{{"primary":{{"usedPercent":%d,"windowDurationMins":300,"resetsAt":1800000000}}}},"rateLimitResetCredits":{{"availableCount":%d,"credits":%s}}}}}}\n' "$id" "$used" "$count" "$credits"
      ;;
  esac
done
"#
    );
    std::fs::write(&script, body).unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&script, perms).unwrap();
    script
}

#[test]
fn valid_checks_required_provider_and_rejects_bad_fields() {
    let ok_refresh = json!({"op": "quota.refresh", "provider": "codex", "account": "a1"}).as_object().unwrap().clone();
    assert!(valid("quota.refresh", &ok_refresh));

    let bad_extra = json!({"op": "quota.refresh", "provider": "codex", "credit_id": "x"}).as_object().unwrap().clone();
    assert!(!valid("quota.refresh", &bad_extra));

    let bad_provider = json!({"op": "quota.reset", "provider": "local"}).as_object().unwrap().clone();
    assert!(!valid("quota.reset", &bad_provider));

    let bad_credit = json!({"op": "quota.reset", "provider": "codex", "credit_id": "bad\nid"}).as_object().unwrap().clone();
    assert!(!valid("quota.reset", &bad_credit));

    let too_long = "c".repeat(MAX_CREDIT_ID_BYTES + 1);
    let bad_len = json!({"op": "quota.reset", "provider": "codex", "credit_id": too_long}).as_object().unwrap().clone();
    assert!(!valid("quota.reset", &bad_len));

    let ok_reset = json!({"op": "quota.reset", "provider": "codex", "credit_id": "cr-1"}).as_object().unwrap().clone();
    assert!(valid("quota.reset", &ok_reset));
}

#[test]
fn refresh_and_reset_codex_all_four_outcomes_and_reread_quota() {
    static SPAWNER: std::sync::Once = std::sync::Once::new();
    SPAWNER.call_once(lico_procs::init_spawner);
    for (outcome, after_credits, used_after, rem_after) in [
        ("reset", 1, 0, 100),
        ("alreadyRedeemed", 1, 90, 10),
        ("nothingToReset", 2, 0, 100),
        ("noCredit", 0, 90, 10),
    ] {
        let scratch = Scratch::new(&format!("quota_ops_{outcome}"));
        let mut cfg = crate::test_shared::config(&scratch.0);
        cfg.codex = write_fake_codex(&scratch.0, outcome, 2, after_credits, used_after);
        cfg.codex_args = vec!["app-server".into()];
        let shared = Arc::new(crate::test_shared::shared_with(cfg));
        let acct = crate::accounts::of(&shared).lock().unwrap().create("codex", "Work").unwrap();
        crate::quota::forget(&acct.id);

        let ref_req = json!({"op": "quota.refresh", "provider": "codex", "account": acct.id}).as_object().unwrap().clone();
        let ref_rep = refresh_op(&shared, &ref_req).unwrap();
        let ref_entry = ref_rep["limits"].as_array().unwrap().iter().find(|e| e["account"] == acct.id).unwrap();
        assert_eq!(ref_entry["usage"]["short_remaining_pct"], json!(10));
        assert_eq!(ref_entry["usage"]["reset_credits_available"], json!(2));
        assert_eq!(ref_entry["usage"]["reset_credits_next_id"], json!("cr-next"));
        assert_eq!(ref_entry["usage"]["reset_credits_can_consume"], json!(true));

        let rst_req = json!({"op": "quota.reset", "provider": "codex", "account": acct.id, "credit_id": "cr-next"}).as_object().unwrap().clone();
        let rst_rep = reset_op(&shared, &rst_req).unwrap();
        assert_eq!(rst_rep["outcome"], json!(outcome));
        let rst_entry = rst_rep["limits"].as_array().unwrap().iter().find(|e| e["account"] == acct.id).unwrap();
        assert_eq!(rst_entry["usage"]["short_remaining_pct"], json!(rem_after));
        assert_eq!(rst_entry["usage"]["reset_credits_available"], json!(after_credits));
        assert_eq!(rst_entry["usage"]["reset_credits_can_consume"], json!(true));
        if after_credits == 0 {
            assert!(rst_entry["usage"].get("reset_credits_next_id").is_none());
        }

        // Verify exact wire protocol: excludeResetCreditDetails:false, idempotencyKey present, creditId forwarded.
        let rpc_log = std::fs::read_to_string(scratch.0.join(format!("rpc_{outcome}.log"))).unwrap();
        assert!(rpc_log.contains("\"excludeResetCreditDetails\":false"), "{rpc_log}");
        assert!(rpc_log.contains("\"account/rateLimitResetCredit/consume\""), "{rpc_log}");
        assert!(rpc_log.contains("\"idempotencyKey\":"), "{rpc_log}");
        assert!(rpc_log.contains("\"creditId\":\"cr-next\""), "{rpc_log}");

        crate::quota::forget(&acct.id);
    }
}

#[test]
fn reset_rejects_agy_claude_and_mismatched_accounts_while_refresh_handles_claude() {
    let scratch = Scratch::new("quota_ops_unsupported");
    let shared = crate::test_shared::shared(&scratch.0);
    let claude_acct = crate::accounts::of(&shared).lock().unwrap().create("claude", "Main").unwrap();
    let agy_acct = crate::accounts::of(&shared).lock().unwrap().create("agy", "Gemini").unwrap();

    assert_eq!(
        reset_op(&shared, json!({"op": "quota.reset", "provider": "claude", "account": claude_acct.id}).as_object().unwrap()),
        Err("provider_reset_unsupported")
    );
    assert_eq!(
        reset_op(&shared, json!({"op": "quota.reset", "provider": "agy", "account": agy_acct.id}).as_object().unwrap()),
        Err("provider_reset_unsupported")
    );
    assert_eq!(
        reset_op(&shared, json!({"op": "quota.reset", "provider": "codex", "account": claude_acct.id}).as_object().unwrap()),
        Err("unknown_account")
    );
    assert_eq!(
        refresh_op(&shared, json!({"op": "quota.refresh", "provider": "codex", "account": "missing"}).as_object().unwrap()),
        Err("unknown_account")
    );

    let claude_ref = refresh_op(&shared, json!({"op": "quota.refresh", "provider": "claude", "account": claude_acct.id}).as_object().unwrap()).unwrap();
    assert!(claude_ref["limits"].is_array());
}

#[test]
fn uuid_v4_has_standard_format_and_version_variant_bits() {
    let u = uuid_v4();
    let parts: Vec<&str> = u.split('-').collect();
    assert_eq!(parts.len(), 5);
    assert_eq!(parts.iter().map(|p| p.len()).collect::<Vec<_>>(), vec![8, 4, 4, 4, 12]);
    assert!(parts[2].starts_with('4'));
    let v = parts[3].chars().next().unwrap();
    assert!(matches!(v, '8' | '9' | 'a' | 'b'));
}

#[test]
fn needs_bg_refresh_enforces_freshness_completeness_cooldown_and_claude_noop() {
    use lico_host_guard::quota::QuotaEntry;
    let now = 10_000u64;
    let interval = BG_INTERVAL_SECS;

    // 1. Fresh complete entry (< 15m) -> false (zero wasted traffic)
    let codex_complete = QuotaEntry {
        short_remaining_pct: Some(80),
        reset_credits_available: Some(2),
        updated_at: now - 60,
        ..Default::default()
    };
    assert!(!needs_bg_refresh("codex", Some(&codex_complete), now, None, interval));
    let agy_complete = QuotaEntry {
        short_remaining_pct: Some(90),
        third_party_weekly_remaining_pct: Some(70),
        updated_at: now - (interval - 1),
        ..Default::default()
    };
    assert!(!needs_bg_refresh("agy", Some(&agy_complete), now, None, interval));

    // 2. Stale entry (>= 15m) -> true (unless cooldown active)
    let stale_codex = QuotaEntry { updated_at: now - interval, ..codex_complete.clone() };
    assert!(needs_bg_refresh("codex", Some(&stale_codex), now, None, interval));
    assert!(!needs_bg_refresh("codex", Some(&stale_codex), now, Some(now - 10), interval));
    assert!(needs_bg_refresh("codex", Some(&stale_codex), now, Some(now - interval), interval));

    // 3. Missing entry -> true (unless cooldown active)
    assert!(needs_bg_refresh("codex", None, now, None, interval));
    assert!(needs_bg_refresh("agy", None, now, None, interval));
    assert!(!needs_bg_refresh("codex", None, now, Some(now - 30), interval));

    // 4. Codex missing reset_credits_available -> true once, then false during 15m cooldown
    let codex_no_credits = QuotaEntry {
        short_remaining_pct: Some(50),
        reset_credits_available: None,
        updated_at: now - 30,
        ..Default::default()
    };
    assert!(needs_bg_refresh("codex", Some(&codex_no_credits), now, None, interval));
    assert!(!needs_bg_refresh("codex", Some(&codex_no_credits), now, Some(now - 1), interval));
    assert!(needs_bg_refresh("codex", Some(&codex_no_credits), now, Some(now - interval), interval));

    // 5. Agy missing third_party_* -> true once, then false during 15m cooldown
    let agy_no_tp = QuotaEntry {
        short_remaining_pct: Some(95),
        third_party_short_remaining_pct: None,
        third_party_weekly_remaining_pct: None,
        updated_at: now - 30,
        ..Default::default()
    };
    assert!(needs_bg_refresh("agy", Some(&agy_no_tp), now, None, interval));
    assert!(!needs_bg_refresh("agy", Some(&agy_no_tp), now, Some(now - 1), interval));
    let agy_short_tp_only = QuotaEntry { third_party_short_remaining_pct: Some(60), ..agy_no_tp };
    assert!(!needs_bg_refresh("agy", Some(&agy_short_tp_only), now, None, interval));

    // 6. Claude -> always false (passive observation only)
    assert!(!needs_bg_refresh("claude", None, now, None, interval));
    assert!(!needs_bg_refresh("claude", Some(&QuotaEntry { updated_at: 0, ..Default::default() }), now, None, interval));
}

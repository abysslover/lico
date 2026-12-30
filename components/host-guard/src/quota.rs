//! Per-account provider rate-limit / weekly quota telemetry (`M04-P03`).
//!
//! Captures structured quota snapshots reported by official provider streams:
//! - Codex app-server: `account/rateLimits/read` responses and `account/rateLimits/updated` notifications
//!   (`RateLimitSnapshot` `primary` / `secondary` `usedPercent`, `windowDurationMins`, `resetsAt`).
//! - Claude Code CLI (`stream-json`): `rate_limit_event` (`rate_limit_info` nested `seven_day` / `five_hour`
//!   or flat `rateLimitType` + `utilization` / `status` + `resetsAt`).
//!
//! Unknown is never reported as zero: `usage_json` returns `Value::Null` until a provider actually reports
//! at least one rate-limit window for that account.

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use lico_os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use lico_util::time::parse_iso8601_ts;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuotaEntry {
    pub weekly_remaining_pct: Option<u8>,
    pub weekly_resets_at: Option<u64>,
    pub short_remaining_pct: Option<u8>,
    pub short_resets_at: Option<u64>,
    pub updated_at: u64,
}

fn store() -> &'static Mutex<HashMap<String, QuotaEntry>> {
    static STORE: OnceLock<Mutex<HashMap<String, QuotaEntry>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Key under which a session's provider quota is tracked (`account` ID when bound, or a per-provider
/// unbound slot when running against the host's default provider home).
pub fn session_key(provider: &str, account: Option<&str>) -> String {
    match account.filter(|a| !a.is_empty()) {
        Some(id) => id.to_string(),
        None if matches!(provider, "claude" | "codex" | "agy") => format!("__unbound_{provider}__"),
        None => String::new(),
    }
}

/// Clear stored telemetry when an account is removed.
pub fn forget(account: &str) {
    if !account.is_empty() {
        store().lock().unwrap_or_else(|e| e.into_inner()).remove(account);
    }
}

/// Cloned quota telemetry snapshot for `key` (`None` when unreported or both windows are unknown).
pub fn entry(key: &str) -> Option<QuotaEntry> {
    if key.is_empty() {
        return None;
    }
    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let item = guard.get(key)?;
    (item.weekly_remaining_pct.is_some() || item.short_remaining_pct.is_some()).then(|| item.clone())
}

/// Snapshot of all tracked quota entries (`key -> QuotaEntry`) that have at least one reported window.
pub fn entries_snapshot() -> HashMap<String, QuotaEntry> {
    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    guard
        .iter()
        .filter(|(_, e)| e.weekly_remaining_pct.is_some() || e.short_remaining_pct.is_some())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Protocol JSON for `account.list` `usage` and `status` `account_usage`; `Value::Null` when unreported.
pub fn usage_json(key: &str) -> Value {
    if key.is_empty() {
        return Value::Null;
    }
    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let Some(entry) = guard.get(key) else { return Value::Null };
    if entry.weekly_remaining_pct.is_none() && entry.short_remaining_pct.is_none() {
        return Value::Null;
    }
    let mut map = Map::new();
    map.insert("updated_at".into(), json!(entry.updated_at));
    if let Some(w) = entry.weekly_remaining_pct {
        map.insert("weekly_remaining_pct".into(), json!(w));
    }
    if let Some(r) = entry.weekly_resets_at {
        map.insert("weekly_resets_at".into(), json!(r));
    }
    if let Some(s) = entry.short_remaining_pct {
        map.insert("short_remaining_pct".into(), json!(s));
    }
    if let Some(r) = entry.short_resets_at {
        map.insert("short_resets_at".into(), json!(r));
    }
    Value::Object(map)
}

fn remaining_from_used_pct(used: i64) -> u8 {
    (100_i64.saturating_sub(used)).clamp(0, 100) as u8
}

fn reset_ts(obj: &Value) -> Option<u64> {
    let raw = obj.get("resetsAt").or_else(|| obj.get("resets_at"))?;
    if let Some(n) = raw.as_i64() {
        return (n > 0).then_some(n as u64);
    }
    if let Some(f) = raw.as_f64() {
        if f.is_finite() && f > 0.0 {
            return Some(f.round() as u64);
        }
    }
    raw.as_str().and_then(parse_iso8601_ts)
}

/// Record a Codex `GetAccountRateLimitsResponse` result or `AccountRateLimitsUpdatedNotification` params.
pub fn observe_codex(key: &str, payload: &Value) {
    if key.is_empty() {
        return;
    }
    let snap = payload
        .get("rateLimits")
        .filter(|v| v.get("primary").is_some() || v.get("secondary").is_some())
        .or_else(|| payload.pointer("/rateLimitsByLimitId/codex"))
        .unwrap_or_else(|| payload.get("rateLimits").unwrap_or(payload));

    let mut weekly: Option<(u8, Option<u64>)> = None;
    let mut short: Option<(u8, Option<u64>)> = None;

    for (slot, default_weekly) in [("primary", false), ("secondary", true)] {
        let Some(win) = snap.get(slot).filter(|v| v.is_object()) else { continue };
        let Some(used) = win.get("usedPercent").and_then(Value::as_i64) else { continue };
        let rem = remaining_from_used_pct(used);
        let resets = reset_ts(win);
        let mins = win.get("windowDurationMins").and_then(Value::as_i64);
        let is_weekly = match mins {
            Some(m) if m >= 1440 => true,
            Some(m) if m > 0 => false,
            _ => default_weekly,
        };
        if is_weekly {
            weekly = Some((rem, resets));
        } else {
            short = Some((rem, resets));
        }
    }

    if weekly.is_none() && short.is_none() {
        return;
    }
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.entry(key.to_string()).or_default();
    if let Some((rem, resets)) = weekly {
        entry.weekly_remaining_pct = Some(rem);
        if resets.is_some() {
            entry.weekly_resets_at = resets;
        }
    }
    if let Some((rem, resets)) = short {
        entry.short_remaining_pct = Some(rem);
        if resets.is_some() {
            entry.short_resets_at = resets;
        }
    }
    entry.updated_at = now_secs();
}

fn claude_window_remaining(win: &Value) -> Option<u8> {
    if let Some(u) = win.get("utilization") {
        if let Some(i) = u.as_i64() {
            return Some(remaining_from_used_pct(i));
        }
        if let Some(f) = u.as_f64() {
            if f.is_finite() {
                let used = if f <= 1.0 { (f * 100.0).round() as i64 } else { f.round() as i64 };
                return Some(remaining_from_used_pct(used));
            }
        }
    }
    if win.get("status").and_then(Value::as_str) == Some("rejected") {
        return Some(0);
    }
    None
}

/// Record a Claude Code `rate_limit_event` message.
pub fn observe_claude(key: &str, message: &Value) {
    if key.is_empty() {
        return;
    }
    let info = message.get("rate_limit_info").unwrap_or(message);
    let mut weekly: Option<(u8, Option<u64>)> = None;
    let mut short: Option<(u8, Option<u64>)> = None;

    for wkey in ["seven_day", "seven_day_sonnet", "seven_day_opus"] {
        if let Some(win) = info.get(wkey).filter(|v| v.is_object()) {
            if let Some(rem) = claude_window_remaining(win) {
                weekly = Some((rem, reset_ts(win)));
                break;
            }
        }
    }
    if let Some(win) = info.get("five_hour").filter(|v| v.is_object()) {
        if let Some(rem) = claude_window_remaining(win) {
            short = Some((rem, reset_ts(win)));
        }
    }

    if let Some(kind) = info.get("rateLimitType").or_else(|| info.get("rate_limit_type")).and_then(Value::as_str) {
        if let Some(rem) = claude_window_remaining(info) {
            if kind.starts_with("seven_day") {
                weekly = Some((rem, reset_ts(info)));
            } else if kind.starts_with("five_hour") {
                short = Some((rem, reset_ts(info)));
            }
        }
    }

    if weekly.is_none() && short.is_none() {
        return;
    }
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.entry(key.to_string()).or_default();
    if let Some((rem, resets)) = weekly {
        entry.weekly_remaining_pct = Some(rem);
        if resets.is_some() {
            entry.weekly_resets_at = resets;
        }
    }
    if let Some((rem, resets)) = short {
        entry.short_remaining_pct = Some(rem);
        if resets.is_some() {
            entry.short_resets_at = resets;
        }
    }
    entry.updated_at = now_secs();
}

fn claude_usage_pct_remaining(win: &Value) -> Option<u8> {
    let u = win.get("utilization")?;
    if let Some(i) = u.as_i64() {
        return Some(remaining_from_used_pct(i));
    }
    if let Some(f) = u.as_f64() {
        if f.is_finite() {
            return Some(remaining_from_used_pct(f.round() as i64));
        }
    }
    None
}

/// Record a Claude Code `control_request` `get_usage` response (`rate_limits` uses `0..100` `utilization` and ISO-8601 `resets_at`).
pub fn observe_claude_usage(key: &str, payload: &Value) {
    if key.is_empty() {
        return;
    }
    let limits = payload.get("rate_limits").unwrap_or(payload);
    if !limits.is_object() {
        return;
    }
    let mut weekly: Option<(u8, Option<u64>)> = None;
    let mut short: Option<(u8, Option<u64>)> = None;

    for wkey in ["seven_day", "seven_day_sonnet", "seven_day_opus", "seven_day_oauth_apps"] {
        if let Some(win) = limits.get(wkey).filter(|v| v.is_object()) {
            if let Some(rem) = claude_usage_pct_remaining(win) {
                weekly = Some((rem, reset_ts(win)));
                break;
            }
        }
    }
    if weekly.is_none() {
        for item in limits.get("model_scoped").and_then(Value::as_array).into_iter().flatten() {
            if let Some(rem) = claude_usage_pct_remaining(item) {
                weekly = Some((rem, reset_ts(item)));
                break;
            }
        }
    }
    if let Some(win) = limits.get("five_hour").filter(|v| v.is_object()) {
        if let Some(rem) = claude_usage_pct_remaining(win) {
            short = Some((rem, reset_ts(win)));
        }
    }

    put(key, weekly, short);
}

type Window = Option<(u8, Option<u64>)>;

/// What a program said of its two windows; one it said nothing of stays as it was.
fn put(key: &str, weekly: Window, short: Window) {
    if weekly.is_none() && short.is_none() {
        return;
    }
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.entry(key.to_string()).or_default();
    if let Some((rem, resets)) = weekly {
        entry.weekly_remaining_pct = Some(rem);
        if resets.is_some() {
            entry.weekly_resets_at = resets;
        }
    }
    if let Some((rem, resets)) = short {
        entry.short_remaining_pct = Some(rem);
        if resets.is_some() {
            entry.short_resets_at = resets;
        }
    }
    entry.updated_at = now_secs();
}

/// Record what `agy usage --json` said (M31-P16): groups of models with a window of a week and one of five hours each. The first group is agy's own models (Gemini), which a conversation
/// uses unless the person chose another.
pub fn observe_agy(key: &str, payload: &Value) {
    let buckets = payload["command"]["data"]["groups"][0]["buckets"].as_array();
    let window = |name: &str| {
        let bucket = buckets?.iter().find(|b| b["window"] == name && b["disabled"] != true)?;
        let left = bucket["remaining_fraction"].as_f64().filter(|f| f.is_finite())?;
        Some(((left * 100.0).round().clamp(0.0, 100.0) as u8, bucket["reset_time"].as_str().and_then(parse_iso8601_ts)))
    };
    if !key.is_empty() {
        put(key, window("weekly"), window("5h"));
    }
}

/// Where the limits are kept over the end of the host, and what was last written there.
static KEPT: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

/// What the host before this one knew, from `limits.json` of its state folder (percentages and times, nothing of a sign-in), so that the window says it from its first moment on.
pub fn open(state: &Path) {
    let path = state.join("limits.json");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let known: HashMap<String, Value> = serde_json::from_str(&text).unwrap_or_default();
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    for (key, said) in known {
        let pct = |name: &str| said[name].as_u64().map(|n| n.min(100) as u8);
        let entry = QuotaEntry { weekly_remaining_pct: pct("weekly_remaining_pct"), weekly_resets_at: said["weekly_resets_at"].as_u64(), short_remaining_pct: pct("short_remaining_pct"), short_resets_at: said["short_resets_at"].as_u64(), updated_at: said["updated_at"].as_u64().unwrap_or(0) };
        guard.entry(key).or_insert(entry);
    }
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Some((path, text));
}

/// Writes what is known when it changed since the last time (the host calls this about once a second).
pub fn keep() {
    let keys: Vec<String> = store().lock().unwrap_or_else(|e| e.into_inner()).keys().cloned().collect();
    let all: std::collections::BTreeMap<String, Value> = keys.into_iter().map(|key| (key.clone(), usage_json(&key))).filter(|(_, said)| !said.is_null()).collect();
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let Some((path, last)) = kept.as_mut() else { return };
    let text = json!(all).to_string();
    if text != *last && !(all.is_empty() && last.is_empty()) {
        let part = path.with_extension("part");
        let written = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&part).and_then(|mut file| file.write_all(text.as_bytes()));
        if written.and_then(|()| std::fs::rename(&part, &*path)).is_ok() {
            *last = text;
        }
    }
}

#[cfg(test)]
mod tests {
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
}

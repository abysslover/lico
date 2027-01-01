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
    pub third_party_weekly_remaining_pct: Option<u8>,
    pub third_party_weekly_resets_at: Option<u64>,
    pub third_party_short_remaining_pct: Option<u8>,
    pub third_party_short_resets_at: Option<u64>,
    pub reset_credits_available: Option<u32>,
    pub reset_credits_claimable: Option<u32>,
    pub reset_credits_next_id: Option<String>,
    pub reset_credits_expires_at: Option<u64>,
    pub reset_credits_can_consume: bool,
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ResetCredits {
    available: u32,
    claimable: Option<u32>,
    next_id: Option<String>,
    expires_at: Option<u64>,
    can_consume: bool,
}

fn has_data(entry: &QuotaEntry) -> bool {
    entry.weekly_remaining_pct.is_some()
        || entry.short_remaining_pct.is_some()
        || entry.third_party_weekly_remaining_pct.is_some()
        || entry.third_party_short_remaining_pct.is_some()
        || entry.reset_credits_available.is_some()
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

/// Cloned quota telemetry snapshot for `key` (`None` when unreported or no windows/credits are known).
pub fn entry(key: &str) -> Option<QuotaEntry> {
    if key.is_empty() {
        return None;
    }
    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let item = guard.get(key)?;
    has_data(item).then(|| item.clone())
}

/// Snapshot of all tracked quota entries (`key -> QuotaEntry`) that have at least one reported window or reset credit count.
pub fn entries_snapshot() -> HashMap<String, QuotaEntry> {
    let guard = store().lock().unwrap_or_else(|e| e.into_inner());
    guard
        .iter()
        .filter(|(_, e)| has_data(e))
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
    if !has_data(entry) {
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
    if let Some(w) = entry.third_party_weekly_remaining_pct {
        map.insert("third_party_weekly_remaining_pct".into(), json!(w));
    }
    if let Some(r) = entry.third_party_weekly_resets_at {
        map.insert("third_party_weekly_resets_at".into(), json!(r));
    }
    if let Some(s) = entry.third_party_short_remaining_pct {
        map.insert("third_party_short_remaining_pct".into(), json!(s));
    }
    if let Some(r) = entry.third_party_short_resets_at {
        map.insert("third_party_short_resets_at".into(), json!(r));
    }
    if entry.reset_credits_available.is_some() || entry.reset_credits_can_consume {
        if let Some(a) = entry.reset_credits_available {
            map.insert("reset_credits_available".into(), json!(a));
        }
        if let Some(c) = entry.reset_credits_claimable {
            map.insert("reset_credits_claimable".into(), json!(c));
        }
        if let Some(id) = &entry.reset_credits_next_id {
            map.insert("reset_credits_next_id".into(), json!(id));
        }
        if let Some(ts) = entry.reset_credits_expires_at {
            map.insert("reset_credits_expires_at".into(), json!(ts));
        }
        map.insert("reset_credits_can_consume".into(), json!(entry.reset_credits_can_consume));
    }
    Value::Object(map)
}

fn remaining_from_used_pct(used: i64) -> u8 {
    (100_i64.saturating_sub(used)).clamp(0, 100) as u8
}

fn parse_ts_value(raw: &Value) -> Option<u64> {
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

fn reset_ts(obj: &Value) -> Option<u64> {
    parse_ts_value(obj.get("resetsAt").or_else(|| obj.get("resets_at"))?)
}

fn parse_codex_reset_credits(payload: &Value) -> Option<ResetCredits> {
    let obj = payload.get("rateLimitResetCredits")?.as_object()?;
    let credits_arr = obj.get("credits").and_then(Value::as_array);
    let available = if let Some(n) = obj.get("availableCount").and_then(Value::as_u64) {
        n.min(u32::MAX as u64) as u32
    } else if let Some(arr) = credits_arr {
        arr.iter().filter(|c| c.get("status").and_then(Value::as_str) == Some("available")).count().min(u32::MAX as usize) as u32
    } else {
        return None;
    };
    let mut next_id = None;
    let mut expires_at: Option<u64> = None;
    if let Some(arr) = credits_arr {
        for item in arr.iter().filter(|c| c.get("status").and_then(Value::as_str) == Some("available")) {
            if next_id.is_none() {
                next_id = item.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
            }
            if let Some(ts) = item.get("expiresAt").and_then(parse_ts_value) {
                expires_at = Some(expires_at.map_or(ts, |prev| prev.min(ts)));
            }
        }
    }
    Some(ResetCredits { available, claimable: Some(available), next_id, expires_at, can_consume: true })
}

fn parse_agy_banked_resets(payload: &Value) -> Option<ResetCredits> {
    let items = payload.get("command")?.get("data")?.get("banked_resets")?.as_array()?;
    let available = items.len().min(u32::MAX as usize) as u32;
    let mut claimable = 0_u32;
    let mut next_id = None;
    let mut claimable_expires: Option<u64> = None;
    let mut any_expires: Option<u64> = None;
    for item in items {
        let exp = item.get("expire_time").and_then(parse_ts_value);
        if let Some(ts) = exp {
            any_expires = Some(any_expires.map_or(ts, |prev| prev.min(ts)));
        }
        if item.get("claimable").and_then(Value::as_bool) == Some(true) {
            claimable = claimable.saturating_add(1);
            if next_id.is_none() {
                next_id = item.get("reset_id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
            }
            if let Some(ts) = exp {
                claimable_expires = Some(claimable_expires.map_or(ts, |prev| prev.min(ts)));
            }
        }
    }
    Some(ResetCredits { available, claimable: Some(claimable), next_id, expires_at: claimable_expires.or(any_expires), can_consume: false })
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

    let credits = parse_codex_reset_credits(payload);
    put_with_credits(key, weekly, short, credits);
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

    let credits = payload
        .pointer("/cedar_ember/resets_left_total")
        .or_else(|| limits.pointer("/cedar_ember/resets_left_total"))
        .or_else(|| payload.get("resets_left_total"))
        .or_else(|| limits.get("resets_left_total"))
        .and_then(Value::as_u64)
        .map(|n| ResetCredits { available: n.min(u32::MAX as u64) as u32, claimable: None, next_id: None, expires_at: None, can_consume: false });

    put_with_credits(key, weekly, short, credits);
}

type Window = Option<(u8, Option<u64>)>;

/// What a program said of its two windows; one it said nothing of stays as it was.
#[cfg(test)]
fn put(key: &str, weekly: Window, short: Window) {
    put_with_credits(key, weekly, short, None);
}

fn apply_credits(entry: &mut QuotaEntry, credits: Option<ResetCredits>) {
    if let Some(c) = credits {
        entry.reset_credits_available = Some(c.available);
        entry.reset_credits_claimable = c.claimable;
        entry.reset_credits_next_id = c.next_id;
        entry.reset_credits_expires_at = c.expires_at;
        entry.reset_credits_can_consume = c.can_consume;
    }
}

fn put_with_credits(key: &str, weekly: Window, short: Window, credits: Option<ResetCredits>) {
    if weekly.is_none() && short.is_none() && credits.is_none() {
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
    apply_credits(entry, credits);
    entry.updated_at = now_secs();
}

fn extract_agy_group(group: &Value) -> (Window, Window) {
    let buckets = group["buckets"].as_array();
    let win = |name: &str| {
        let b = buckets?.iter().find(|b| b["window"] == name && b["disabled"] != true)?;
        let left = b["remaining_fraction"].as_f64().filter(|f| f.is_finite())?;
        Some(((left * 100.0).round().clamp(0.0, 100.0) as u8, b["reset_time"].as_str().and_then(parse_iso8601_ts)))
    };
    (win("weekly"), win("5h"))
}

fn is_agy_third_party_group(group: &Value) -> bool {
    let has_3p_id = group["buckets"].as_array().is_some_and(|bs| {
        bs.iter().any(|b| b["id"].as_str().is_some_and(|id| id.starts_with("3p-")))
    });
    if has_3p_id {
        return true;
    }
    let name = group["name"].as_str().unwrap_or("").to_ascii_lowercase();
    ["claude", "gpt", "third", "sonnet", "opus"].iter().any(|needle| name.contains(needle))
}

fn apply_agy_window(pct: &mut Option<u8>, resets_at: &mut Option<u64>, win: Window) {
    if let Some((rem, resets)) = win {
        *pct = Some(rem);
        if resets.is_some() {
            *resets_at = resets;
        } else if rem == 100 {
            *resets_at = None;
        }
    }
}

/// Record what `agy usage --json` said (M31-P16, M33-P105): both the primary Gemini group and the third-party (Claude / GPT / `3p-*`) group, each with weekly and 5h windows, plus banked resets.
pub fn observe_agy(key: &str, payload: &Value) {
    let (mut weekly, mut short, mut tp_weekly, mut tp_short) = (None, None, None, None);
    if let Some(groups) = payload["command"]["data"]["groups"].as_array() {
        let tp_idx = groups.iter().position(is_agy_third_party_group).or_else(|| (groups.len() > 1).then_some(1));
        let primary_idx = (0..groups.len()).find(|&i| Some(i) != tp_idx).or_else(|| (!groups.is_empty()).then_some(0));
        if let Some(i) = primary_idx {
            (weekly, short) = extract_agy_group(&groups[i]);
        }
        if let Some(i) = tp_idx.filter(|&i| Some(i) != primary_idx) {
            (tp_weekly, tp_short) = extract_agy_group(&groups[i]);
        }
    }
    let credits = parse_agy_banked_resets(payload);
    if key.is_empty() || (weekly.is_none() && short.is_none() && tp_weekly.is_none() && tp_short.is_none() && credits.is_none()) {
        return;
    }
    let mut guard = store().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.entry(key.to_string()).or_default();
    apply_agy_window(&mut entry.weekly_remaining_pct, &mut entry.weekly_resets_at, weekly);
    apply_agy_window(&mut entry.short_remaining_pct, &mut entry.short_resets_at, short);
    apply_agy_window(&mut entry.third_party_weekly_remaining_pct, &mut entry.third_party_weekly_resets_at, tp_weekly);
    apply_agy_window(&mut entry.third_party_short_remaining_pct, &mut entry.third_party_short_resets_at, tp_short);
    apply_credits(entry, credits);
    entry.updated_at = now_secs();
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
        let u32_opt = |name: &str| said[name].as_u64().map(|n| n.min(u32::MAX as u64) as u32);
        let entry = QuotaEntry {
            weekly_remaining_pct: pct("weekly_remaining_pct"),
            weekly_resets_at: said["weekly_resets_at"].as_u64(),
            short_remaining_pct: pct("short_remaining_pct"),
            short_resets_at: said["short_resets_at"].as_u64(),
            third_party_weekly_remaining_pct: pct("third_party_weekly_remaining_pct"),
            third_party_weekly_resets_at: said["third_party_weekly_resets_at"].as_u64(),
            third_party_short_remaining_pct: pct("third_party_short_remaining_pct"),
            third_party_short_resets_at: said["third_party_short_resets_at"].as_u64(),
            reset_credits_available: u32_opt("reset_credits_available"),
            reset_credits_claimable: u32_opt("reset_credits_claimable"),
            reset_credits_next_id: said["reset_credits_next_id"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
            reset_credits_expires_at: said["reset_credits_expires_at"].as_u64(),
            reset_credits_can_consume: said["reset_credits_can_consume"].as_bool().unwrap_or(false),
            updated_at: said["updated_at"].as_u64().unwrap_or(0),
        };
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
#[path = "../../../tests/components/host-guard/unit/quota__tests.rs"]
mod tests;

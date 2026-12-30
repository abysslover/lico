//! Quota/error-stopped session detection and `--to auto` provider headroom picker (`M33-P75`).
//!
//! Pure leaf helpers over `Shared`, `quota::entry`, `signin::known`, `accounts`, `chats::archived`,
//! and `continuation::handoff::unfinished` (zero dependency on `ipc`).

use crate::call_limits::takes_part;
use crate::continuation::handoff::{unfinished, Interrupted};
use crate::core::Shared;
use crate::quota::QuotaEntry;
use crate::session::{Session, State};

/// Supported provider targets in preference tie-break order (`agy > codex > claude`).
pub const PROVIDERS: [&str; 3] = ["agy", "codex", "claude"];

/// Pure provider candidate scored for `--to auto`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderCandidate {
    pub provider: &'static str,
    pub signed_in: Option<bool>,
    pub has_issue: bool,
    pub quota: Option<QuotaEntry>,
}

/// Formats remaining 5h / weekly headroom for cards and replies (e.g. `"5h 92%, Wk 85%"`).
pub fn format_headroom(quota: Option<&QuotaEntry>) -> String {
    match quota {
        Some(q) => match (q.short_remaining_pct, q.weekly_remaining_pct) {
            (Some(s), Some(w)) => format!("5h {s}%, Wk {w}%"),
            (Some(s), None) => format!("5h {s}%"),
            (None, Some(w)) => format!("Wk {w}%"),
            (None, None) => "healthy".to_string(),
        },
        None => "healthy".to_string(),
    }
}

fn provider_rank(provider: &str) -> u8 {
    match provider {
        "agy" => 3,
        "codex" => 2,
        "claude" => 1,
        _ => 0,
    }
}

/// Pure `--to auto` selector: excludes `excluded`, drops signed-out, issue-affected, or `0%` quota
/// providers, then picks highest `(min(5h, Wk), Wk, preference_rank)`.
pub fn choose_best_provider(candidates: &[ProviderCandidate], excluded: &[&str]) -> Option<(&'static str, String)> {
    candidates
        .iter()
        .filter(|c| !excluded.contains(&c.provider))
        .filter(|c| c.signed_in != Some(false) && !c.has_issue)
        .filter(|c| {
            c.quota.as_ref().map_or(true, |q| {
                q.short_remaining_pct != Some(0) && q.weekly_remaining_pct != Some(0)
            })
        })
        .max_by_key(|c| {
            let short = c.quota.as_ref().and_then(|q| q.short_remaining_pct).unwrap_or(50);
            let weekly = c.quota.as_ref().and_then(|q| q.weekly_remaining_pct).unwrap_or(50);
            (short.min(weekly), weekly, provider_rank(c.provider))
        })
        .map(|c| (c.provider, format_headroom(c.quota.as_ref())))
}

/// Collects live health & quota telemetry for `provider` on this machine.
pub fn probe_provider(shared: &Shared, provider: &'static str) -> ProviderCandidate {
    let local_account: Option<String> = {
        let accounts = crate::accounts::of(shared).lock().unwrap_or_else(|e| e.into_inner());
        accounts
            .default_for(provider)
            .filter(|a| a.ssh_host.is_none())
            .map(|a| a.id.clone())
            .or_else(|| {
                accounts
                    .list_snapshot()
                    .into_iter()
                    .find(|a| a.provider == provider && a.ssh_host.is_none())
                    .map(|a| a.id)
            })
    };
    let signed_in = local_account.as_deref().and_then(crate::signin::known);
    let key = crate::quota::session_key(provider, local_account.as_deref());
    let quota = crate::quota::entry(&key);
    let has_issue = shared.sessions.read().unwrap().iter().any(|found| {
        let s = found.lock().unwrap();
        !s.purged
            && s.provider == provider
            && s.account == local_account
            && s.account_issue.is_some()
            && !crate::chats::archived::shown(&s)
    });
    ProviderCandidate { provider, signed_in, has_issue, quota }
}

/// Resolves explicit `--to agy|codex|claude` or `--to auto` (excluding `excluded` source providers).
pub fn pick_target_provider(
    shared: &Shared,
    requested_to: Option<&str>,
    excluded: &[&str],
) -> Result<(&'static str, String), &'static str> {
    match requested_to.unwrap_or("auto") {
        "auto" => {
            let candidates: Vec<ProviderCandidate> = PROVIDERS.iter().map(|&p| probe_provider(shared, p)).collect();
            choose_best_provider(&candidates, excluded).ok_or("option_unavailable")
        }
        explicit => {
            let &provider = PROVIDERS.iter().find(|&&p| p == explicit).ok_or("bad_request")?;
            let cand = probe_provider(shared, provider);
            Ok((provider, format_headroom(cand.quota.as_ref())))
        }
    }
}

/// Returns the stop reason when `s` is an unarchived, non-busy session stopped by an account issue,
/// failed turn, or exhausted provider quota (`weekly == 0%` or `5h == 0%`).
pub fn stopped_reason(s: &Session, from_filter: Option<&str>) -> Option<&'static str> {
    if s.purged
        || s.made_for_it
        || !takes_part(s.provider)
        || s.busy
        || !matches!(s.stands(), State::Running | State::Disconnected)
        || crate::chats::archived::shown(s)
    {
        return None;
    }
    if s.codex_thread.is_none() && s.last_seq() < 0 {
        return None;
    }
    if let Some(from) = from_filter {
        if s.provider != from {
            return None;
        }
    }
    if s.account_issue.is_some() {
        return Some("account_issue");
    }
    let last = s.last_seq();
    let tail_state = if last >= 0 {
        let start = (last - 64).max(s.oldest().max(0));
        let records = s.log_view().read(start, last + 1, 64).unwrap_or_default();
        unfinished(&records)
    } else {
        Interrupted::None
    };
    if tail_state == Interrupted::Failed {
        return Some("turn_failed");
    }
    let key = crate::quota::session_key(s.provider, s.account.as_deref());
    let exhausted = crate::quota::entry(&key)
        .is_some_and(|e| e.weekly_remaining_pct == Some(0) || e.short_remaining_pct == Some(0));
    if exhausted && (tail_state == Interrupted::Unanswered || from_filter == Some(s.provider)) {
        return Some("quota_exhausted");
    }
    None
}

//! What a turn of Claude says about the account (`M25-P23`).
//!
//! The program names a lost login in two places, and the host reads both. MEASURED (2026-11-27, version 2.1.332, a private empty home with no account): a turn prints an `assistant`
//! message with `"error": "authentication_failed"` and `"is_api_error_message": true`, then a `result` with `"is_error": true`, `"subtype": "success"`, `"api_error_status": null` and
//! `"terminal_reason": "api_error"`. So the status of a result is not the only signal (it is empty here), and the `subtype` of a failed turn may say `success`: a note that says so
//! reads as a success of a failure, so for such a result the word after `[turn failed]` is the issue when there is one, else `error`.
//!
//! The same names the `system` message `api_retry` carries in its `error` field (the documentation lists them). Pure functions of the messages: nothing is read or written here.

use serde_json::Value;

/// The categories of an error that concern the account and not the request: shown against the account, never retried under another one.
pub const ACCOUNT_ISSUES: [&str; 5] = ["authentication_failed", "oauth_org_not_allowed", "account_on_hold", "billing_error", "rate_limit"];

/// The issue an `error` field names (of an `assistant` message or of `api_retry`): one of `ACCOUNT_ISSUES`, else none.
pub fn named(message: &Value) -> Option<&'static str> {
    let error = message["error"].as_str()?;
    ACCOUNT_ISSUES.iter().find(|issue| **issue == error).copied()
}

/// The issue of a `result` that is an error: what its `api_error_status` says (401 and 403 authentication, 402 billing, 429 rate limit), else what the `assistant` message of this turn named.
/// A result that is not an error has none.
pub fn of_result(message: &Value, named_in_turn: Option<&'static str>) -> Option<&'static str> {
    if message["is_error"] != true {
        return None;
    }
    match message["api_error_status"].as_i64() {
        Some(401 | 403) => Some("authentication_failed"),
        Some(402) => Some("billing_error"),
        Some(429) => Some("rate_limit"),
        _ => named_in_turn,
    }
}

/// The word after `[turn failed]`: the `subtype` of the result, except that `success` (or nothing) on a failed turn is not a word to give: then the issue, else `error`.
pub fn failed_word(message: &Value, issue: Option<&str>) -> String {
    match message["subtype"].as_str().unwrap_or("") {
        "" | "success" => issue.unwrap_or("error").to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/account_issue/tests.rs"]
mod tests;

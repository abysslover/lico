//! What one line of a record says about tokens.

use lico_util::time::parse_iso8601_ts;
use serde_json::Value;

use crate::Used;

/// What a line said: when (seconds), how much, and what tells this answer from the one before it (the same answer stands on several lines of a Claude record, one for each of its parts).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Said {
    pub at: u64,
    pub used: Used,
    pub mark: u64,
}

fn holds(line: &[u8], words: &str) -> bool {
    memchr::memmem::find(line, words.as_bytes()).is_some()
}

/// FNV-1a: a mark of an id that is the same in every run.
fn mark_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn number(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// An answer in a record of Claude Code (a sub-agent's too: it used tokens as well).
pub fn claude_line(line: &[u8]) -> Option<Said> {
    if !holds(line, "\"usage\"") {
        return None;
    }
    let v: Value = serde_json::from_slice(line).ok()?;
    if v.get("type").and_then(Value::as_str) != Some("assistant") {
        return None;
    }
    let (message, at) = (v.get("message")?, parse_iso8601_ts(v.get("timestamp")?.as_str()?)?);
    let usage = message.get("usage").filter(|u| u.is_object())?;
    let input = number(usage, "input_tokens");
    let cache_write = number(usage, "cache_creation_input_tokens");
    let used = Used {
        fresh: input.saturating_add(cache_write),
        again: number(usage, "cache_read_input_tokens"),
        out: number(usage, "output_tokens"),
        cache_write,
    };
    (used != Used::default()).then(|| Said { at, used, mark: mark_of(message.get("id").and_then(Value::as_str).unwrap_or_default()) })
}

/// A count in a record of Codex: the sum of the conversation up to there (`used`), marked by that sum, since the program says the same count again when only its limits changed.
/// `before` is the sum that was known; what comes out is what was added to it. A sum smaller than the one before began anew.
pub fn codex_line(line: &[u8], before: Used) -> Option<(Said, Used)> {
    if !holds(line, "\"token_count\"") {
        return None;
    }
    let v: Value = serde_json::from_slice(line).ok()?;
    let payload = v.get("payload").filter(|p| p.get("type").and_then(Value::as_str) == Some("token_count"))?;
    let total = payload.get("info")?.get("total_token_usage").filter(|u| u.is_object())?;
    let at = parse_iso8601_ts(v.get("timestamp")?.as_str()?)?;
    let again = number(total, "cached_input_tokens");
    let sum = Used { fresh: number(total, "input_tokens").saturating_sub(again), again, out: number(total, "output_tokens"), cache_write: 0 };
    let anew = sum.fresh < before.fresh || sum.again < before.again || sum.out < before.out || sum.cache_write < before.cache_write;
    let from = if anew { Used::default() } else { before };
    let used = Used {
        fresh: sum.fresh - from.fresh,
        again: sum.again - from.again,
        out: sum.out - from.out,
        cache_write: sum.cache_write - from.cache_write,
    };
    (used != Used::default()).then_some((Said { at, used, mark: 0 }, sum))
}

#[cfg(test)]
#[path = "../../../tests/components/usage/unit/line__tests.rs"]
mod tests;

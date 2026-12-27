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
    let used = Used {
        fresh: number(usage, "input_tokens").saturating_add(number(usage, "cache_creation_input_tokens")),
        again: number(usage, "cache_read_input_tokens"),
        out: number(usage, "output_tokens"),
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
    let sum = Used { fresh: number(total, "input_tokens").saturating_sub(again), again, out: number(total, "output_tokens") };
    let anew = sum.fresh < before.fresh || sum.again < before.again || sum.out < before.out;
    let from = if anew { Used::default() } else { before };
    let used = Used { fresh: sum.fresh - from.fresh, again: sum.again - from.again, out: sum.out - from.out };
    (used != Used::default()).then_some((Said { at, used, mark: 0 }, sum))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "2026-12-27T03:04:05.678Z";

    #[test]
    fn an_answer_of_claude_is_counted_and_a_line_that_is_none_is_not() {
        let line = format!(r#"{{"type":"assistant","timestamp":"{AT}","message":{{"id":"msg_1","usage":{{"input_tokens":3,"cache_creation_input_tokens":40,"cache_read_input_tokens":500,"output_tokens":7}}}}}}"#);
        let said = claude_line(line.as_bytes()).unwrap();
        assert_eq!((said.used, said.at), (Used { fresh: 43, again: 500, out: 7 }, 1_798_340_645));
        assert_eq!(claude_line(line.replace("msg_1", "msg_2").as_bytes()).unwrap().used, said.used);
        assert_ne!(claude_line(line.replace("msg_1", "msg_2").as_bytes()).unwrap().mark, said.mark, "another answer");
        assert_eq!(claude_line(line.replace("\"assistant\"", "\"user\"").as_bytes()), None, "words that quote a record");
        assert_eq!(claude_line(line.replace("2026-12-27T", "").as_bytes()), None, "no time, no day");
        assert_eq!(claude_line(&line.as_bytes()[..60]), None);
        assert_eq!(claude_line(br#"{"type":"assistant","message":{"usage":{}}}"#), None);
        assert_eq!(claude_line(line.replace(":3,", ":0,").replace(":40,", ":0,").replace(":500,", ":0,").replace(":7}", ":0}").as_bytes()), None, "nothing used");
    }

    #[test]
    fn codex_says_the_sum_and_what_was_added_is_counted_once() {
        let line = |input: u64, cached: u64, out: u64| {
            format!(r#"{{"timestamp":"{AT}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{out}}}}}}}}}"#).into_bytes()
        };
        let (first, sum) = codex_line(&line(100, 40, 5), Used::default()).unwrap();
        assert_eq!((first.used, sum), (Used { fresh: 60, again: 40, out: 5 }, Used { fresh: 60, again: 40, out: 5 }));
        assert_eq!(codex_line(&line(100, 40, 5), sum), None, "the same sum again");
        let (second, sum) = codex_line(&line(250, 140, 9), sum).unwrap();
        assert_eq!(second.used, Used { fresh: 50, again: 100, out: 4 });
        assert_eq!(codex_line(&line(30, 0, 1), sum).unwrap().0.used, Used { fresh: 30, again: 0, out: 1 }, "a sum that began anew");
        assert_eq!(codex_line(br#"{"type":"event_msg","payload":{"type":"token_count","info":null}}"#, sum), None);
        assert_eq!(codex_line(br#"{"payload":{"type":"agent_message","message":"\"token_count\""}}"#, sum), None);
    }
}

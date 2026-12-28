//! The versions and record shapes of the programs whose records Lico reads (`M25-P20`, `M33-P32`, `doc/provider_records_survey.md`).
//!
//! `CLAUDE` and `CODEX` list the baseline versions measured in the initial survey; newer versions in the same compatible family are accepted when their lines match the known schema shape, while
//! pre-baseline versions, malformed version strings, incompatible major versions, and unknown/malformed message shapes are refused by name.

use serde_json::Value;

/// Claude Code: baseline measured `version` strings (`2.1.231` to `2.1.332`).
pub const CLAUDE: [&str; 24] = [
    "2.1.231", "2.1.232", "2.1.241", "2.1.296", "2.1.309", "2.1.310", "2.1.311", "2.1.312", "2.1.314", "2.1.316", "2.1.317", "2.1.318", "2.1.319", "2.1.321", "2.1.322", "2.1.323", "2.1.325", "2.1.326",
    "2.1.327", "2.1.328", "2.1.329", "2.1.330", "2.1.331", "2.1.332",
];

/// Codex: baseline measured `payload.cli_version` strings (`0.151.0` to `0.172.0`, two of them pre-release builds).
pub const CODEX: [&str; 28] = [
    "0.151.0", "0.151.0-alpha.7.2", "0.152.0", "0.152.1", "0.153.1", "0.153.2", "0.153.3", "0.153.4", "0.154.0", "0.155.0", "0.155.0-alpha.2.6", "0.156.0", "0.157.1", "0.159.0", "0.159.3", "0.160.0",
    "0.160.1", "0.161.0", "0.162.0", "0.162.1", "0.163.0", "0.164.0", "0.165.0", "0.166.0", "0.167.0", "0.167.1", "0.169.0", "0.172.0",
];

/// agy has no version string in its store: its layout is the version. `user_version` of the header and the text that made the table of steps were the same in every store looked at.
pub const AGY_USER_VERSION: u32 = 1;
pub const AGY_STEPS: &str = "CREATE TABLE `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`status` integer NOT NULL DEFAULT 0,`has_subtrajectory` numeric NOT NULL DEFAULT false,`metadata` blob,`error_details` blob,`permissions` blob,`task_details` blob,`render_info` blob,`step_payload` blob,`step_format` integer NOT NULL DEFAULT 0,PRIMARY KEY (`idx`))";

/// Parse a plain semantic version `M.m.p` with optional `-<pre>` (`[A-Za-z0-9]+` dot-separated segments, ASCII only, <= 40 bytes).
fn parse_semver(version: &str) -> Option<(u32, u32, u32)> {
    if version.is_empty() || version.len() > 40 || !version.is_ascii() {
        return None;
    }
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    if let Some(pre) = pre {
        if pre.is_empty() || !pre.split('.').all(|seg| !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_alphanumeric())) {
            return None;
        }
    }
    let mut parts = core.split('.');
    let parse_num = |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u32>().ok()).flatten();
    let (major, minor, patch) = (parse_num(parts.next()?)?, parse_num(parts.next()?)?, parse_num(parts.next()?)?);
    parts.next().is_none().then_some((major, minor, patch))
}

/// Whether `version` is an accepted version string for `program` (`claude`, `codex`): measured baseline or a newer version in the compatible family (shape is also verified per line).
pub fn known(program: &str, version: &str) -> bool {
    match program {
        "claude" => parse_semver(version).is_some_and(|(maj, min, pat)| maj == 2 && (min > 1 || (min == 1 && pat >= 231))),
        "codex" => parse_semver(version).is_some_and(|(maj, min, _)| (maj == 0 && min >= 151) || maj == 1),
        _ => false,
    }
}

/// Whether a JSON `content` value matches the known message content shape: absent/null, a plain string, or an array of block objects each carrying a non-empty string `type`.
fn content_shape(content: Option<&Value>) -> bool {
    match content {
        None | Some(Value::Null | Value::String(_)) => true,
        Some(Value::Array(blocks)) => blocks.iter().all(|b| b.as_object().and_then(|o| o.get("type")).and_then(Value::as_str).is_some_and(|t| !t.is_empty())),
        _ => false,
    }
}

/// Whether a Claude Code `user` or `assistant` line matches the known schema shape (`message` object with matching `role` and known `content` shape).
pub(crate) fn claude_shape(value: &Value, kind: &str) -> bool {
    let Some(msg) = value.get("message").and_then(Value::as_object) else { return false };
    msg.get("role").and_then(Value::as_str) == Some(kind) && content_shape(msg.get("content"))
}

/// Whether a Codex line matches the known schema shape for the saying-bearing line kinds (`response_item` messages and `event_msg` user/agent messages).
pub(crate) fn codex_shape(value: &Value) -> bool {
    match value.get("type").and_then(Value::as_str) {
        Some("response_item") => {
            let Some(payload) = value.get("payload").and_then(Value::as_object) else { return true };
            if payload.get("type").and_then(Value::as_str) != Some("message") {
                return true;
            }
            payload.get("role").and_then(Value::as_str).is_some_and(|r| !r.is_empty()) && content_shape(payload.get("content"))
        }
        Some("event_msg") => {
            let Some(payload) = value.get("payload").and_then(Value::as_object) else { return true };
            if matches!(payload.get("type").and_then(Value::as_str), Some("user_message" | "agent_message")) {
                return matches!(payload.get("message"), None | Some(Value::Null | Value::String(_)));
            }
            true
        }
        _ => true,
    }
}

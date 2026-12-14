//! Output parsers for generic positional `list` and `inspect` runner commands.

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRow {
    pub job_id: String,
    pub tier: String,
    pub net: String,
    pub outbox: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct InspectData {
    pub job: Option<Value>,
    pub inbox: Vec<String>,
    pub work: Vec<String>,
    pub outbox: Vec<String>,
    pub summary: Vec<String>,
    pub egress_lines: Vec<String>,
    pub egress_total: Option<u64>,
    pub egress_allow: Option<u64>,
    pub egress_deny: Option<u64>,
    pub verified: Option<bool>,
    pub verify_note: Option<String>,
}

/// Parses `list` output (`No sandbox jobs.` or `JOB_ID TIER NET OUTBOX PATH` rows).
pub fn parse_list(stdout: &str) -> Vec<JobRow> {
    let mut rows = Vec::new();
    for raw in stdout.lines() {
        let line = raw.trim();
        if line.is_empty() || line.eq_ignore_ascii_case("No sandbox jobs.") {
            continue;
        }
        if line.starts_with("JOB_ID") || line.chars().all(|c| c == '-' || c == '=') {
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let (job_id, tier, net) = (cols[0].to_string(), cols[1].to_string(), cols[2].to_string());
        let outbox = cols.get(3).copied().unwrap_or("").to_string();
        let path = if cols.len() > 4 { cols[4..].join(" ") } else { String::new() };
        rows.push(JobRow { job_id, tier, net, outbox, path });
    }
    rows
}

fn extract_u64(text: &str, key: &str) -> Option<u64> {
    let idx = text.find(key)?;
    let rest = &text[idx + key.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// Parses `inspect <job_id>` sectioned output into structured JSON/lists and egress counters.
pub fn parse_inspect(stdout: &str) -> InspectData {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Sec {
        None,
        Job,
        Inbox,
        Work,
        Outbox,
        Summary,
        Egress,
    }
    let mut out = InspectData::default();
    let mut sec = Sec::None;
    let mut job_lines = Vec::new();
    for raw in stdout.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim();
        if trimmed.starts_with("=== ") && trimmed.ends_with(" ===") {
            sec = if trimmed.starts_with("=== Job:") {
                Sec::Job
            } else if trimmed == "=== inbox/ ===" {
                Sec::Inbox
            } else if trimmed == "=== work/ ===" {
                Sec::Work
            } else if trimmed == "=== outbox/ ===" {
                Sec::Outbox
            } else if trimmed.starts_with("=== outbox/SUMMARY.md") {
                Sec::Summary
            } else if trimmed.starts_with("=== Egress Audit") {
                Sec::Egress
            } else {
                Sec::None
            };
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        match sec {
            Sec::Job => job_lines.push(line),
            Sec::Inbox => out.inbox.push(trimmed.to_string()),
            Sec::Work => out.work.push(trimmed.to_string()),
            Sec::Outbox => {
                out.outbox.push(trimmed.to_string());
                let lower = trimmed.to_ascii_lowercase();
                if lower.contains("verified") && !lower.contains("not verified") {
                    out.verified = Some(true);
                    out.verify_note = Some(trimmed.to_string());
                } else if lower.contains("mismatch") || lower.contains("verify failed") || lower.contains("unverified") {
                    out.verified = Some(false);
                    out.verify_note = Some(trimmed.to_string());
                }
            }
            Sec::Summary => out.summary.push(line.to_string()),
            Sec::Egress => {
                out.egress_lines.push(trimmed.to_string());
                if let Some(n) = extract_u64(trimmed, "total=") {
                    out.egress_total = Some(n);
                }
                if let Some(n) = extract_u64(trimmed, "allow=") {
                    out.egress_allow = Some(n);
                }
                if let Some(n) = extract_u64(trimmed, "deny=") {
                    out.egress_deny = Some(n);
                }
                if trimmed.contains("no egress log entries yet") && out.egress_total.is_none() {
                    (out.egress_total, out.egress_allow, out.egress_deny) = (Some(0), Some(0), Some(0));
                }
            }
            Sec::None => {
                let lower = trimmed.to_ascii_lowercase();
                if out.verified.is_none() && (lower.contains("sha") || lower.contains("verif")) {
                    if lower.contains("mismatch") || lower.contains("fail") {
                        out.verified = Some(false);
                        out.verify_note = Some(trimmed.to_string());
                    } else if lower.contains("verified") || lower.contains("ok") || lower.contains("pulled  ") {
                        out.verified = Some(true);
                        out.verify_note = Some(trimmed.to_string());
                    }
                }
            }
        }
    }
    if !job_lines.is_empty() {
        let joined = job_lines.join("\n");
        if let Ok(val) = serde_json::from_str::<Value>(&joined) {
            out.job = Some(val);
        }
    }
    out
}

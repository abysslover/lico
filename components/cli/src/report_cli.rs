//! `lico report`: query Dashboard decision analytics and indexed conversation reports (`reports.read`).

use serde_json::{json, Value};

/// Parsed `lico report` command arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub request: Value,
    pub json_out: bool,
}

fn valid_day(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
}

/// Parses `lico report [--period day|week|month|all] [--bucket YYYY-MM-DD] [--by all|manual|automatic] [--dir PATH] [--limit N] [--offset N] [--json]`.
pub fn parse(args: &[&str]) -> Result<Parsed, &'static str> {
    let mut req = json!({"op": "reports.read"});
    let mut json_out = false;
    let mut i = 0;
    while i < args.len() {
        let next = |i: &mut usize| -> Result<&str, &'static str> {
            *i += 1;
            args.get(*i).copied().ok_or("usage")
        };
        match args[i] {
            "--period" => {
                let v = next(&mut i)?;
                if !matches!(v, "day" | "week" | "month" | "all") {
                    return Err("usage");
                }
                req["period"] = json!(v);
            }
            "--bucket" => {
                let v = next(&mut i)?;
                if !valid_day(v) {
                    return Err("usage");
                }
                req["bucket"] = json!(v);
            }
            "--by" => {
                let v = next(&mut i)?;
                if !matches!(v, "all" | "manual" | "automatic") {
                    return Err("usage");
                }
                req["by"] = json!(v);
            }
            "--dir" => {
                let v = next(&mut i)?;
                if v.is_empty() {
                    return Err("usage");
                }
                req["dir"] = json!(v);
            }
            "--limit" => {
                let n: u64 = next(&mut i)?.parse().map_err(|_| "usage")?;
                if !(1..=100).contains(&n) {
                    return Err("usage");
                }
                req["limit"] = json!(n);
            }
            "--offset" => {
                let n: u64 = next(&mut i)?.parse().map_err(|_| "usage")?;
                if n > 1_000_000 {
                    return Err("usage");
                }
                req["offset"] = json!(n);
            }
            "--json" => json_out = true,
            _ => return Err("usage"),
        }
        i += 1;
    }
    Ok(Parsed { request: req, json_out })
}

/// Formats a `reports.read` reply into a concise human-readable summary.
pub fn format_summary(reply: &Value) -> String {
    let dec = &reply["decisions"];
    let conv = &reply["conversations"];
    let mode = if dec["auto_on"] == json!(true) {
        format!("automatic (since count: {})", dec["auto_since_count"].as_u64().unwrap_or(0))
    } else {
        "attended (auto count: 0)".to_string()
    };
    let pair = |v: &Value| format!("{} manual / {} auto", v["manual"].as_u64().unwrap_or(0), v["automatic"].as_u64().unwrap_or(0));
    format!(
        "Report ({}, period: {})\n\
         Decisions [{mode}]\n\
           Today:   {}\n\
           Week:    {}\n\
           Month:   {}\n\
           Total:   {}\n\
           Items:   {} shown of {}\n\
         Conversations (indexed: {})\n\
           Day: {}  Week: {}  Month: {}  All: {}\n\
           Period:  {} talks, {} sayings (claude {} / codex {} / agy {} / local {})",
        reply["today"].as_str().unwrap_or(""),
        reply["period"].as_str().unwrap_or("day"),
        pair(&dec["today"]),
        pair(&dec["week"]),
        pair(&dec["month"]),
        pair(&dec["total"]),
        dec["items"].as_array().map_or(0, Vec::len),
        dec["period_total"].as_u64().unwrap_or(0),
        conv["total_indexed"].as_u64().unwrap_or(0),
        conv["counts"]["day"].as_u64().unwrap_or(0),
        conv["counts"]["week"].as_u64().unwrap_or(0),
        conv["counts"]["month"].as_u64().unwrap_or(0),
        conv["counts"]["all"].as_u64().unwrap_or(0),
        conv["period_total"].as_u64().unwrap_or(0),
        conv["period_sayings"].as_u64().unwrap_or(0),
        conv["by_provider"]["claude"].as_u64().unwrap_or(0),
        conv["by_provider"]["codex"].as_u64().unwrap_or(0),
        conv["by_provider"]["agy"].as_u64().unwrap_or(0),
        conv["by_provider"]["local"].as_u64().unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_flags_and_rejects_bad_values() {
        let p = parse(&["--period", "week", "--bucket", "2026-12-28", "--by", "automatic", "--dir", "/work/app", "--limit", "25", "--offset", "5", "--json"]).unwrap();
        assert!(p.json_out);
        assert_eq!(
            p.request,
            json!({"op": "reports.read", "period": "week", "bucket": "2026-12-28", "by": "automatic", "dir": "/work/app", "limit": 25, "offset": 5})
        );
        assert!(parse(&["--period", "year"]).is_err());
        assert!(parse(&["--bucket", "2026-1-1"]).is_err());
        assert!(parse(&["--by", "bot"]).is_err());
        assert!(parse(&["--limit", "0"]).is_err());
        assert!(parse(&["--limit", "101"]).is_err());
        assert!(parse(&["--unknown"]).is_err());
    }

    #[test]
    fn format_summary_displays_mode_and_counts() {
        let reply = json!({
            "today": "2026-12-30", "period": "day",
            "decisions": {"auto_on": false, "auto_since_count": 0, "today": {"manual": 2, "automatic": 1}, "week": {"manual": 5, "automatic": 2}, "month": {"manual": 9, "automatic": 3}, "total": {"manual": 10, "automatic": 4}, "period_total": 3, "items": [{}]},
            "conversations": {"total_indexed": 12, "counts": {"day": 2, "week": 4, "month": 8, "all": 12}, "period_total": 2, "period_sayings": 30, "by_provider": {"claude": 1, "codex": 0, "agy": 1, "local": 0}}
        });
        let text = format_summary(&reply);
        assert!(text.contains("attended (auto count: 0)"));
        assert!(text.contains("2 manual / 1 auto"));
        assert!(text.contains("2 talks, 30 sayings"));
    }
}

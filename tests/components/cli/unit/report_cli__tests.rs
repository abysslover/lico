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

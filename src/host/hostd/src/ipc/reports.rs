//! `reports.read`: Dashboard decision analytics (manual vs automatic with resettable `automatic_since` counter, Daily/Weekly/Monthly/Total counts, stacked daily bars, and `자세히 보기`
//! decided-card drill-down) plus indexed conversation reports (`said.sqlite`: Daily/Weekly/Monthly/All counts, sayings, provider & folder breakdowns, daily chart, and paginated clickable rows).

use std::collections::BTreeMap;
use std::path::Path;

use lico_board::stats::{ByFilter, DecidedRow, DecisionCounts};
use lico_board::{auto, boards_for, project};
use lico_said::ReportQuery;
use lico_usage::{day_from, day_of, day_text};
use serde_json::{json, Map, Value};

use super::session_move::state_dir;
use crate::core::{Reply, Shared};
use crate::session::{now_secs, obj};

/// Daily bar chart horizon (matches `numbers.rs`).
const CHART_DAYS: i64 = 190;
const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 100;

/// Request field validator for `reports.read` (keeps `ipc.rs` compact).
pub(super) fn valid_field(key: &str, value: &Value) -> bool {
    match key {
        "period" => matches!(value.as_str(), Some("day" | "week" | "month" | "all")),
        "bucket" => value.as_str().is_some_and(|s| day_from(s).is_some()),
        "by" => value.as_str().is_some_and(|s| ByFilter::parse(s).is_some()),
        "dir" => value.as_str().is_some_and(|s| !s.is_empty() && lico_util::shape::valid_path_shape(s)),
        "limit" => value.as_i64().is_some_and(|n| (1..=MAX_LIMIT as i64).contains(&n)),
        "offset" => value.as_i64().is_some_and(|n| (0..=1_000_000).contains(&n)),
        _ => false,
    }
}

/// First day of the Monday-start week containing `day` (matches `numbers_ui.rs`).
pub(super) fn week_of(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// First day of the calendar month containing `day` (matches `numbers_ui.rs`).
pub(super) fn month_of(day: i64) -> i64 {
    day_from(&format!("{}-01", &day_text(day)[..7])).unwrap_or(day)
}

/// First day of the calendar month following `month_start_day`.
fn next_month(month_start_day: i64) -> i64 {
    let text = day_text(month_start_day);
    let y: i32 = text[..4].parse().unwrap_or(1970);
    let m: u32 = text[5..7].parse().unwrap_or(1);
    let (ny, nm) = if m >= 12 { (y + 1, 1) } else { (y, m + 1) };
    day_from(&format!("{ny:04}-{nm:02}-01")).unwrap_or(month_start_day + 31)
}

/// Local midnight of `day` in UTC unix seconds.
pub(super) fn day_start_secs(day: i64) -> i64 {
    let approx = day.saturating_mul(86_400);
    let off = lico_util::time::utc_offset(approx);
    let cand = approx.saturating_sub(off);
    let off2 = lico_util::time::utc_offset(cand);
    approx.saturating_sub(off2)
}

/// Computes `[from_secs, to_secs)` for `(period, bucket)` anchored at `today_day`.
fn period_bounds(period: &str, bucket: Option<i64>, today_day: i64) -> (Option<i64>, Option<i64>) {
    match (period, bucket) {
        ("all", _) => (None, None),
        ("day", Some(b)) => (Some(day_start_secs(b)), Some(day_start_secs(b + 1))),
        ("week", Some(b)) => {
            let w = week_of(b);
            (Some(day_start_secs(w)), Some(day_start_secs(w + 7)))
        }
        ("month", Some(b)) => {
            let m = month_of(b);
            (Some(day_start_secs(m)), Some(day_start_secs(next_month(m))))
        }
        ("day", None) => (Some(day_start_secs(today_day)), Some(day_start_secs(today_day + 1))),
        ("week", None) => {
            let w = week_of(today_day);
            (Some(day_start_secs(w)), Some(day_start_secs(w + 7)))
        }
        ("month", None) => {
            let m = month_of(today_day);
            (Some(day_start_secs(m)), Some(day_start_secs(next_month(m))))
        }
        _ => (None, None),
    }
}

fn dir_matches(project_dir: &str, filter: &str) -> bool {
    let p = project_dir.trim_end_matches('/');
    let f = filter.trim_end_matches('/');
    p == f || f.strip_prefix(p).is_some_and(|r| r.starts_with('/')) || p.strip_prefix(f).is_some_and(|r| r.starts_with('/'))
}

fn matching_projects(state: &Path, dir: Option<&str>) -> Vec<project::Project> {
    let Ok(all) = project::load(state) else { return Vec::new() };
    match dir {
        None => all,
        Some(d) => {
            if let Ok(Some(found)) = project::find_for_dir(state, d) {
                return vec![found];
            }
            all.into_iter().filter(|p| dir_matches(&p.dir, d)).collect()
        }
    }
}

fn counts_json(c: DecisionCounts) -> Value {
    json!({"manual": c.manual, "automatic": c.automatic})
}

/// `reports.read`: returns decision analytics + indexed conversation reports in one bounded reply.
pub(super) fn read(shared: &Shared, request: &Map<String, Value>) -> Reply {
    let state = state_dir(shared)?;
    read_at(state, request, now_secs())
}

/// Testable core accepting an explicit `state` dir and `now` unix seconds.
pub(super) fn read_at(state: &Path, request: &Map<String, Value>, now: u64) -> Reply {
    let period = request.get("period").and_then(Value::as_str).unwrap_or("day");
    let bucket_str = request.get("bucket").and_then(Value::as_str);
    let bucket_day = bucket_str.and_then(day_from);
    let by = request.get("by").and_then(Value::as_str).and_then(ByFilter::parse).unwrap_or(ByFilter::All);
    let dir = request.get("dir").and_then(Value::as_str);
    let limit = request.get("limit").and_then(Value::as_u64).map_or(DEFAULT_LIMIT, |n| (n as usize).clamp(1, MAX_LIMIT));
    let offset = request.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;

    let today_day = day_of(now);
    let week_day = week_of(today_day);
    let month_day = month_of(today_day);
    let chart_cutoff_day = today_day - (CHART_DAYS - 1);
    let chart_cutoff_secs = day_start_secs(chart_cutoff_day);
    let (period_from, period_to) = period_bounds(period, bucket_day, today_day);

    let decisions = build_decisions(state, dir, today_day, week_day, month_day, chart_cutoff_secs, period_from, period_to, by, limit, offset);
    let conversations = build_conversations(state, dir, today_day, week_day, month_day, chart_cutoff_secs, period_from, period_to, limit, offset);

    Ok(obj(json!({
        "today": day_text(today_day),
        "period": period,
        "bucket": bucket_str,
        "decisions": decisions,
        "conversations": conversations,
    })))
}

#[allow(clippy::too_many_arguments)]
fn build_decisions(
    state: &Path,
    dir: Option<&str>,
    today_day: i64,
    week_day: i64,
    month_day: i64,
    chart_cutoff_secs: i64,
    period_from: Option<i64>,
    period_to: Option<i64>,
    by: ByFilter,
    limit: usize,
    offset: usize,
) -> Value {
    let auto_since = auto::since(state);
    let auto_on = auto_since.is_some();
    let mut auto_since_count = 0u64;
    let mut total = DecisionCounts::default();
    let mut by_day: BTreeMap<i64, DecisionCounts> = BTreeMap::new();
    let mut period_total = 0u64;
    let mut merged: Vec<(String, DecidedRow)> = Vec::new();

    let cutoff_ms = chart_cutoff_secs.saturating_mul(1000);
    let from_ms = period_from.map(|s| s.saturating_mul(1000));
    let to_ms = period_to.map(|s| s.saturating_mul(1000));
    let per_board_fetch = offset.saturating_add(limit).saturating_add(1).min(500);

    let boards = boards_for(state);
    for proj in matching_projects(state, dir) {
        if !boards.path(&proj.id).exists() {
            continue;
        }
        let Ok(res) = boards.with(&proj.id, |b| {
            let since_c = match auto_since {
                Some(ms) => b.auto_count_since(ms)?,
                None => 0,
            };
            let tot = b.decision_totals()?;
            let recent = b.answers_since(cutoff_ms)?;
            let (p_tot, rows) = b.decided_in_range(from_ms, to_ms, by, per_board_fetch)?;
            Ok((since_c, tot, recent, p_tot, rows))
        }) else {
            continue;
        };
        let (since_c, tot, recent, p_tot, rows) = res;
        auto_since_count = auto_since_count.saturating_add(since_c);
        total.add(tot);
        for (at_ms, is_auto) in recent {
            if at_ms >= 0 {
                let d = day_of((at_ms / 1000) as u64);
                let entry = by_day.entry(d).or_default();
                if is_auto {
                    entry.automatic += 1;
                } else {
                    entry.manual += 1;
                }
            }
        }
        period_total = period_total.saturating_add(p_tot);
        for row in rows {
            merged.push((proj.dir.clone(), row));
        }
    }

    let sum_from = |from_day: i64| -> DecisionCounts {
        let mut s = DecisionCounts::default();
        for (&d, &c) in by_day.range(from_day..=today_day) {
            let _ = d;
            s.add(c);
        }
        s
    };
    let today = sum_from(today_day);
    let week = sum_from(week_day);
    let month = sum_from(month_day);

    let days: Vec<Value> = by_day
        .iter()
        .rev()
        .filter(|(&d, _)| d <= today_day)
        .take(CHART_DAYS as usize)
        .map(|(&d, c)| json!([day_text(d), c.manual, c.automatic]))
        .collect();

    merged.sort_by(|a, b| b.1.at.cmp(&a.1.at).then_with(|| b.1.card.cmp(&a.1.card)));
    let merged_len = merged.len();
    let page: Vec<Value> = merged
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(project_dir, r)| {
            json!({
                "project_dir": project_dir,
                "card": r.card,
                "title": r.title,
                "option": r.option,
                "by": r.by,
                "at": r.at,
                "state": r.state,
                "asker": r.asker,
            })
        })
        .collect();
    let has_more = merged_len > offset.saturating_add(page.len());

    json!({
        "auto_on": auto_on,
        "auto_since": auto_since,
        "auto_since_count": auto_since_count,
        "today": counts_json(today),
        "week": counts_json(week),
        "month": counts_json(month),
        "total": counts_json(total),
        "days": days,
        "period_total": period_total,
        "offset": offset as u64,
        "has_more": has_more,
        "items": page,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_conversations(
    state: &Path,
    dir: Option<&str>,
    today_day: i64,
    week_day: i64,
    month_day: i64,
    chart_cutoff_secs: i64,
    period_from: Option<i64>,
    period_to: Option<i64>,
    limit: usize,
    offset: usize,
) -> Value {
    let query = ReportQuery {
        day_start: day_start_secs(today_day),
        week_start: day_start_secs(week_day),
        month_start: day_start_secs(month_day),
        period_from,
        period_to,
        chart_cutoff: chart_cutoff_secs,
        dir_filter: dir,
        limit,
        offset,
    };
    let Some(rep) = super::said_live::report(state, &query) else {
        return json!({
            "ready": false,
            "total_indexed": 0,
            "counts": {"day": 0, "week": 0, "month": 0, "all": 0},
            "period_total": 0,
            "period_sayings": 0,
            "by_provider": {"claude": 0, "codex": 0, "agy": 0, "local": 0},
            "by_folder": [],
            "days": [],
            "offset": offset as u64,
            "has_more": false,
            "items": [],
        });
    };
    let mut by_day: BTreeMap<i64, u64> = BTreeMap::new();
    for ts in rep.daily_timestamps {
        let d = day_of(ts);
        if d <= today_day {
            *by_day.entry(d).or_insert(0) += 1;
        }
    }
    let days: Vec<Value> = by_day.iter().rev().take(CHART_DAYS as usize).map(|(&d, &n)| json!([day_text(d), n])).collect();
    let by_folder: Vec<Value> = rep.by_folder.into_iter().map(|(folder, count)| json!({"folder": folder, "count": count})).collect();
    let items: Vec<Value> = rep
        .items
        .into_iter()
        .map(|it| {
            json!({
                "provider": it.provider,
                "provider_session": it.provider_session,
                "account": it.account,
                "title": it.title,
                "folder": it.folder,
                "at": it.at,
                "sayings": it.sayings,
                "gone": it.gone,
            })
        })
        .collect();

    json!({
        "ready": true,
        "total_indexed": rep.total_indexed,
        "counts": {
            "day": rep.day_count,
            "week": rep.week_count,
            "month": rep.month_count,
            "all": rep.total_indexed,
        },
        "period_total": rep.period_total,
        "period_sayings": rep.period_sayings,
        "by_provider": {
            "claude": rep.by_provider[0],
            "codex": rep.by_provider[1],
            "agy": rep.by_provider[2],
            "local": rep.by_provider[3],
        },
        "by_folder": by_folder,
        "days": days,
        "offset": offset as u64,
        "has_more": rep.has_more,
        "items": items,
    })
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/reports_tests.rs"]
mod tests;

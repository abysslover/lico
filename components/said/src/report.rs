//! Fast read-only conversation reports over the `talk` metadata table (`said.sqlite`): counts across Day/Week/Month/All, provider and top-folder breakdowns, daily timestamps for
//! local-timezone bar charts, and paginated clickable conversation rows — zero `line` table scans and bounded memory.

use std::collections::HashMap;

use crate::{Result, Store};

/// Maximum top folders returned in a report.
pub const MAX_FOLDERS: usize = 12;

/// One indexed conversation row returned by `Store::report`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TalkItem {
    pub handle: String,
    pub provider: String,
    pub provider_session: String,
    pub account: Option<String>,
    pub title: String,
    pub folder: String,
    pub at: u64,
    pub sayings: u64,
    pub gone: bool,
}

/// Parameters for `Store::report` (all timestamps in unix seconds).
#[derive(Clone, Debug)]
pub struct ReportQuery<'a> {
    pub day_start: i64,
    pub week_start: i64,
    pub month_start: i64,
    pub period_from: Option<i64>,
    pub period_to: Option<i64>,
    pub chart_cutoff: i64,
    pub dir_filter: Option<&'a str>,
    pub limit: usize,
    pub offset: usize,
}

/// Aggregated summary and paginated conversation page from `said.sqlite`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TalkReport {
    pub total_indexed: u64,
    pub day_count: u64,
    pub week_count: u64,
    pub month_count: u64,
    pub period_total: u64,
    pub period_sayings: u64,
    /// Counts in order `[claude, codex, agy, local]`.
    pub by_provider: [u64; 4],
    /// Top folders in the selected period `(folder, count)`, descending.
    pub by_folder: Vec<(String, u64)>,
    /// Unix second timestamps of talks with `at >= chart_cutoff` for local-timezone daily bucketing.
    pub daily_timestamps: Vec<u64>,
    pub items: Vec<TalkItem>,
    pub has_more: bool,
}

/// Parses `<provider>:<provider_session>[@<account>]` into its components.
pub fn parse_handle(handle: &str) -> (&str, &str, Option<&str>) {
    let Some((provider, rest)) = handle.split_once(':') else {
        return ("", handle, None);
    };
    match rest.split_once('@') {
        Some((id, acc)) if !acc.is_empty() => (provider, id, Some(acc)),
        _ => (provider, rest, None),
    }
}

/// Extracts the leading sayings count recorded in `talk.note` (avoids scanning the `line` table).
pub fn parse_sayings(note: &str) -> u64 {
    note.split_whitespace().next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0)
}

fn provider_slot(provider: &str) -> Option<usize> {
    match provider {
        "claude" => Some(0),
        "codex" => Some(1),
        "agy" => Some(2),
        "local" => Some(3),
        _ => None,
    }
}

fn folder_matches(folder: &str, filter: &str) -> bool {
    let clean_filter = filter.trim_end_matches('/');
    let clean_folder = folder.trim_end_matches('/');
    if clean_filter.is_empty() {
        return true;
    }
    clean_folder == clean_filter || clean_folder.strip_prefix(clean_filter).is_some_and(|rest| rest.starts_with('/'))
}

impl Store {
    /// Produces a fast, bounded report over indexed main conversations (`aside = 0, sub = 0`) using the reader connection pool.
    pub fn report(&self, q: &ReportQuery<'_>) -> Result<TalkReport> {
        let ask = |conn: &rusqlite::Connection| -> Result<TalkReport> {
            let mut stmt = conn.prepare_cached("SELECT handle, title, folder, at, gone, note FROM talk WHERE aside = 0 AND sub = 0 ORDER BY at DESC, id DESC")?;
            let mut rows = stmt.query([])?;
            let mut out = TalkReport::default();
            let mut folders: HashMap<String, u64> = HashMap::new();
            let mut matched = 0usize;
            let limit = q.limit.clamp(1, 100);
            while let Some(r) = rows.next()? {
                let handle: String = r.get(0)?;
                let title: String = r.get(1)?;
                let folder: String = r.get(2)?;
                let at: i64 = r.get(3)?;
                let gone: bool = r.get::<_, i64>(4)? != 0;
                let note: String = r.get(5)?;
                if let Some(dir) = q.dir_filter {
                    if !folder_matches(&folder, dir) {
                        continue;
                    }
                }
                out.total_indexed += 1;
                if at >= q.day_start {
                    out.day_count += 1;
                }
                if at >= q.week_start {
                    out.week_count += 1;
                }
                if at >= q.month_start {
                    out.month_count += 1;
                }
                if at >= q.chart_cutoff && at > 0 {
                    out.daily_timestamps.push(at as u64);
                }
                let in_from = q.period_from.is_none_or(|lo| at >= lo);
                let in_to = q.period_to.is_none_or(|hi| at < hi);
                if !(in_from && in_to) {
                    continue;
                }
                let (provider, provider_session, account) = parse_handle(&handle);
                let sayings = parse_sayings(&note);
                out.period_total += 1;
                out.period_sayings = out.period_sayings.saturating_add(sayings);
                if let Some(slot) = provider_slot(provider) {
                    out.by_provider[slot] += 1;
                }
                if !folder.is_empty() {
                    *folders.entry(folder.clone()).or_insert(0) += 1;
                }
                if matched >= q.offset && out.items.len() < limit {
                    out.items.push(TalkItem {
                        handle: handle.clone(),
                        provider: provider.to_string(),
                        provider_session: provider_session.to_string(),
                        account: account.map(str::to_string),
                        title: if title.is_empty() { provider.to_string() } else { title },
                        folder,
                        at: at.max(0) as u64,
                        sayings,
                        gone,
                    });
                } else if matched >= q.offset + limit {
                    out.has_more = true;
                }
                matched += 1;
            }
            let mut by_folder: Vec<(String, u64)> = folders.into_iter().collect();
            by_folder.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            by_folder.truncate(MAX_FOLDERS);
            out.by_folder = by_folder;
            Ok(out)
        };
        self.seen(self.with_reader(ask))
    }
}

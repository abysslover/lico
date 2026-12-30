//! Decision analytics queries over the append-only `answers` table (`stats.rs`): automatic-since counter, all-time totals, timestamped answer stream for local-timezone bucketing, and
//! paginated decided-card drill-down (`자세히 보기`).

use rusqlite::params;

use super::auto::AUTO;
use super::store::Board;
use super::Error;

/// Manual vs automatic decision counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecisionCounts {
    pub manual: u64,
    pub automatic: u64,
}

impl DecisionCounts {
    pub fn add(&mut self, other: DecisionCounts) {
        self.manual = self.manual.saturating_add(other.manual);
        self.automatic = self.automatic.saturating_add(other.automatic);
    }

    pub fn total(self) -> u64 {
        self.manual.saturating_add(self.automatic)
    }
}

/// Filter for who made a decision when drilling down into decided cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ByFilter {
    #[default]
    All,
    Manual,
    Automatic,
}

impl ByFilter {
    pub fn parse(s: &str) -> Option<ByFilter> {
        match s {
            "all" => Some(ByFilter::All),
            "manual" => Some(ByFilter::Manual),
            "automatic" => Some(ByFilter::Automatic),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ByFilter::All => "all",
            ByFilter::Manual => "manual",
            ByFilter::Automatic => "automatic",
        }
    }
}

/// One decided card entry for the Dashboard `자세히 보기` drill-down list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecidedRow {
    pub card: i64,
    pub title: String,
    pub option: String,
    pub by: String,
    pub at: i64,
    pub state: String,
    pub asker: String,
}

impl Board {
    /// Counts automatic decisions (`by = 'auto'`) recorded at or after `since_ms` (unix ms).
    pub fn auto_count_since(&self, since_ms: i64) -> Result<u64, Error> {
        let count: i64 = self.conn.query_row("SELECT count(*) FROM answers WHERE by = ?1 AND at >= ?2", params![AUTO, since_ms], |r| r.get(0))?;
        Ok(count.max(0) as u64)
    }

    /// All-time manual and automatic decision counts across every row in `answers`.
    pub fn decision_totals(&self) -> Result<DecisionCounts, Error> {
        let (manual, automatic): (i64, i64) = self.conn.query_row(
            "SELECT coalesce(sum(CASE WHEN by <> ?1 THEN 1 ELSE 0 END), 0), coalesce(sum(CASE WHEN by = ?1 THEN 1 ELSE 0 END), 0) FROM answers",
            params![AUTO],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(DecisionCounts { manual: manual.max(0) as u64, automatic: automatic.max(0) as u64 })
    }

    /// Every `(at_ms, is_automatic)` row recorded at or after `cutoff_ms`, newest first, for local-timezone day/week/month bucketing.
    pub fn answers_since(&self, cutoff_ms: i64) -> Result<Vec<(i64, bool)>, Error> {
        let mut stmt = self.conn.prepare_cached("SELECT at, by = ?1 FROM answers WHERE at >= ?2 ORDER BY at DESC")?;
        let rows = stmt.query_map(params![AUTO, cutoff_ms], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? != 0)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Total count and top `limit` decided cards matching `[from_ms, to_ms)` and `by`, newest first (`at DESC, seq DESC`).
    pub fn decided_in_range(&self, from_ms: Option<i64>, to_ms: Option<i64>, by: ByFilter, limit: usize) -> Result<(u64, Vec<DecidedRow>), Error> {
        let lo = from_ms.unwrap_or(i64::MIN);
        let hi = to_ms.unwrap_or(i64::MAX);
        let by_clause = match by {
            ByFilter::All => "1 = 1",
            ByFilter::Manual => "a.by <> 'auto'",
            ByFilter::Automatic => "a.by = 'auto'",
        };
        let count_sql = format!("SELECT count(*) FROM answers a WHERE a.at >= ?1 AND a.at < ?2 AND {by_clause}");
        let total: i64 = self.conn.query_row(&count_sql, params![lo, hi], |r| r.get(0))?;
        if limit == 0 || total <= 0 {
            return Ok((total.max(0) as u64, Vec::new()));
        }
        let list_sql = format!(
            "SELECT a.card, c.title, a.option, a.by, a.at, c.state, c.asker \
             FROM answers a JOIN cards c ON c.id = a.card \
             WHERE a.at >= ?1 AND a.at < ?2 AND {by_clause} \
             ORDER BY a.at DESC, a.seq DESC LIMIT ?3"
        );
        let mut stmt = self.conn.prepare(&list_sql)?;
        let rows = stmt
            .query_map(params![lo, hi, limit as i64], |r| {
                Ok(DecidedRow {
                    card: r.get(0)?,
                    title: r.get(1)?,
                    option: r.get(2)?,
                    by: r.get(3)?,
                    at: r.get(4)?,
                    state: r.get(5)?,
                    asker: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((total.max(0) as u64, rows))
    }
}

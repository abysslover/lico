//! Pure view structs and clickable `Action::BoardTab` IDs for Dashboard Decision Analytics (`Decisions`)
//! and Indexed Conversation Reports (`Search`). Mirrors `numbers_view.rs` with zero dependency on `App`,
//! so `board_ui.rs` can carry `Look::Reports(Box<ReportView>)` without creating module cycles.

/// Top-level Dashboard tab index for `Search` (after `NUMBERS` = `Usage`).
pub(crate) const SEARCH: usize = super::numbers_ui::NUMBERS + 1;
/// `Action::BoardTab` IDs (disjoint from `0..=6`, `CLOSE = 50`, `SPANS = 60..63`).
pub(crate) const MAIN_DECISIONS: usize = 10;
pub(crate) const DEC_PERIODS: usize = 70; // 70..74: Daily, Weekly, Monthly, Total
pub(crate) const DEC_DETAILS: usize = 75; // toggle Decision Details (`Details` / `< Summary`)
pub(crate) const DEC_BY: usize = 76; // 76..79: All, Manual, Automatic
pub(crate) const DEC_PREV: usize = 80;
pub(crate) const DEC_NEXT: usize = 81;
pub(crate) const SEARCH_PERIODS: usize = 82; // 82..86: Daily, Weekly, Monthly, All
pub(crate) const SEARCH_WORDS: usize = 86; // quick bridge to full-text `Search words`
pub(crate) const SEARCH_PREV: usize = 87;
pub(crate) const SEARCH_NEXT: usize = 88;
pub(crate) const DEC_BAR_BASE: usize = 100; // 100..160: clickable decision chart bars
pub(crate) const DEC_ITEM_BASE: usize = 200; // 200..300: clickable drilled-down decision cards
pub(crate) const TALK_ITEM_BASE: usize = 300; // 300..400: clickable indexed conversations

pub(crate) const DEC_PERIOD: [(&str, &str); 4] = [("day", "Daily"), ("week", "Weekly"), ("month", "Monthly"), ("all", "Total")];
pub(crate) const SEARCH_PERIOD: [(&str, &str); 4] = [("day", "Daily"), ("week", "Weekly"), ("month", "Monthly"), ("all", "All")];
pub(crate) const BY_FILTER: [(&str, &str); 3] = [("all", "All"), ("manual", "Manual"), ("automatic", "Automatic")];

/// Manual vs automatic counts for one period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecisionCounts {
    pub manual: u64,
    pub automatic: u64,
}

impl DecisionCounts {
    pub(crate) fn total(self) -> u64 {
        self.manual.saturating_add(self.automatic)
    }
}

/// One column in the stacked Manual / Automatic bar chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DecisionCol {
    /// Bucket start date (`YYYY-MM-DD`) passed back to `reports.read` on bar click.
    pub bucket: String,
    /// Short x-axis label (`MM-DD` or `YYYY-MM`).
    pub label: String,
    pub manual: u64,
    pub automatic: u64,
}

/// One decided card returned by `reports.read` (`decisions.items`) for drill-down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DecisionItem {
    pub project_dir: String,
    pub card: i64,
    pub title: String,
    pub option: String,
    pub by: String,
    /// Unix milliseconds when decided.
    pub at: i64,
    pub state: String,
    pub asker: String,
}

impl DecisionItem {
    pub(crate) fn is_auto(&self) -> bool {
        self.by == "auto"
    }
}

/// One column in the Search indexed-conversation daily/weekly/monthly chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TalkCol {
    pub bucket: String,
    pub label: String,
    pub count: u64,
}

/// Top folder count entry from `conversations.by_folder`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FolderCount {
    pub folder: String,
    pub count: u64,
}

/// One indexed conversation from `reports.read` (`conversations.items`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TalkItem {
    pub provider: String,
    pub provider_session: String,
    pub account: Option<String>,
    pub title: String,
    pub folder: String,
    /// Unix seconds.
    pub at: u64,
    pub sayings: u64,
    pub gone: bool,
}

/// Visual summary header rendered inside the `Decisions` tab above the live card list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DecisionSummaryView {
    pub auto_on: bool,
    pub auto_since: Option<i64>,
    pub auto_since_count: u64,
    pub period: usize,
    pub selected: DecisionCounts,
    pub periods: [DecisionCounts; 4], // today, week, month, total
    pub columns: Vec<DecisionCol>,
    pub loading: bool,
}

/// Expanded period/bucket drill-down view rendered inside `Decisions -> Details`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DecisionDrillView {
    pub period: usize,
    pub bucket: Option<String>,
    pub by: usize,
    pub items: Vec<DecisionItem>,
    pub period_total: u64,
    pub offset: u64,
    pub has_more: bool,
    pub loading: bool,
}

/// Indexed conversation report rendered inside the top-level `Search` tab.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SearchView {
    pub ready: bool,
    pub loading: bool,
    pub period: usize,
    pub total_indexed: u64,
    pub counts: [u64; 4], // day, week, month, all
    pub period_total: u64,
    pub period_sayings: u64,
    pub by_provider: [u64; 4], // claude, codex, agy, local
    pub by_folder: Vec<FolderCount>,
    pub columns: Vec<TalkCol>,
    pub items: Vec<TalkItem>,
    pub offset: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ReportKind {
    DecisionSummary(Box<DecisionSummaryView>),
    DecisionDrill(Box<DecisionDrillView>),
    Search(Box<SearchView>),
}

/// Picture drawn by `reports_paint.rs` over `lines` text rows of the Dashboard.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReportView {
    pub kind: ReportKind,
    pub lines: usize,
}

/// Local `HH:MM` of a unix-millisecond timestamp, for `Auto N (since HH:MM)`.
pub(crate) fn hhmm_local(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let c = lico_util::time::civil(secs, lico_util::time::utc_offset(secs));
    format!("{:02}:{:02}", c.hour, c.minute)
}

/// Local `YYYY-MM-DD HH:MM:SS` of a unix-millisecond timestamp.
pub(crate) fn exact_ms_local(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    let secs = ms.div_euclid(1000);
    let c = lico_util::time::civil(secs, lico_util::time::utc_offset(secs));
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute, c.second)
}

/// Local `YYYY-MM-DD HH:MM` of a unix-second timestamp (compact for Search rows).
pub(crate) fn short_secs_local(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    let s = secs as i64;
    let c = lico_util::time::civil(s, lico_util::time::utc_offset(s));
    format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute)
}

/// Short tail of a folder path (last 2 components), or `~` if empty.
pub(crate) fn folder_tail(path: &str) -> String {
    let mut parts: Vec<&str> = path.rsplit('/').filter(|p| !p.is_empty()).take(2).collect();
    parts.reverse();
    if parts.is_empty() { path.to_string() } else { parts.join("/") }
}

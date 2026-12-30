//! State, `reports.read` IPC client, aggregation, and click/hover handlers for Dashboard Decision
//! Analytics (`Decisions`) and Indexed Conversation Reports (`Search`).

use serde_json::{json, Value};

use super::board_ui::Look;
use super::dashboard_ui::{refusal, CardView, Line, Row};
use super::jobs::AsyncJob;
use super::numbers_view::{grouped, PROGRAMS};
use super::reports_view::{
    exact_ms_local, folder_tail, hhmm_local, short_secs_local, DecisionCol, DecisionCounts, DecisionDrillView, DecisionItem, DecisionSummaryView, FolderCount, ReportKind, ReportView, SearchView,
    TalkCol, TalkItem, BY_FILTER, DEC_BAR_BASE, DEC_BY, DEC_DETAILS, DEC_ITEM_BASE, DEC_NEXT, DEC_PERIOD, DEC_PERIODS, DEC_PREV, SEARCH, SEARCH_NEXT, SEARCH_PERIOD, SEARCH_PERIODS, SEARCH_PREV,
    SEARCH_WORDS, TALK_ITEM_BASE,
};
use super::sidebar_chats::ChatEntry;
use super::App;
use lico_usage::{day_from, day_text};

/// Page size requested from `reports.read` (bounded `<= 50` rows in GUI RAM).
const PAGE_LIMIT: u64 = 50;
/// Request timeout for `reports.read` in seconds.
const CALL_TIMEOUT_S: u64 = 15;
/// Maximum chart columns per period (`Day`, `Week`, `Month`, `Total/All`).
const MAX_COLS: [usize; 4] = [31, 27, 7, 12];

/// First day of the Monday-start week containing `day`.
fn week_of(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// First day of the calendar month containing `day`.
fn month_of(day: i64) -> i64 {
    day_from(&format!("{}-01", &day_text(day)[..7])).unwrap_or(day)
}

fn bucket_start(day: i64, period: usize) -> i64 {
    match period {
        0 => day,
        1 => week_of(day),
        _ => month_of(day),
    }
}

fn bucket_label(start: i64, period: usize) -> String {
    let text = day_text(start);
    if period >= 2 { text[..7].to_string() } else { text[5..].to_string() }
}

fn parse_counts(v: &Value) -> DecisionCounts {
    DecisionCounts {
        manual: v["manual"].as_u64().unwrap_or(0),
        automatic: v["automatic"].as_u64().unwrap_or(0),
    }
}

/// Dashboard state for `Decisions` analytics / drill-down and the `Search` indexed conversation tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reports {
    pub loaded: bool,
    pub loading: bool,
    pub pending_req: u64,
    pub today: i64,
    // Decision analytics & drill-down
    pub dec_period: usize,
    pub dec_bucket: Option<String>,
    pub dec_by: usize,
    pub dec_details: bool,
    pub dec_drill: bool,
    pub dec_offset: u64,
    pub dec_period_total: u64,
    pub dec_has_more: bool,
    pub auto_on: bool,
    pub auto_since: Option<i64>,
    pub auto_since_count: u64,
    pub dec_today: DecisionCounts,
    pub dec_week: DecisionCounts,
    pub dec_month: DecisionCounts,
    pub dec_total: DecisionCounts,
    pub dec_days: Vec<(i64, u64, u64)>,
    pub dec_items: Vec<DecisionItem>,
    pub over_bar: Option<usize>,
    // Search indexed conversation report
    pub search_period: usize,
    pub search_offset: u64,
    pub search_period_total: u64,
    pub search_period_sayings: u64,
    pub search_has_more: bool,
    pub conv_ready: bool,
    pub conv_total_indexed: u64,
    pub conv_counts: [u64; 4],
    pub by_provider: [u64; 4],
    pub by_folder: Vec<FolderCount>,
    pub conv_days: Vec<(i64, u64)>,
    pub conv_items: Vec<TalkItem>,
}

impl Reports {
    /// Syncs live `status["automatic"]` fields; resets counter to `0` immediately when `on == false`.
    pub(crate) fn sync_live_auto(&mut self, on: bool, since: Option<i64>, decided_since: u64) {
        self.auto_on = on;
        self.auto_since = if on { since } else { None };
        self.auto_since_count = if on { decided_since } else { 0 };
    }

    /// Absorbs a `reports.read` reply following the exact protocol schema.
    pub(crate) fn absorb(&mut self, reply: &Value) {
        self.loading = false;
        if reply["ok"] != json!(1) {
            return;
        }
        self.loaded = true;
        self.today = reply["today"].as_str().and_then(day_from).unwrap_or(self.today);
        let dec = &reply["decisions"];
        if dec.is_object() {
            let on = dec["auto_on"] == json!(true);
            self.auto_on = on;
            self.auto_since = if on { dec["auto_since"].as_i64() } else { None };
            self.auto_since_count = if on { dec["auto_since_count"].as_u64().unwrap_or(0) } else { 0 };
            self.dec_today = parse_counts(&dec["today"]);
            self.dec_week = parse_counts(&dec["week"]);
            self.dec_month = parse_counts(&dec["month"]);
            self.dec_total = parse_counts(&dec["total"]);
            self.dec_period_total = dec["period_total"].as_u64().unwrap_or(0);
            self.dec_offset = dec["offset"].as_u64().unwrap_or(0);
            self.dec_has_more = dec["has_more"] == json!(true);
            if let Some(days) = dec["days"].as_array() {
                self.dec_days = days
                    .iter()
                    .filter_map(|row| {
                        let arr = row.as_array()?;
                        let d = day_from(arr.first()?.as_str()?)?;
                        Some((d, arr.get(1)?.as_u64().unwrap_or(0), arr.get(2)?.as_u64().unwrap_or(0)))
                    })
                    .collect();
            }
            if let Some(items) = dec["items"].as_array() {
                self.dec_items = items
                    .iter()
                    .filter_map(|it| {
                        Some(DecisionItem {
                            project_dir: it["project_dir"].as_str()?.to_string(),
                            card: it["card"].as_i64()?,
                            title: it["title"].as_str().unwrap_or_default().to_string(),
                            option: it["option"].as_str().unwrap_or_default().to_string(),
                            by: it["by"].as_str().unwrap_or_default().to_string(),
                            at: it["at"].as_i64().unwrap_or(0),
                            state: it["state"].as_str().unwrap_or_default().to_string(),
                            asker: it["asker"].as_str().unwrap_or_default().to_string(),
                        })
                    })
                    .collect();
            }
        }
        let conv = &reply["conversations"];
        if conv.is_object() {
            self.conv_ready = conv["ready"] == json!(true);
            self.conv_total_indexed = conv["total_indexed"].as_u64().unwrap_or(0);
            self.conv_counts = [
                conv["counts"]["day"].as_u64().unwrap_or(0),
                conv["counts"]["week"].as_u64().unwrap_or(0),
                conv["counts"]["month"].as_u64().unwrap_or(0),
                conv["counts"]["all"].as_u64().unwrap_or(0),
            ];
            self.search_period_total = conv["period_total"].as_u64().unwrap_or(0);
            self.search_period_sayings = conv["period_sayings"].as_u64().unwrap_or(0);
            self.search_offset = conv["offset"].as_u64().unwrap_or(0);
            self.search_has_more = conv["has_more"] == json!(true);
            self.by_provider = PROGRAMS.map(|(id, _)| conv["by_provider"][id].as_u64().unwrap_or(0));
            if let Some(folders) = conv["by_folder"].as_array() {
                self.by_folder = folders
                    .iter()
                    .filter_map(|f| Some(FolderCount { folder: f["folder"].as_str()?.to_string(), count: f["count"].as_u64().unwrap_or(0) }))
                    .collect();
            }
            if let Some(days) = conv["days"].as_array() {
                self.conv_days = days
                    .iter()
                    .filter_map(|row| {
                        let arr = row.as_array()?;
                        Some((day_from(arr.first()?.as_str()?)?, arr.get(1)?.as_u64().unwrap_or(0)))
                    })
                    .collect();
            }
            if let Some(items) = conv["items"].as_array() {
                self.conv_items = items
                    .iter()
                    .filter_map(|it| {
                        Some(TalkItem {
                            provider: it["provider"].as_str()?.to_string(),
                            provider_session: it["provider_session"].as_str()?.to_string(),
                            account: it["account"].as_str().map(str::to_string),
                            title: it["title"].as_str().unwrap_or_default().to_string(),
                            folder: it["folder"].as_str().unwrap_or_default().to_string(),
                            at: it["at"].as_u64().unwrap_or(0),
                            sayings: it["sayings"].as_u64().unwrap_or(0),
                            gone: it["gone"] == json!(true),
                        })
                    })
                    .collect();
            }
        }
    }

    pub(crate) fn selected_decision_counts(&self) -> DecisionCounts {
        [self.dec_today, self.dec_week, self.dec_month, self.dec_total][self.dec_period.min(3)]
    }

    /// Bucketed columns for the Decisions stacked bar chart, oldest first.
    pub(crate) fn decision_columns(&self) -> Vec<DecisionCol> {
        if self.dec_days.is_empty() && self.today == 0 {
            return Vec::new();
        }
        let period = self.dec_period.min(3);
        let today = if self.today > 0 { self.today } else { self.dec_days.first().map_or(0, |d| d.0) };
        let oldest = bucket_start(self.dec_days.last().map_or(today, |d| d.0), period);
        let mut starts = Vec::new();
        let mut at = bucket_start(today, period);
        while at >= oldest && starts.len() < MAX_COLS[period] {
            starts.push(at);
            at = bucket_start(at - 1, period);
        }
        let mut cols: Vec<DecisionCol> = starts
            .iter()
            .rev()
            .map(|&s| DecisionCol { bucket: day_text(s), label: bucket_label(s, period), manual: 0, automatic: 0 })
            .collect();
        for &(day, manual, automatic) in &self.dec_days {
            let key = day_text(bucket_start(day, period));
            if let Some(col) = cols.iter_mut().find(|c| c.bucket == key) {
                col.manual = col.manual.saturating_add(manual);
                col.automatic = col.automatic.saturating_add(automatic);
            }
        }
        cols
    }

    /// Bucketed columns for the Search indexed-conversations mini bar chart, oldest first.
    pub(crate) fn conv_columns(&self) -> Vec<TalkCol> {
        if self.conv_days.is_empty() && self.today == 0 {
            return Vec::new();
        }
        let period = self.search_period.min(3);
        let today = if self.today > 0 { self.today } else { self.conv_days.first().map_or(0, |d| d.0) };
        let oldest = bucket_start(self.conv_days.last().map_or(today, |d| d.0), period);
        let mut starts = Vec::new();
        let mut at = bucket_start(today, period);
        while at >= oldest && starts.len() < MAX_COLS[period] {
            starts.push(at);
            at = bucket_start(at - 1, period);
        }
        let mut cols: Vec<TalkCol> = starts
            .iter()
            .rev()
            .map(|&s| TalkCol { bucket: day_text(s), label: bucket_label(s, period), count: 0 })
            .collect();
        for &(day, count) in &self.conv_days {
            let key = day_text(bucket_start(day, period));
            if let Some(col) = cols.iter_mut().find(|c| c.bucket == key) {
                col.count = col.count.saturating_add(count);
            }
        }
        cols
    }

    /// Live automatic counter label (`Auto N (since HH:MM)` while on, `Auto 0 (Attended)` when off).
    pub(crate) fn auto_badge(on: bool, since: Option<i64>, count: u64) -> String {
        if !on {
            return "Auto 0 (Attended)".into();
        }
        match since {
            Some(ms) if ms > 0 => format!("Auto {count} (since {})", hhmm_local(ms)),
            _ => format!("Auto {count}"),
        }
    }

    /// Compact visual summary header lines inside the `Decisions` tab (~10 rows).
    pub(crate) fn summary_lines(&self, live_auto: (bool, Option<i64>, u64)) -> Vec<Line> {
        let (auto_on, auto_since, auto_since_count) = live_auto;
        let selected = self.selected_decision_counts();
        let periods = [self.dec_today, self.dec_week, self.dec_month, self.dec_total];
        let columns = self.decision_columns();
        let badge = Self::auto_badge(auto_on, auto_since, auto_since_count);
        let period_row = DEC_PERIOD
            .iter()
            .enumerate()
            .map(|(i, (_, lbl))| if i == self.dec_period { format!("[{lbl}]") } else { (*lbl).to_string() })
            .collect::<Vec<_>>()
            .join("   ");
        let mut text = vec![
            format!("  Manual {} / Automatic {}   |   {badge}", grouped(selected.manual), grouped(selected.automatic)),
            format!("  {period_row}   |   [Details]"),
            format!(
                "  Daily {}/{}   Weekly {}/{}   Monthly {}/{}   Total {}/{}",
                self.dec_today.manual, self.dec_today.automatic, self.dec_week.manual, self.dec_week.automatic, self.dec_month.manual, self.dec_month.automatic, self.dec_total.manual, self.dec_total.automatic
            ),
        ];
        while text.len() < 10 {
            text.push(" ".into());
        }
        let view = ReportView {
            kind: ReportKind::DecisionSummary(Box::new(DecisionSummaryView {
                auto_on,
                auto_since,
                auto_since_count,
                period: self.dec_period,
                selected,
                periods,
                columns,
                loading: self.loading,
            })),
            lines: text.len(),
        };
        let mut look = Some(Look::Reports(Box::new(view)));
        text.into_iter().map(|t| Line { text: t, row: Row::Nothing, look: look.take().unwrap_or(Look::Under) }).collect()
    }

    /// Expanded Decision Details period/bucket drill-down lines inside `Decisions`.
    pub(crate) fn drill_lines(&self, rows: usize) -> Vec<Line> {
        let heading = match &self.dec_bucket {
            Some(b) => format!("Decisions - {b}"),
            None => format!("Decisions - {}", DEC_PERIOD[self.dec_period.min(3)].1),
        };
        let filters = BY_FILTER
            .iter()
            .enumerate()
            .map(|(i, (_, lbl))| if i == self.dec_by { format!("[{lbl}]") } else { (*lbl).to_string() })
            .collect::<Vec<_>>()
            .join("  ");
        let mut text = vec![format!("  [< Summary]   {heading}   ({} total)   {filters}", grouped(self.dec_period_total)), " ".into()];
        let shown = rows.clamp(6, 18);
        if self.dec_items.is_empty() {
            text.push(format!("  {}", if self.loading { "Loading report..." } else { "No decisions in this period." }));
        } else {
            for item in self.dec_items.iter().take(shown) {
                let kind = if item.is_auto() { "Automatic" } else { "Manual" };
                let when = exact_ms_local(item.at);
                let proj = folder_tail(&item.project_dir);
                text.push(format!("  #{}  {}  [{}]  {}  {}  {when}", item.card, item.title, item.option.to_uppercase(), kind, proj));
            }
        }
        while text.len() < shown + 3 {
            text.push(" ".into());
        }
        let view = ReportView {
            kind: ReportKind::DecisionDrill(Box::new(DecisionDrillView {
                period: self.dec_period,
                bucket: self.dec_bucket.clone(),
                by: self.dec_by,
                items: self.dec_items.clone(),
                period_total: self.dec_period_total,
                offset: self.dec_offset,
                has_more: self.dec_has_more,
                loading: self.loading,
            })),
            lines: text.len(),
        };
        let mut look = Some(Look::Reports(Box::new(view)));
        text.into_iter().map(|t| Line { text: t, row: Row::Nothing, look: look.take().unwrap_or(Look::Under) }).collect()
    }

    /// Lines for the top-level `Search` tab (indexed conversations report + word-search bridge).
    pub(crate) fn search_lines(&self, rows: usize) -> Vec<Line> {
        let period_row = SEARCH_PERIOD
            .iter()
            .enumerate()
            .map(|(i, (_, lbl))| if i == self.search_period { format!("[{lbl}]") } else { (*lbl).to_string() })
            .collect::<Vec<_>>()
            .join("   ");
        let prov = PROGRAMS
            .iter()
            .enumerate()
            .filter(|(i, _)| self.by_provider[*i] > 0)
            .map(|(i, (_, name))| format!("{name} {}", grouped(self.by_provider[i])))
            .collect::<Vec<_>>()
            .join("  ");
        let mut text = vec![
            format!("  Indexed conversations {}   |   In period {}   |   Sayings {}", grouped(self.conv_total_indexed), grouped(self.search_period_total), grouped(self.search_period_sayings)),
            format!("  {period_row}   |   [Search words...]"),
            if prov.is_empty() { " ".into() } else { format!("  Providers: {prov}") },
            " ".into(),
            " ".into(),
            " ".into(),
        ];
        let shown = rows.clamp(8, 22);
        if self.conv_items.is_empty() {
            let msg = if self.loading { "Loading report..." } else if !self.conv_ready && self.loaded { "Search index is still building." } else { "No indexed conversations in this period." };
            text.push(format!("  {msg}"));
        } else {
            for it in self.conv_items.iter().take(shown) {
                let folder = folder_tail(&it.folder);
                let when = short_secs_local(it.at);
                text.push(format!("  {}  {}  ({} sayings)  {folder}  {when}", it.provider, it.title, it.sayings));
            }
        }
        while text.len() < shown + 8 {
            text.push(" ".into());
        }
        let view = ReportView {
            kind: ReportKind::Search(Box::new(SearchView {
                ready: self.conv_ready,
                loading: self.loading,
                period: self.search_period,
                total_indexed: self.conv_total_indexed,
                counts: self.conv_counts,
                period_total: self.search_period_total,
                period_sayings: self.search_period_sayings,
                by_provider: self.by_provider,
                by_folder: self.by_folder.clone(),
                columns: self.conv_columns(),
                items: self.conv_items.clone(),
                offset: self.search_offset,
                has_more: self.search_has_more,
            })),
            lines: text.len(),
        };
        let mut look = Some(Look::Reports(Box::new(view)));
        text.into_iter().map(|t| Line { text: t, row: Row::Nothing, look: look.take().unwrap_or(Look::Under) }).collect()
    }

    pub(crate) fn json(&self, geom: &[(&'static str, usize, [f32; 4])]) -> Value {
        let boxes = |kind: &str| geom.iter().filter(|g| g.0 == kind).map(|g| json!({"id": g.1, "rect": g.2})).collect::<Vec<_>>();
        json!({
            "loaded": self.loaded,
            "loading": self.loading,
            "auto_on": self.auto_on,
            "auto_since": self.auto_since,
            "auto_since_count": self.auto_since_count,
            "dec_period": DEC_PERIOD[self.dec_period.min(3)].0,
            "dec_bucket": self.dec_bucket,
            "dec_by": BY_FILTER[self.dec_by.min(2)].0,
            "dec_details": self.dec_details,
            "dec_drill": self.dec_drill,
            "dec_items": self.dec_items.len(),
            "search_period": SEARCH_PERIOD[self.search_period.min(3)].0,
            "conv_total_indexed": self.conv_total_indexed,
            "conv_items": self.conv_items.len(),
            "bars": boxes("report_bar"),
            "controls": boxes("report_btn"),
        })
    }
}

impl App {
    /// Current live automatic state: `(on, since_ms, decided_since)`, merging `status["automatic"]` with `reports.read`.
    pub(crate) fn live_auto_state(&self) -> (bool, Option<i64>, u64) {
        if self.ui.auto.known {
            let on = self.ui.auto.on;
            let since = if on { self.ui.auto.since } else { None };
            let count = if on { self.ui.auto.decided_since } else { 0 };
            return (on, since, count);
        }
        self.dashboard_ref()
            .map(|d| {
                let on = d.reports.auto_on;
                (on, if on { d.reports.auto_since } else { None }, if on { d.reports.auto_since_count } else { 0 })
            })
            .unwrap_or((false, None, 0))
    }

    /// Sends `reports.read` for either the `Decisions` analytics/drill-down (`for_search == false`) or `Search` (`for_search == true`).
    pub(crate) fn reports_ask(&mut self, for_search: bool) {
        let Some(req) = self.dashboard_mut().map(|d| {
            d.reports.loading = true;
            let (period, offset, bucket, by) = if for_search {
                (SEARCH_PERIOD[d.reports.search_period.min(3)].0, d.reports.search_offset, None, "all")
            } else {
                (DEC_PERIOD[d.reports.dec_period.min(3)].0, d.reports.dec_offset, d.reports.dec_bucket.clone(), BY_FILTER[d.reports.dec_by.min(2)].0)
            };
            let mut req = json!({"op": "reports.read", "period": period, "by": by, "limit": PAGE_LIMIT, "offset": offset});
            if let Some(b) = bucket {
                req["bucket"] = json!(b);
            }
            req
        }) else {
            return;
        };
        if self.ui.proxy.is_none() {
            let reply = self.host_call(req);
            if let Some(d) = self.dashboard_mut() {
                d.reports.absorb(&reply);
            }
            self.dirty = true;
            return;
        }
        let id = self.spawn_host_call(req, CALL_TIMEOUT_S, |req_id| AsyncJob::Reports { req_id });
        if let Some(d) = self.dashboard_mut() {
            d.reports.pending_req = id;
        }
    }

    pub(crate) fn on_reports_async(&mut self, req_id: u64, reply: Value) {
        let live = self.ui.auto.known.then_some((self.ui.auto.on, self.ui.auto.since, self.ui.auto.decided_since));
        let Some(d) = self.dashboard_mut().filter(|d| d.reports.pending_req == req_id) else { return };
        d.reports.pending_req = 0;
        d.reports.absorb(&reply);
        if let Some((on, since, count)) = live {
            d.reports.sync_live_auto(on, since, count);
        }
        self.dirty = true;
    }

    /// Handles clicks on Dashboard report controls (`Action::BoardTab(id)`).
    pub(crate) fn reports_click(&mut self, id: usize) -> bool {
        match id {
            i if (DEC_PERIODS..DEC_PERIODS + DEC_PERIOD.len()).contains(&i) => {
                if let Some(d) = self.dashboard_mut() {
                    d.reports.dec_period = i - DEC_PERIODS;
                    d.reports.dec_bucket = None;
                    d.reports.dec_offset = 0;
                }
                self.reports_ask(false);
            }
            DEC_DETAILS => {
                let open_drill = self.dashboard_mut().map_or(false, |d| {
                    d.reports.dec_details = !d.reports.dec_details;
                    d.reports.dec_drill = d.reports.dec_details;
                    if !d.reports.dec_details {
                        d.reports.dec_bucket = None;
                        d.reports.dec_offset = 0;
                    }
                    d.reports.dec_details
                });
                if open_drill {
                    self.reports_ask(false);
                }
            }
            i if (DEC_BY..DEC_BY + BY_FILTER.len()).contains(&i) => {
                if let Some(d) = self.dashboard_mut() {
                    d.reports.dec_by = i - DEC_BY;
                    d.reports.dec_offset = 0;
                }
                self.reports_ask(false);
            }
            DEC_PREV => {
                let moved = self.dashboard_mut().is_some_and(|d| {
                    if d.reports.dec_offset == 0 {
                        return false;
                    }
                    d.reports.dec_offset = d.reports.dec_offset.saturating_sub(PAGE_LIMIT);
                    true
                });
                if moved {
                    self.reports_ask(false);
                }
            }
            DEC_NEXT => {
                let moved = self.dashboard_mut().is_some_and(|d| {
                    if !d.reports.dec_has_more {
                        return false;
                    }
                    d.reports.dec_offset = d.reports.dec_offset.saturating_add(PAGE_LIMIT);
                    true
                });
                if moved {
                    self.reports_ask(false);
                }
            }
            i if (DEC_BAR_BASE..DEC_BAR_BASE + 60).contains(&i) => {
                let idx = i - DEC_BAR_BASE;
                let bucket = self.dashboard_ref().and_then(|d| d.reports.decision_columns().get(idx).map(|c| c.bucket.clone()));
                let Some(bucket) = bucket else { return false };
                if let Some(d) = self.dashboard_mut() {
                    d.reports.dec_bucket = Some(bucket);
                    d.reports.dec_details = true;
                    d.reports.dec_drill = true;
                    d.reports.dec_offset = 0;
                }
                self.reports_ask(false);
            }
            i if (DEC_ITEM_BASE..DEC_ITEM_BASE + 100).contains(&i) => {
                let idx = i - DEC_ITEM_BASE;
                let target = self.dashboard_ref().and_then(|d| d.reports.dec_items.get(idx).map(|it| (it.project_dir.clone(), it.card)));
                let Some((dir, card)) = target else { return false };
                self.reports_open_card(dir, card);
            }
            i if (SEARCH_PERIODS..SEARCH_PERIODS + SEARCH_PERIOD.len()).contains(&i) => {
                if let Some(d) = self.dashboard_mut() {
                    d.reports.search_period = i - SEARCH_PERIODS;
                    d.reports.search_offset = 0;
                }
                self.reports_ask(true);
            }
            SEARCH_WORDS => self.words_toggle(),
            SEARCH_PREV => {
                let moved = self.dashboard_mut().is_some_and(|d| {
                    if d.reports.search_offset == 0 {
                        return false;
                    }
                    d.reports.search_offset = d.reports.search_offset.saturating_sub(PAGE_LIMIT);
                    true
                });
                if moved {
                    self.reports_ask(true);
                }
            }
            SEARCH_NEXT => {
                let moved = self.dashboard_mut().is_some_and(|d| {
                    if !d.reports.search_has_more {
                        return false;
                    }
                    d.reports.search_offset = d.reports.search_offset.saturating_add(PAGE_LIMIT);
                    true
                });
                if moved {
                    self.reports_ask(true);
                }
            }
            i if (TALK_ITEM_BASE..TALK_ITEM_BASE + 100).contains(&i) => {
                let idx = i - TALK_ITEM_BASE;
                let Some(item) = self.dashboard_ref().and_then(|d| d.reports.conv_items.get(idx).cloned()) else { return false };
                self.reports_open_talk(item);
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    /// Opens a drilled-down decision card via `decision.get` inside the Dashboard.
    fn reports_open_card(&mut self, dir: String, card: i64) {
        let reply = self.host_call(json!({"op": "decision.get", "dir": dir, "card": card}));
        if reply["ok"] != json!(1) {
            self.dashboard_say(&refusal(reply["error"].as_str().unwrap_or("unknown")));
            return;
        }
        let Some(full) = CardView::from_json(&reply) else {
            self.dashboard_say("That card is gone. Look again.");
            return;
        };
        let earlier = reply["answer"]["option"].as_str().map(str::to_string);
        let note = reply["answer"]["note"].as_str().unwrap_or_default().to_string();
        if let Some(d) = self.dashboard_mut() {
            d.dir = dir;
            if let Some(slot) = d.cards.iter_mut().find(|c| c.id == card) {
                *slot = full;
            } else {
                d.cards.push(full);
            }
            (d.expanded, d.earlier, d.earlier_note, d.chosen, d.changing, d.scroll, d.focus, d.tell) = (Some(card), earlier, note, None, false, [0; 2], None, true);
            d.line.clear();
        }
        self.ed.clear();
        self.preedit.clear();
    }

    /// Opens/resumes an indexed conversation clicked in the `Search` tab using the existing Chats flow.
    fn reports_open_talk(&mut self, item: TalkItem) {
        if item.gone {
            self.ui.flash = Some("Deleted: there is nothing to open.".into());
            self.dirty = true;
            return;
        }
        let cwd = (!item.folder.is_empty() && !item.folder.contains("<hidden>")).then_some(item.folder);
        let open_session = self
            .ui
            .sidebar
            .chats
            .items
            .iter()
            .find(|c| c.provider == item.provider && c.provider_session == item.provider_session)
            .and_then(|c| c.open_session.clone());
        let entry = ChatEntry {
            provider: item.provider,
            provider_session: item.provider_session,
            account: item.account,
            account_label: None,
            ssh_host: None,
            cwd,
            global: false,
            title: item.title,
            updated_at: item.at,
            open_session,
            open_state: None,
            running_elsewhere: false,
            subagents: 0,
            deleted: false,
            archived: false,
        };
        self.panel_close();
        self.chats_activate_via(entry, "gui:search");
    }

    /// Repaints when the pointer moves onto another decision or search chart bar.
    pub(crate) fn reports_hover_moved(&mut self) -> bool {
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let over = self
            .ui
            .toolbar_geom
            .board
            .iter()
            .find(|g| g.0 == "report_bar" && x >= g.2[0] && x < g.2[2] && y >= g.2[1] && y < g.2[3])
            .map(|g| g.1);
        self.dashboard_mut()
            .filter(|d| d.tab == SEARCH || d.tab < super::numbers_ui::NUMBERS)
            .is_some_and(|d| std::mem::replace(&mut d.reports.over_bar, over) != over)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/reports_ui_tests.rs"]
mod tests;

//! `M33-P21` (the owner's words of 2026-12-27): the tab `Usage` of the Dashboard. How many tokens each program used by day, week and month, how many conversations are open, ended and put away, and
//! how much of them the search index holds. The numbers are the host's (`numbers.read`); here they are put together for the screen, once as lines of text (a table: the model for the keys, the dump
//! and the tests, and what shows when the window is too small) and once as `View`, which `numbers_paint.rs` draws over those lines. While the host counts, one request waits there and comes back when
//! there is more to show; when it is done nothing asks any more.

use serde_json::{json, Value};

use super::board_ui::Look;
use super::dashboard_ui::{Line, Row, TABS};
use super::jobs::AsyncJob;
use super::numbers_view::{grouped, short, total_with_cache, work, Column, Used, View, MODES_LABEL, PROGRAMS, SPAN};
use super::App;
use lico_usage::{day_from, day_text};

/// The place of this tab after the four of the cards.
pub(crate) const NUMBERS: usize = TABS.len();
pub(crate) const TITLE: &str = "Usage";

/// How long the host holds a request while it counts, and how long the window waits for it.
const HOLD_MS: u64 = 15_000;
const HOLD_WAIT: u64 = 40;

/// What the host said last.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbers {
    pub rev: u64,
    pub today: i64,
    /// The newest day first; none: nothing was counted yet.
    pub days: Option<Vec<(i64, Used)>>,
    /// The bytes read and to read of the count that runs.
    pub counting: Option<(u64, u64)>,
    /// Open, at work, ended, put away.
    pub sessions: Option<[u64; 4]>,
    /// Whether the index is being built, how many conversations it holds as they are now, and of how many.
    pub index: Option<(bool, u64, u64)>,
    /// The span on the screen (its place in `SPAN`).
    pub span: usize,
    /// Chart mode: `0 = By tier` (default), `1 = By program`.
    pub mode: usize,
    /// Whether `Cached read` is included in the bar stacks (default `true`).
    pub show_cached: bool,
    /// Optional program filter in `By tier` mode (`None` = all programs).
    pub program: Option<usize>,
    /// The request at the host is one for these numbers (else it waits for the cards).
    pub asking: bool,
    /// The column under the pointer: another one is drawn again.
    pub over: Option<usize>,
}

impl Default for Numbers {
    fn default() -> Self {
        Self {
            rev: 0,
            today: 0,
            days: None,
            counting: None,
            sessions: None,
            index: None,
            span: 0,
            mode: 0,
            show_cached: true,
            program: None,
            asking: false,
            over: None,
        }
    }
}

fn add(sum: &mut Used, more: &Used) {
    for (s, m) in sum.iter_mut().flatten().zip(more.iter().flatten()) {
        *s = s.saturating_add(*m);
    }
}

/// The first day of the week (a Monday) and of the month that `day` is in.
fn week_of(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7) // (day 0 was a Thursday)
}

fn month_of(day: i64) -> i64 {
    day_from(&format!("{}-01", &day_text(day)[..7])).unwrap_or(day)
}

impl Numbers {
    /// Takes an answer of the host; what it does not say stays as it was.
    fn absorb(&mut self, reply: &Value) {
        self.rev = reply["rev"].as_u64().unwrap_or(self.rev);
        self.today = reply["today"].as_str().and_then(day_from).unwrap_or(self.today);
        if let Some(days) = reply["days"].as_array() {
            let used = |row: &Value| {
                PROGRAMS.map(|(id, _)| {
                    [
                        row["used"][id][0].as_u64().unwrap_or(0),
                        row["used"][id][1].as_u64().unwrap_or(0),
                        row["used"][id][2].as_u64().unwrap_or(0),
                        row["cache_write"][id].as_u64().unwrap_or(0),
                    ]
                })
            };
            self.days = Some(days.iter().filter_map(|row| Some((day_from(row["day"].as_str()?)?, used(row)))).collect());
        }
        self.counting = reply["counting"]["of"].as_u64().map(|of| (reply["counting"]["read"].as_u64().unwrap_or(0), of));
        let count = |part: &str, key: &str| reply[part][key].as_u64();
        if let (Some(open), Some(working), Some(ended), Some(archived)) = (count("sessions", "open"), count("sessions", "working"), count("sessions", "ended"), count("sessions", "archived")) {
            self.sessions = Some([open, working, ended, archived]);
        }
        if let (Some(held), Some(of)) = (count("index", "held"), count("index", "of")) {
            self.index = Some((reply["index"]["building"] == json!(true), held, of));
        }
    }

    /// The columns of the span on the screen, the oldest first; the days nobody worked on are there too, with nothing in them. The oldest shown is not older than the first day that was counted.
    pub(crate) fn columns(&self) -> Option<Vec<Column>> {
        let days = self.days.as_ref()?;
        let first = |day: i64| [day, week_of(day), month_of(day)][self.span];
        let oldest = first(days.last().map_or(self.today, |d| d.0));
        let mut starts = Vec::new();
        let mut at = first(self.today);
        while at >= oldest && starts.len() < SPAN[self.span].1 {
            starts.push(at);
            at = first(at - 1);
        }
        let mut columns: Vec<Column> = starts.iter().rev().map(|start| Column { name: if self.span == 2 { day_text(*start)[..7].into() } else { day_text(*start)[5..].into() }, used: Used::default() }).collect();
        for (day, used) in days {
            if let Some(i) = starts.iter().rev().position(|s| *s == first(*day)) {
                add(&mut columns[i].used, used);
            }
        }
        Some(columns)
    }

    /// Today, this week (from Monday) and this month.
    fn sums(&self) -> [Used; 3] {
        let from = [self.today, week_of(self.today), month_of(self.today)];
        from.map(|from| {
            let mut sum = Used::default();
            self.days.iter().flatten().filter(|d| d.0 >= from && d.0 <= self.today).for_each(|d| add(&mut sum, &d.1));
            sum
        })
    }

    /// The tab in the window's dump: what was counted, and the boxes of the spans, controls and columns.
    pub(crate) fn json(&self, tab: Option<Value>, geom: &[(&'static str, usize, [f32; 4])]) -> Value {
        let boxes = |kind: &str| geom.iter().filter(|g| g.0 == kind).map(|g| json!(g.2)).collect::<Vec<_>>();
        let columns: Option<Vec<Value>> = self.columns().map(|all| all.iter().map(|c| json!([c.name, c.used])).collect());
        json!({
            "rect": tab, "span": SPAN[self.span].0, "mode": MODES_LABEL[self.mode.min(1)],
            "show_cached": self.show_cached, "program": self.program.map(|p| PROGRAMS[p].0),
            "counting": self.percent(), "sessions": self.sessions, "index": self.index,
            "columns": columns, "spans": boxes("span"), "modes": boxes("mode"),
            "cached": boxes("cached"), "filter": boxes("filter"), "drawn": boxes("column"), "sums": self.sums()
        })
    }

    fn percent(&self) -> Option<u8> {
        self.counting.map(|(read, of)| (read.min(of) * 100).checked_div(of).unwrap_or(0) as u8)
    }

    /// The lines of the tab under the row of the tabs: `rows` lines of the table of the columns (the newest first). The first one carries what is drawn over all of them.
    pub(crate) fn lines(&self, rows: usize, focused: bool) -> Vec<Line> {
        let mut text: Vec<(String, Row)> = Vec::new();
        let mut line = |words: String, row: Row| text.push((words, row));
        let [open, working, ended, archived] = self.sessions.unwrap_or_default();
        line(format!("  Conversations   {open} open ({working} at work)   {ended} ended   {archived} put away"), Row::Nothing);
        let (building, held, of) = self.index.unwrap_or_default();
        line(format!("  Search index   {} of {} conversations{}", grouped(held), grouped(of), if building { "   being built" } else { "" }), Row::Nothing);
        line(" ".into(), Row::Nothing);
        line(" ".into(), Row::Nothing);
        line(format!("  {}", SPAN.iter().enumerate().map(|(i, s)| if i == self.span { format!("[{}]", s.0) } else { s.0.to_string() }).collect::<Vec<_>>().join("   ")), Row::Spans);
        line(self.percent().map_or_else(|| " ".into(), |p| format!("  Reading the records of the programs: {p}%")), Row::Nothing);
        let each = |used: &Used| PROGRAMS.iter().zip(used).filter(|(_, u)| work(u) > 0).map(|(p, u)| format!("   {} {}", p.1, short(work(u)))).collect::<String>();
        let columns = self.columns();
        let shown: Vec<String> = columns.iter().flatten().rev().take(rows).map(|c| format!("  {}{}", c.name, each(&c.used))).collect();
        for i in 0..rows {
            line(shown.get(i).cloned().unwrap_or_else(|| " ".into()), Row::Nothing);
        }
        let sums = self.sums();
        for (name, sum) in ["Today", "This week", "This month"].iter().zip(&sums) {
            line(format!("  {name}{}", each(sum)), Row::Nothing);
        }
        for _ in 0..3 {
            line(" ".into(), Row::Nothing); // (the picture's table has a line for each program)
        }
        let view = View {
            sessions: self.sessions,
            index: self.index,
            counting: self.percent(),
            span: self.span,
            mode: self.mode,
            show_cached: self.show_cached,
            program: self.program,
            columns,
            sums,
            lines: text.len(),
            focused,
        };
        let mut look = Some(Look::Numbers(Box::new(view)));
        text.into_iter().map(|(text, row)| Line { text, row, look: look.take().unwrap_or(Look::Under) }).collect()
    }
}

impl App {
    fn numbers_mut(&mut self) -> Option<&mut Numbers> {
        self.dashboard_mut().filter(|d| d.tab == NUMBERS).map(|d| &mut d.numbers)
    }

    /// Asks for the numbers; `again`: for those that follow the ones on the screen, while the host counts. The window does not wait for the answer.
    pub(super) fn numbers_ask(&mut self, again: bool) {
        let Some(n) = self.numbers_mut() else { return };
        n.asking = true;
        let request = if again { json!({"op": "numbers.read", "after_rev": n.rev, "hold_ms": HOLD_MS}) } else { json!({"op": "numbers.read"}) };
        if self.ui.proxy.is_none() {
            if !again {
                let reply = self.host_call(request); // (the tests of the model: nothing would bring an answer later)
                self.numbers_absorb(&reply);
            }
            return;
        }
        let id = self.spawn_host_call(request, HOLD_WAIT, |req_id| AsyncJob::Dashboard { req_id });
        if let Some(d) = self.dashboard_mut() {
            d.held = id;
        }
    }

    /// An answer for the tab `Usage`: true when the host goes on counting.
    fn numbers_absorb(&mut self, reply: &Value) -> bool {
        let Some(n) = self.numbers_mut() else { return false };
        if reply["unchanged"] != json!(true) {
            n.absorb(reply);
        }
        n.asking = n.counting.is_some();
        n.asking
    }

    /// The request that was out came back while this tab is on the screen. False when it was not one for the numbers.
    pub(super) fn numbers_came(&mut self, reply: &Value) -> bool {
        if !self.numbers_mut().is_some_and(|n| n.asking) {
            return false;
        }
        if self.numbers_absorb(reply) {
            self.numbers_ask(true);
        } else {
            self.dashboard_watch(); // (from here on the one request waits for the cards, as on the other tabs)
        }
        self.dirty = true;
        true
    }

    /// The pointer moved: whether it is over another column of the picture than before.
    pub(crate) fn numbers_hover_moved(&mut self) -> bool {
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let over = self.ui.toolbar_geom.board.iter().find(|g| g.0 == "column" && x >= g.2[0] && x < g.2[2] && y >= g.2[1] && y < g.2[3]).map(|g| g.1);
        self.numbers_mut().is_some_and(|n| std::mem::replace(&mut n.over, over) != over)
    }

    /// Another span: the one after it, or the one named.
    pub(super) fn numbers_span(&mut self, to: Option<usize>, by: isize) {
        if let Some(n) = self.numbers_mut() {
            n.span = to.unwrap_or_else(|| (n.span as isize + by).rem_euclid(SPAN.len() as isize) as usize).min(SPAN.len() - 1);
            self.dirty = true;
        }
    }

    /// Switches between `By tier` (0) and `By program` (1).
    pub(super) fn numbers_mode(&mut self, to: usize) {
        if let Some(n) = self.numbers_mut() {
            n.mode = to.min(1);
            self.dirty = true;
        }
    }

    /// Toggles `Cached read` visibility in the bar chart.
    pub(super) fn numbers_toggle_cached(&mut self) {
        if let Some(n) = self.numbers_mut() {
            n.show_cached = !n.show_cached;
            self.dirty = true;
        }
    }

    /// Cycles the program filter in `By tier` mode (`None` -> seen programs -> `None`).
    pub(super) fn numbers_cycle_program(&mut self) {
        if let Some(n) = self.numbers_mut() {
            let mut seen: Vec<usize> = Vec::new();
            for p in 0..PROGRAMS.len() {
                if p < 2 || n.days.iter().flatten().any(|(_, u)| total_with_cache(&u[p]) > 0) {
                    seen.push(p);
                }
            }
            n.program = match n.program {
                None => seen.first().copied(),
                Some(cur) => seen.iter().position(|p| *p == cur).and_then(|i| seen.get(i + 1).copied()),
            };
            self.dirty = true;
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/numbers_ui_tests.rs"]
mod tests;

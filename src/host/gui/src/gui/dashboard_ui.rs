//! `M27-P04`: the Dashboard of a work directory (the owner's words of 2026-12-09: a directory is a project, the Dashboard is opened from the toolbar and belongs to the directory of the session on the
//! screen). The screen shows the decision cards of the project's board (`decision.list`), a line for each and few words beside it (`M31-P11`, the owner's words of 2026-12-26: as little text as can
//! be); a press on a card shows that card alone, the screen a question has that comes up by itself (`question.rs`): the person chooses an option, writes a note if they like and presses `Send` once
//! (`decision.answer`). An answer can be changed afterwards (`decision.change`): the session is told in one short line, and a tick box says whether (the person unticks it when they told the session
//! in the chat). The host's board is the only place a card lives; nothing is kept here.

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::board_ui::{Look, Mark, TabLook};
use super::chatcard::age_label;
use super::controls::wrap_cols;
use super::numbers_ui::{Numbers, NUMBERS, TITLE};
use super::numbers_view::{CACHE_TOGGLE, CLOSE, MODES, PROG_FILTER, SPAN, SPANS};
use super::panel::{Panel, Step};
use super::reports_ui::Reports;
use super::reports_view::{MAIN_DECISIONS, SEARCH};
use super::App;

/// How many cards the screen shows at once (it has no scrolling): Page Up and Page Down turn.
pub(crate) const VISIBLE: usize = 5;
/// The longest a title, a note or a body line is shown (a longer one is cut).
const SHOWN: usize = 110;
/// The longest a title is: what the board takes, so that an open card has it whole (its line in the list is one row).
const TITLE_SHOWN: usize = 200;
/// The id of the person's own words among the options.
pub(crate) const OTHER: &str = "other";

/// One option of a card as the host gives it (an agent's card has `{id, text, pro, con}`; a card of P01 has plain words, which are their own ids).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opt {
    pub id: String,
    pub text: String,
    pub pro: String,
    pub con: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardView {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub asker: String,
    /// When it was asked, in seconds.
    pub at: u64,
    pub state: String,
    pub options: Vec<Opt>,
    pub recommendation: String,
    pub if_undecided: String,
    pub not_approved: String,
    /// The delivery of the answer: `told`, `waiting`, `seen`..., empty for a card that was not answered.
    pub delivery: String,
    pub revision: u64,
    /// The session that amended the card after it was answered (the card is then open again), and what it said.
    pub amended_by: String,
    /// The words of the answer that stands, as the list carries them.
    pub answer: String,
    /// The answer that stands was decided automatically; an earlier one was, and the person decided since (`M33-P48`).
    pub automatic: bool,
    pub was_automatic: bool,
}

/// What a line of the screen stands for, for a click.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Row {
    Nothing,
    Card(usize),
    Option(String),
    /// A further line of an option: a press on it chooses the option, the arrows go past it.
    Part(String),
    Send,
    Change,
    /// An automatic decision is what the person wants (`M33-P48`).
    Keep,
    Tell,
    Earlier,
    Later,
    /// `Later` (the screen of one question, `question.rs`).
    PutOff,
    /// From a card back to the list.
    Back,
    /// The line of the day, the week and the month of the tab `Usage`: the same keys.
    Spans,
    /// The line of the tabs: Left and Right choose one when the arrows are on it, a press goes to the next.
    Tabs,
    /// The card sub-filter row inside `Decisions`.
    SubTabs,
}

/// One line of the screen: its text (the model), what a press on it does, and how the window draws it over the text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    pub row: Row,
    pub look: Look,
}

/// The tabs of the Dashboard as the host names them, and the words the screen gives them.
pub(crate) const TABS: [(&str, &str); 5] = [("unanswered", "Unanswered"), ("recorded", "Recorded"), ("decided", "Decided"), ("all", "All"), ("automatic", "Automatic")];
/// The tab of the decisions that were made automatically and that the person has not kept or changed yet (`M33-P48`). Its cards stand in one of the others too.
pub(crate) const AUTOMATIC: usize = 4;
/// Who gave an answer that nobody gave (`lico_board::auto::AUTO`).
const AUTO: &str = "auto";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dashboard {
    pub dir: String,
    pub cards: Vec<CardView>,
    pub top: usize,
    /// The line of the rows the arrows are on (none: the keys are on the input line).
    pub focus: Option<usize>,
    pub expanded: Option<i64>,
    pub chosen: Option<String>,
    /// The person is changing the answer of the expanded card; `tell` is the tick box.
    pub changing: bool,
    pub tell: bool,
    /// What the screen says after the last action or when something failed.
    pub line: String,
    /// The answer the expanded card has now (the option id), when it was answered, and the person's note with it.
    pub earlier: Option<String>,
    pub earlier_note: String,
    /// The tab on the screen (`0..5` card sub-tabs inside `Decisions`, `NUMBERS` = `Usage`, `SEARCH` = `Search`) and the counts of all as the host last said them.
    pub tab: usize,
    /// The card sub-tab (`0..5`) remembered when switching away to `Usage` or `Search`.
    pub card_tab_idx: usize,
    pub counts: Option<[u64; TABS.len()]>,
    /// The revision of the board the cards were read at, the cursor of the page after this one, and the cursors of the pages left behind (the first page has none).
    pub rev: u64,
    pub next: Option<String>,
    pub trail: Vec<String>,
    /// How many cards a page holds (what the height holds; none: `VISIBLE`) and the number of the request the host holds until the board changes (none: 0).
    pub per_page: usize,
    pub held: u64,
    /// The screen of one question that came up by itself (`question.rs`): the expanded card alone.
    pub solo: bool,
    /// Unsubmitted note draft saved while the Dashboard tab is parked (`M33-P78`).
    pub note_draft: String,
    /// How many lines of the background of the open card and of its choices are above those in sight (`cardscroll.rs`). While a card is open `focus` counts its lines whole, those out of sight too.
    pub scroll: [usize; 2],
    /// The tab `Usage` (`numbers_ui.rs`).
    pub numbers: Numbers,
    /// Decision analytics / drill-down and the `Search` indexed conversation report (`reports_ui.rs`).
    pub reports: Reports,
}

/// `text` on one line, cut at `SHOWN` characters.
fn shown(text: &str) -> String {
    lico_search::bot_find::clean(text, SHOWN)
}

/// `text` in one row of `cols` cells: what does not fit is left out, and three points say so.
pub(super) fn one_row(text: &str, cols: usize) -> String {
    let mut rows = wrap_cols(text, cols.saturating_sub(1));
    if rows.len() > 1 { rows.swap_remove(0) + "\u{2026}" } else { rows.pop().unwrap_or_default() }
}

/// The sentence for a word the host refused with.
pub(crate) fn refusal(code: &str) -> String {
    match code {
        "stale" | "ver_conflict" | "not_open" | "already_answered" => "This card changed. Look again.".into(),
        "unknown_option" | "bad_option" => "That option is not on this card. Look again.".into(),
        "unknown_project_or_card" | "not_found" => "That card is gone. Look again.".into(),
        "host_unreachable" | "host_timeout" => "The host did not answer in time.".into(),
        other => format!("Not sent: {}.", lico_gui_primitives::words::clause(other)),
    }
}

impl CardView {
    pub(crate) fn from_json(v: &Value) -> Option<CardView> {
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let options = v["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| match o {
                Value::String(s) => Some(Opt { id: s.clone(), text: s.clone(), ..Opt::default() }),
                Value::Object(m) => {
                    let get = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                    let id = get("id");
                    (!id.is_empty()).then(|| Opt { id, text: get("text"), pro: get("pro"), con: get("con") })
                }
                _ => None,
            })
            .collect();
        Some(CardView {
            id: v["card"].as_i64()?,
            title: lico_search::bot_find::clean(&text("title"), TITLE_SHOWN),
            body: text("body"),
            asker: text("asker"),
            at: v["created_at"].as_u64().unwrap_or(0) / 1000,
            state: text("state"),
            options,
            recommendation: text("recommendation"),
            if_undecided: text("if_undecided"),
            not_approved: text("not_approved"),
            delivery: v["delivery"]["state"].as_str().or_else(|| v["delivery"].as_str()).unwrap_or_default().to_string(),
            revision: v["revision"].as_u64().unwrap_or(1),
            amended_by: text("amended_by"),
            answer: shown(v["answer"].as_str().unwrap_or_default()),
            automatic: v["by"] == AUTO || v["answer"]["by"] == AUTO,
            was_automatic: v["earlier"].as_array().into_iter().flatten().any(|a| a["by"] == AUTO),
        })
    }
}

impl Dashboard {
    /// How many cards are open, waiting and answered, for the window's dump. The host's counts when it gave them (waiting is the Recorded tab, answered is Recorded and Decided), else counted from the cards held.
    fn counts(&self) -> (usize, usize, usize) {
        if let Some(c) = self.counts {
            return (c[0] as usize, c[1] as usize, (c[1] + c[2]) as usize);
        }
        let open = self.cards.iter().filter(|c| c.state == "open").count();
        let waiting = self.cards.iter().filter(|c| c.delivery == "waiting").count();
        let answered = self.cards.iter().filter(|c| c.state != "open" && c.state != "withdrawn").count();
        (open, waiting, answered)
    }

    /// The tabs' counts: the host's, else counted from the cards held.
    pub(crate) fn tab_counts(&self) -> [u64; TABS.len()] {
        self.counts.unwrap_or_else(|| {
            let mut c = [0u64; TABS.len()];
            for card in &self.cards {
                c[card.mark_tab()] += 1;
                c[3] += 1;
                c[AUTOMATIC] += u64::from(card.automatic);
            }
            c
        })
    }

    /// The name the host has for the tab of the cards that is on the screen (on the tab `Usage`: the first one, whose count is what matters there).
    pub(crate) fn card_tab(&self) -> &'static str {
        TABS.get(self.tab).unwrap_or(&TABS[0]).0
    }

    /// How many cards a page holds.
    pub(crate) fn per(&self) -> usize {
        if self.per_page == 0 {
            VISIBLE
        } else {
            self.per_page
        }
    }

    /// The lines of the screen and what each stands for. `now` counts the ages from; `name` gives the words of a session for the id that asked.
    #[cfg(test)]
    pub(crate) fn rows(&self, now: u64, name: &dyn Fn(&str) -> String) -> Vec<(String, Row)> {
        self.lines(now, name).into_iter().map(|l| (l.text, l.row)).collect()
    }

    /// The top-level 3 tabs in exact order: `Decisions`, `Usage`, `Search`.
    pub(crate) fn main_tabs() -> [usize; 3] {
        [MAIN_DECISIONS, NUMBERS, SEARCH]
    }

    /// Which of the 3 top-level tabs is active (`MAIN_DECISIONS`, `NUMBERS`, or `SEARCH`).
    pub(crate) fn active_main_tab(&self) -> usize {
        if self.tab < NUMBERS { MAIN_DECISIONS } else { self.tab }
    }

    /// The card sub-filter tabs inside `Decisions`: Unanswered and Decided always, Automatic and Recorded while they hold a card, All when it says more than one of the others; the one on the screen always.
    pub(crate) fn shown_tabs(&self) -> Vec<usize> {
        let c = self.tab_counts();
        let filled = c[..3].iter().filter(|n| **n > 0).count();
        [0, AUTOMATIC, 1, 2, 3]
            .into_iter()
            .filter(|i| (*i == self.tab && self.tab < NUMBERS) || matches!(i, 0 | 2) || (matches!(i, 1 | &AUTOMATIC) && c[*i] > 0) || (*i == 3 && filled > 1))
            .collect()
    }

    /// Next/prev top-level tab (`Decisions | Usage | Search`).
    fn main_tab_beside(&self, by: isize, round: bool) -> usize {
        let tabs = Self::main_tabs();
        let cur = self.active_main_tab();
        let at = tabs.iter().position(|t| *t == cur).unwrap_or(0) as isize + by;
        let last = tabs.len() as isize - 1;
        tabs[if round { at.rem_euclid(last + 1) } else { at.clamp(0, last) } as usize]
    }

    /// Next/prev card sub-tab inside `Decisions`.
    fn sub_tab_beside(&self, by: isize, round: bool) -> usize {
        let tabs = self.shown_tabs();
        let at = tabs.iter().position(|t| *t == self.tab).unwrap_or(0) as isize + by;
        let last = tabs.len() as isize - 1;
        tabs[if round { at.rem_euclid(last + 1) } else { at.clamp(0, last) } as usize]
    }

    /// Whether the note of a card can be typed now: a card is open that can be answered, or whose answer is being changed.
    pub(crate) fn takes_a_note(&self) -> bool {
        self.expanded.and_then(|id| self.cards.iter().find(|c| c.id == id)).is_some_and(|c| c.state == "open" || self.changing)
    }

    /// The lines of the list with their looks using the Dashboard's own `reports` auto state.
    #[cfg(test)]
    pub(crate) fn lines(&self, now: u64, name: &dyn Fn(&str) -> String) -> Vec<Line> {
        let live = (self.reports.auto_on, self.reports.auto_since, self.reports.auto_since_count);
        self.lines_with_auto(now, name, live)
    }

    /// The lines of the list with their looks: top-level 3 tabs (`Decisions | Usage | Search`), then the active section.
    pub(crate) fn lines_with_auto(&self, now: u64, name: &dyn Fn(&str) -> String, live_auto: (bool, Option<i64>, u64)) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let space = |lines: &mut Vec<Line>| lines.push(Line { text: " ".into(), row: Row::Nothing, look: Look::Plain });
        let counts = self.tab_counts();
        let active_main = self.active_main_tab();
        let main_tabs = vec![
            TabLook { at: MAIN_DECISIONS, name: "Decisions".into(), count: counts[0], active: active_main == MAIN_DECISIONS, focused: false },
            TabLook { at: NUMBERS, name: TITLE.into(), count: 0, active: active_main == NUMBERS, focused: false },
            TabLook { at: SEARCH, name: "Search".into(), count: 0, active: active_main == SEARCH, focused: false },
        ];
        let words = |t: &TabLook| if t.count > 0 { format!("{} {}", t.name, t.count) } else { t.name.clone() };
        let tab_text = main_tabs.iter().map(|t| if t.active { format!("[{}]", words(t)) } else { words(t) }).collect::<Vec<_>>().join("   ");
        lines.push(Line { text: tab_text, row: Row::Tabs, look: Look::Tabs(main_tabs) });
        space(&mut lines);
        if !self.line.is_empty() {
            lines.push(Line { text: format!("  {}", self.line), row: Row::Nothing, look: Look::Dim(self.line.clone()) });
            space(&mut lines);
        }
        if self.tab == NUMBERS {
            let at = lines.len();
            let mut body = self.numbers.lines((2 * self.per()).saturating_sub(11).clamp(6, 16), false);
            let spans = body.iter().position(|l| l.row == Row::Spans).map(|i| i + at);
            if let Some(Line { look: Look::Numbers(view), .. }) = body.first_mut() {
                view.focused = self.focus.is_some() && self.focus == spans;
            }
            lines.append(&mut body);
            if self.focus == Some(0) {
                lines[0].look.focus(active_main);
            }
            return lines;
        }
        if self.tab == SEARCH {
            lines.append(&mut self.reports.search_lines((2 * self.per()).clamp(10, 22)));
            if self.focus == Some(0) {
                lines[0].look.focus(active_main);
            }
            return lines;
        }
        // Decisions section: either expanded Details drill-down or compact visual summary + live cards below.
        let sub_tabs: Vec<TabLook> = self
            .shown_tabs()
            .into_iter()
            .map(|at| TabLook { at, name: TABS[at].1.to_string(), count: counts[at], active: !self.reports.dec_drill && at == self.tab, focused: false })
            .collect();
        let sub_text = sub_tabs.iter().map(|t| if t.active { format!("[{}]", words(t)) } else { words(t) }).collect::<Vec<_>>().join("   ");
        if self.reports.dec_details && self.reports.dec_drill {
            lines.push(Line { text: sub_text, row: Row::SubTabs, look: Look::SubTabs(sub_tabs) });
            space(&mut lines);
            lines.append(&mut self.reports.drill_lines((2 * self.per()).clamp(8, 18)));
            if let Some(at) = self.focus.filter(|f| *f < lines.len()) {
                lines[at].look.focus(if at == 0 { active_main } else { self.tab });
            }
            return lines;
        }
        lines.append(&mut self.reports.summary_lines(live_auto));
        space(&mut lines);
        lines.push(Line { text: sub_text, row: Row::SubTabs, look: Look::SubTabs(sub_tabs) });
        space(&mut lines);
        if self.cards.is_empty() {
            let said = match (counts[3], self.tab) {
                (0, _) => "No cards yet. An agent asks here when it needs your decision.",
                (_, 0) => "Nothing waits for you.",
                (_, AUTOMATIC) => "You have looked at every automatic decision.",
                _ => "Nothing here.",
            };
            space(&mut lines);
            lines.push(Line { text: format!("  {said}"), row: Row::Nothing, look: Look::Middle(said.into()) });
        }
        if self.top > 0 || !self.trail.is_empty() {
            lines.push(Line { text: "  < Newer   (Page Up)".into(), row: Row::Earlier, look: Look::Pager { label: "< Newer".into(), focused: false } });
            space(&mut lines);
        }
        for (i, card) in self.cards.iter().enumerate().skip(self.top).take(self.per()) {
            let (word, mark) = card.state_word();
            let (who, ago) = (name(&card.asker), age_label(now, card.at));
            let tail = card.outcome();
            let text = format!("  {word:<9}  {}{}{tail}   {who}   {ago}", card.title, if tail.is_empty() { "" } else { "   " });
            lines.push(Line { text, row: Row::Card(i), look: Look::Row { mark, cells: vec![String::new(), card.title.clone(), who, ago], tail, focused: false } });
            space(&mut lines);
        }
        if self.top + self.per() < self.cards.len() || self.next.is_some() {
            lines.push(Line { text: "  Older >   (Page Down)".into(), row: Row::Later, look: Look::Pager { label: "Older >".into(), focused: false } });
        }
        if let Some(at) = self.focus.filter(|f| *f < lines.len()) {
            lines[at].look.focus(if at == 0 { active_main } else { self.tab });
        }
        lines
    }

    /// The indexes of the lines the arrows can stop on.
    pub(crate) fn stops(rows: &[(String, Row)]) -> Vec<usize> {
        rows.iter().enumerate().filter(|(_, r)| !matches!(r.1, Row::Nothing | Row::Part(_))).map(|(i, _)| i).collect()
    }
}

/// A further line of the option `id`: a press on it is a press on the option.
pub(super) fn part(id: &str, text: String) -> Line {
    Line { row: Row::Part(id.to_string()), look: Look::More(text.clone()), text }
}

impl CardView {
    /// Whether the asker's recommendation is this option: it begins with its id, large or small, alone or as in `Option B`, `(B)` and their Korean forms.
    pub(super) fn recommends(&self, id: &str) -> bool {
        let words = self.recommendation.trim_start_matches(|c: char| !c.is_alphanumeric());
        let words = ["option ", "\u{c635}\u{c158} ", "\u{c120}\u{d0dd}\u{c9c0} "].iter().find_map(|w| words.get(..w.len()).filter(|head| head.eq_ignore_ascii_case(w)).map(|_| &words[w.len()..])).unwrap_or(words);
        words.get(..id.len()).is_some_and(|head| head.eq_ignore_ascii_case(id)) && !words[id.len()..].starts_with(|c: char| c.is_ascii_alphanumeric())
    }

    /// What the asker recommends without the id that names the option (the option is marked): `A. it is small` says `it is small`. Words the id is a part of stay whole.
    pub(super) fn reason(&self) -> &str {
        let words = self.recommendation.trim();
        let id = words.find(|c: char| matches!(c, '.' | ':' | ',' | ')')).filter(|at| *at <= 12 && self.options.iter().any(|o| self.recommends(&o.id) && words[..*at].trim_start_matches('(').to_lowercase().ends_with(&o.id.to_lowercase())));
        id.map_or(words, |at| words[at..].trim_start_matches(|c: char| matches!(c, '.' | ':' | ',' | ')') || c.is_whitespace()))
    }

    /// What became of a card that is not open, for its line in the list: the answer, and where the asker has not taken it yet that it waits.
    fn outcome(&self) -> String {
        if self.automatic && self.state != "open" && self.state != "withdrawn" {
            return format!("Automatic: {}", self.answer); // (that nobody decided it is more than where the telling stands)
        }
        match (self.state.as_str(), self.mark_tab()) {
            ("open", _) => String::new(),
            ("withdrawn", _) => "withdrawn".into(),
            (_, 1) if self.answer.is_empty() => "not delivered yet".into(),
            (_, 1) => format!("{}, not delivered yet", self.answer),
            _ => self.answer.clone(),
        }
    }

    /// The index in `TABS` of the tab (not `All`) that holds the card, as the host decides it.
    fn mark_tab(&self) -> usize {
        match (self.state.as_str(), self.delivery.as_str()) {
            ("open", _) => 0,
            ("answered", "pending" | "waiting" | "stalled") => 1,
            _ => 2,
        }
    }

    /// The word and the mark of the card's state.
    fn state_word(&self) -> (&'static str, Mark) {
        match (self.state.as_str(), self.mark_tab()) {
            ("withdrawn", _) => ("withdrawn", Mark::Withdrawn),
            (_, 0) => ("open", Mark::Open),
            (_, 1) => ("recorded", Mark::Recorded),
            _ => ("decided", Mark::Decided),
        }
    }
}

impl App {
    pub(super) fn dashboard_ref(&self) -> Option<&Dashboard> {
        self.ui.panel.as_ref().filter(|p| p.step == Step::Dashboard).and_then(|p| p.dashboard.as_ref())
    }

    pub(super) fn dashboard_mut(&mut self) -> Option<&mut Dashboard> {
        self.ui.panel.as_mut().filter(|p| p.step == Step::Dashboard).and_then(|p| p.dashboard.as_mut())
    }

    /// The word a session goes by on the screen: the name the person gave it, else its title, else the program's.
    pub(super) fn session_word(&self, id: &str) -> String {
        self.ui
            .rows
            .iter()
            .find(|r| r.session == id)
            .map(|r| if !r.name.is_empty() { r.name.clone() } else if !r.auto_title.is_empty() { r.auto_title.clone() } else { r.provider.clone() })
            .map(|w| shown(&w))
            .unwrap_or_else(|| "the session".to_string())
    }

    pub(crate) fn dashboard_view(&self, p: &Panel) -> (String, Vec<String>) {
        let Some(d) = p.dashboard.as_ref() else { return ("Dashboard".into(), Vec::new()) };
        let name = |id: &str| self.session_word(id);
        let folder = std::path::Path::new(&d.dir).file_name().map_or_else(|| d.dir.clone(), |n| n.to_string_lossy().into_owned());
        (format!("{}  {folder}", if d.solo { "Question for you" } else { "Dashboard" }), self.dashboard_lines(d, &name).into_iter().map(|l| l.text).collect())
    }

    pub(crate) fn dashboard_rows(&self) -> Vec<(String, Row)> {
        let name = |id: &str| self.session_word(id);
        self.dashboard_ref().map(|d| self.dashboard_lines(d, &name).into_iter().map(|l| (l.text, l.row)).collect()).unwrap_or_default()
    }

    /// The lines of the open Dashboard: the list, or the one card that was opened or came up by itself.
    fn dashboard_lines(&self, d: &Dashboard, name: &dyn Fn(&str) -> String) -> Vec<Line> {
        match (d.solo, d.expanded) {
            (true, _) | (_, Some(_)) => self.sheet_of(d, name).lines(),
            _ => {
                let mut lines = d.lines_with_auto(self.clock_now(), name, self.live_auto_state());
                for line in lines.iter_mut().filter(|l| self.ui.panel_cols > 0 && matches!(l.row, Row::Card(_))) {
                    line.text = one_row(&line.text, self.ui.panel_cols); // (a second row of text would make the card higher than the others)
                }
                lines
            }
        }
    }

    /// What a press on line `line` does: a card opens, an option is chosen, `Send` sends, `Change answer` offers the options again, the tick box turns, the pages turn.
    fn dashboard_activate(&mut self, line: usize) -> bool {
        let Some((_, row)) = self.dashboard_rows().get(line).cloned() else { return false };
        match row {
            Row::Nothing => return false,
            Row::Card(i) => self.dashboard_expand(i),
            Row::Option(id) | Row::Part(id) => return self.dashboard_choose(id),
            Row::Send => self.dashboard_send(""),
            Row::Change => {
                if let Some(d) = self.dashboard_mut() {
                    d.changing = true;
                    d.chosen = None;
                }
            }
            Row::Keep => self.dashboard_keep(),
            Row::Tell => {
                if let Some(d) = self.dashboard_mut() {
                    d.tell = !d.tell;
                }
            }
            Row::PutOff => self.questions_put_off(),
            Row::Back => self.dashboard_back(),
            Row::Earlier => self.dashboard_turn(false),
            Row::Later => self.dashboard_turn(true),
            Row::Spans => self.numbers_span(None, 1),
            Row::Tabs => {
                let next = self.dashboard_ref().map_or(MAIN_DECISIONS, |d| d.main_tab_beside(1, true));
                self.dashboard_switch_main(next);
            }
            Row::SubTabs => {
                let next = self.dashboard_ref().map_or(0, |d| d.sub_tab_beside(1, true));
                self.dashboard_tab(next);
            }
        }
        self.dirty = true;
        true
    }

    /// An option is pressed: it is the choice. On an answered card a press on another option than the answer begins the change with it (nothing is changed before `Save change`).
    fn dashboard_choose(&mut self, id: String) -> bool {
        let Some(d) = self.dashboard_mut() else { return false };
        let begins = !d.takes_a_note();
        if begins && d.earlier.as_deref() == Some(id.as_str()) {
            return false;
        }
        d.changing |= begins;
        d.chosen = Some(id.clone());
        if begins {
            self.card_bring_choice(&id); // (the note and the buttons of the change take lines from the choices)
        }
        self.dirty = true;
        true
    }

    /// The keys of the screen: Down and Up move between the lines that can be pressed, Enter presses one (Enter on the input line is the panel's: it sends the note with the chosen option), Page Down
    /// and Page Up turn the pages, or scroll the card that is open. A letter typed while the arrows are on a line takes the keys back to the input line.
    pub(crate) fn dashboard_key(&mut self, event: &KeyEvent) -> bool {
        self.dashboard_press(&event.logical_key, event.repeat)
    }

    pub(crate) fn dashboard_press(&mut self, key: &Key, repeat: bool) -> bool {
        if self.ui.mods.control_key() || self.ui.mods.alt_key() {
            return false;
        }
        let Some(focus) = self.dashboard_ref().map(|d| d.focus) else { return false };
        let card = self.card_sheet();
        let rows = self.dashboard_rows();
        let stops = Dashboard::stops(&rows);
        let on_tabs = focus.and_then(|f| rows.get(f)).is_some_and(|r| r.1 == Row::Tabs);
        let on_sub_tabs = focus.and_then(|f| rows.get(f)).is_some_and(|r| r.1 == Row::SubTabs);
        let on_spans = focus.and_then(|f| rows.get(f)).is_some_and(|r| r.1 == Row::Spans);
        match key {
            Key::Named(NamedKey::ArrowLeft) if on_spans => self.numbers_span(None, -1),
            Key::Named(NamedKey::ArrowRight) if on_spans => self.numbers_span(None, 1),
            Key::Named(NamedKey::ArrowLeft) if on_tabs => {
                let to = self.dashboard_ref().map_or(MAIN_DECISIONS, |d| d.main_tab_beside(-1, false));
                self.dashboard_switch_main(to);
            }
            Key::Named(NamedKey::ArrowRight) if on_tabs => {
                let to = self.dashboard_ref().map_or(MAIN_DECISIONS, |d| d.main_tab_beside(1, false));
                self.dashboard_switch_main(to);
            }
            Key::Named(NamedKey::ArrowLeft) if on_sub_tabs => {
                let to = self.dashboard_ref().map_or(0, |d| d.sub_tab_beside(-1, false));
                self.dashboard_tab(to);
            }
            Key::Named(NamedKey::ArrowRight) if on_sub_tabs => {
                let to = self.dashboard_ref().map_or(0, |d| d.sub_tab_beside(1, false));
                self.dashboard_tab(to);
            }
            Key::Named(NamedKey::ArrowDown) if card.is_some() => self.card_arrow(true),
            Key::Named(NamedKey::ArrowUp) if card.is_some() && focus.is_some() => self.card_arrow(false),
            Key::Named(NamedKey::ArrowDown) if !stops.is_empty() => {
                let to = focus.and_then(|f| stops.iter().copied().find(|s| *s > f)).or_else(|| focus.is_none().then(|| stops[0])).or(focus);
                self.dashboard_focus(to);
            }
            Key::Named(NamedKey::ArrowUp) if focus.is_some() => {
                let to = focus.and_then(|f| stops.iter().copied().rev().find(|s| *s < f));
                self.dashboard_focus(to);
            }
            Key::Named(NamedKey::Escape) if self.dashboard_ref().is_some_and(|d| d.solo) => self.questions_put_off(),
            Key::Named(NamedKey::Escape) if self.dashboard_ref().is_some_and(|d| d.expanded.is_some()) => self.dashboard_back(),
            Key::Named(way @ (NamedKey::PageDown | NamedKey::PageUp)) if card.is_some() => self.card_page(*way == NamedKey::PageDown),
            Key::Named(NamedKey::PageDown) => self.dashboard_turn(true),
            Key::Named(NamedKey::PageUp) => self.dashboard_turn(false),
            Key::Named(NamedKey::Enter) if focus.is_some() => {
                if !repeat {
                    let line = focus.unwrap_or(0);
                    if let Some(card) = card.filter(|c| c.shown(line).is_none()) {
                        self.card_bring(&card, line); // (it was scrolled out of sight: what is pressed is seen first)
                    } else {
                        self.dashboard_activate(self.card_sheet().map_or(Some(line), |c| c.shown(line)).unwrap_or(line));
                    }
                }
            }
            Key::Character(_) | Key::Named(NamedKey::Space | NamedKey::Backspace) if focus.is_some() => {
                self.dashboard_focus(None);
                return false;
            }
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End | NamedKey::Delete) if focus.is_some() && self.text_mode() => {
                self.dashboard_focus(None); // they move and edit in the note, as a letter goes into it
                return false;
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    fn dashboard_focus(&mut self, to: Option<usize>) {
        if let Some(d) = self.dashboard_mut() {
            d.focus = to;
        }
    }

    /// A click on a line of the screen. False for a line that can not be pressed.
    pub(crate) fn dashboard_click(&mut self, line: usize) -> bool {
        if self.dashboard_ref().is_none() {
            return false;
        }
        self.dashboard_activate(line)
    }

    /// How each line of the open Dashboard is drawn over its text (none when no Dashboard is open, or when it lies over the conversation).
    pub(crate) fn dashboard_looks(&self) -> Option<Vec<Look>> {
        Some(self.dashboard_drawn()?.into_iter().map(|l| l.look).collect())
    }

    /// The lines of the open Dashboard, when it takes the place of the conversation.
    pub(crate) fn dashboard_drawn(&self) -> Option<Vec<Line>> {
        let d = self.dashboard_ref().filter(|d| !d.solo)?;
        let name = |id: &str| self.session_word(id);
        Some(self.dashboard_lines(d, &name))
    }

    /// The heading and the lines of the question that lies over the conversation (`overchat.rs`).
    pub(crate) fn over_chat_lines(&self) -> Option<(String, Vec<Line>)> {
        if let Some(ask) = self.context_asked() {
            return Some(self.context_lines(ask));
        }
        let d = self.dashboard_ref().filter(|d| d.solo)?;
        let name = |id: &str| self.session_word(id);
        let more = self.ui.questions.open.len();
        Some((if more > 1 { format!("Question for you   (1 of {more})") } else { "Question for you".into() }, self.dashboard_lines(d, &name)))
    }

    /// Switches to one of the 3 top-level tabs (`MAIN_DECISIONS`, `NUMBERS`, `SEARCH`).
    fn dashboard_switch_main(&mut self, main: usize) {
        if main == MAIN_DECISIONS {
            let back = self.dashboard_ref().map_or(0, |d| d.card_tab_idx.min(TABS.len() - 1));
            self.dashboard_tab(back);
        } else {
            self.dashboard_tab(main);
        }
    }

    /// A click on a tab of the drawn row of tabs, sub-tabs, report controls, or the cross beside them.
    pub(crate) fn board_click(&mut self, action: &super::controls::Action) -> bool {
        let super::controls::Action::BoardTab(i) = action else { return false };
        match *i {
            CLOSE if self.dashboard_ref().is_some_and(|d| d.solo) => self.panel_close(),
            CLOSE => self.dashboard_tab_close(), // (the cross at the right end)
            MAIN_DECISIONS => self.dashboard_switch_main(MAIN_DECISIONS),
            i if (SPANS..SPANS + SPAN.len()).contains(&i) => self.numbers_span(Some(i - SPANS), 0),
            i if (MODES..MODES + 2).contains(&i) => self.numbers_mode(i - MODES),
            CACHE_TOGGLE => self.numbers_toggle_cached(),
            PROG_FILTER => self.numbers_cycle_program(),
            i if i <= SEARCH => self.dashboard_tab(i),
            i => return self.reports_click(i),
        }
        self.dirty = true;
        true
    }

    /// The screen in the window's dump: the project, the cards by number and state, the 3 top-level tabs and 5 card sub-tabs with hitboxes, usage and reports.
    pub(crate) fn dashboard_json(&self) -> Value {
        let Some(d) = self.dashboard_ref() else { return Value::Null };
        let (open, waiting, answered) = d.counts();
        let cards: Vec<Value> = d.cards.iter().map(|c| json!({"card": c.id, "title": c.title, "state": c.state, "delivery": c.delivery, "asker": c.asker, "automatic": c.automatic, "options": c.options.iter().map(|o| o.id.clone()).collect::<Vec<_>>()})).collect();
        let counts = d.tab_counts();
        let tab_rect = |kind: &str, i: usize| self.ui.toolbar_geom.board.iter().find(|(n, k, _)| *n == kind && *k == i).map(|(_, _, r)| json!(r));
        let main_tabs = json!([
            {"id": "decisions", "name": "Decisions", "count": counts[0], "active": d.tab < NUMBERS, "rect": tab_rect("tab", MAIN_DECISIONS)},
            {"id": "usage", "name": TITLE, "count": 0, "active": d.tab == NUMBERS, "rect": tab_rect("tab", NUMBERS)},
            {"id": "search", "name": "Search", "count": 0, "active": d.tab == SEARCH, "rect": tab_rect("tab", SEARCH)},
        ]);
        let tabs: Vec<Value> = TABS.iter().enumerate().map(|(i, (id, word))| json!({"id": id, "name": word, "count": counts[i], "active": i == d.tab && !d.reports.dec_drill, "rect": tab_rect("subtab", i)})).collect();
        let tab_name = match d.tab {
            t if t < NUMBERS => TABS[t].0,
            NUMBERS => "usage",
            _ => "search",
        };
        let main_name = match d.tab {
            t if t < NUMBERS => "decisions",
            NUMBERS => "usage",
            _ => "search",
        };
        json!({
            "dir": d.dir, "solo": d.solo, "open": open, "waiting": waiting, "answered": answered, "cards": cards, "expanded": d.expanded, "chosen": d.chosen, "changing": d.changing, "tell": d.tell, "focus": d.focus.and_then(|f| self.card_sheet().map_or(Some(f), |c| c.shown(f))), "scroll": self.card_scroll_json(), "top": d.top, "line": d.line,
            "tab": tab_name, "main_tab": main_name, "main_tabs": main_tabs, "tabs": tabs, "usage": d.numbers.json(tab_rect("tab", NUMBERS), &self.ui.toolbar_geom.board), "reports": d.reports.json(&self.ui.toolbar_geom.board),
            "rev": d.rev, "page": d.trail.len(), "more": d.next.is_some(), "per_page": d.per(), "watching": d.held != 0, "pictured": !self.ui.toolbar_geom.board.is_empty(),
            "close": self.ui.toolbar_geom.board.iter().find(|b| b.0 == "close").map(|b| json!(b.2)),
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/dashboard_ui_tests.rs"]
mod tests;

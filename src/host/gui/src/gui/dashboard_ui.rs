//! `M27-P04`: the Dashboard of a work directory (the owner's words of 2026-12-09: a directory is a project, the Dashboard is opened from the toolbar and belongs to the directory of the session on the
//! screen). The screen shows the decision cards of the project's board (`decision.list`): the counts, then the cards, the open ones first, each with its options, their pros and cons and what the
//! asker recommends; the person writes a note if they like, chooses an option and presses `Send` once (`decision.answer`). An answer can be changed afterwards (`decision.change`): the session is told
//! in one short line, and a tick box says whether (the person unticks it when they told the session in the chat). The host's board is the only place a card lives; nothing is kept here.

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::board_ui::{Look, Mark, TabLook};
use super::chatcard::age_label;
use super::panel::{Panel, Step};
use super::App;

/// How many cards the screen shows at once (it has no scrolling): Page Up and Page Down turn.
pub(crate) const VISIBLE: usize = 5;
/// The longest a title, a note or a body line is shown (a longer one is cut).
const SHOWN: usize = 110;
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
    Tell,
    Earlier,
    Later,
    /// The next part of a long background, and `Later` (the screen of one question, `question.rs`).
    ReadOn,
    PutOff,
    /// The line of the four tabs: Left and Right choose one when the arrows are on it, a press goes to the next.
    Tabs,
}

/// One line of the screen: its text (the model), what a press on it does, and how the window draws it over the text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    pub row: Row,
    pub look: Look,
}

/// The tabs of the Dashboard as the host names them, and the words the screen gives them.
pub(crate) const TABS: [(&str, &str); 4] = [("unanswered", "Unanswered"), ("recorded", "Recorded"), ("decided", "Decided"), ("all", "All")];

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
    /// The answer the expanded card has now (the option id), when it was answered.
    pub earlier: Option<String>,
    /// The tab on the screen (the index in `TABS`) and the counts of the four as the host last said them (none: counted from the cards held, as the tests do).
    pub tab: usize,
    pub counts: Option<[u64; 4]>,
    /// The revision of the board the cards were read at, the cursor of the page after this one, and the cursors of the pages left behind (the first page has none).
    pub rev: u64,
    pub next: Option<String>,
    pub trail: Vec<String>,
    /// How many cards a page holds (what the height holds; none: `VISIBLE`) and the number of the request the host holds until the board changes (none: 0).
    pub per_page: usize,
    pub held: u64,
    /// The screen of one question that came up by itself (`question.rs`): the expanded card alone, and which part of its background is shown.
    pub solo: bool,
    pub part: usize,
}

/// `text` on one line, cut at `SHOWN` characters.
fn shown(text: &str) -> String {
    lico_search::bot_find::clean(text, SHOWN)
}

/// The sentence for a word the host refused with.
pub(crate) fn refusal(code: &str) -> String {
    match code {
        "stale" | "ver_conflict" | "not_open" | "already_answered" => "This card changed. Look again.".into(),
        "unknown_option" | "bad_option" => "That option is not on this card. Look again.".into(),
        "unknown_project_or_card" | "not_found" => "That card is gone. Look again.".into(),
        "host_unreachable" | "host_timeout" => "The host did not answer in time.".into(),
        other => format!("not sent ({other})"),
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
            title: shown(&text("title")),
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
        })
    }
}

impl Dashboard {
    /// What the counts line says: open, waiting and answered. The host's counts when it gave them (waiting is the Recorded tab, answered is Recorded and Decided), else counted from the cards held.
    fn counts(&self) -> (usize, usize, usize) {
        if let Some(c) = self.counts {
            return (c[0] as usize, c[1] as usize, (c[1] + c[2]) as usize);
        }
        let open = self.cards.iter().filter(|c| c.state == "open").count();
        let waiting = self.cards.iter().filter(|c| c.delivery == "waiting").count();
        let answered = self.cards.iter().filter(|c| c.state != "open" && c.state != "withdrawn").count();
        (open, waiting, answered)
    }

    /// The four tabs' counts: the host's, else counted from the cards held.
    pub(crate) fn tab_counts(&self) -> [u64; 4] {
        self.counts.unwrap_or_else(|| {
            let mut c = [0u64; 4];
            for card in &self.cards {
                c[card.mark_tab()] += 1;
                c[3] += 1;
            }
            c
        })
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

    /// The lines with their looks, the one the arrows are on marked.
    pub(crate) fn lines(&self, now: u64, name: &dyn Fn(&str) -> String) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let plain = |lines: &mut Vec<Line>, t: String| lines.push(Line { text: t, row: Row::Nothing, look: Look::Plain });
        let (open, waiting, answered) = self.counts();
        lines.push(Line { text: format!("Open {open}   Waiting {waiting}   Answered {answered}"), row: Row::Nothing, look: Look::Counts });
        let counts = self.tab_counts();
        let tabs: Vec<TabLook> = TABS.iter().enumerate().map(|(i, (_, word))| TabLook { name: (*word).to_string(), count: counts[i], active: i == self.tab, focused: false }).collect();
        let tab_text = tabs.iter().map(|t| if t.active { format!("[{} {}]", t.name, t.count) } else { format!("{} {}", t.name, t.count) }).collect::<Vec<_>>().join("   ");
        lines.push(Line { text: tab_text, row: Row::Tabs, look: Look::Tabs(tabs) });
        if !self.line.is_empty() {
            plain(&mut lines, self.line.clone());
        }
        plain(&mut lines, String::new());
        let shown_cards: Vec<usize> = (self.top..self.cards.len()).take(self.per()).collect();
        if counts[3] == 0 {
            plain(&mut lines, "No cards yet. An agent in this folder asks here with the tool decision.".into());
        } else if open == 0 {
            plain(&mut lines, "No decisions are waiting for you.".into());
        }
        if counts[3] > 0 && self.cards.is_empty() && !(open == 0 && self.tab == 0) {
            plain(&mut lines, "Nothing in this tab.".into());
        }
        if self.top > 0 || !self.trail.is_empty() {
            lines.push(Line { text: "  < Earlier   (Page Up)".into(), row: Row::Earlier, look: Look::Pager { label: "< Earlier".into(), focused: false } });
        }
        if !shown_cards.is_empty() {
            lines.push(Line { text: "       State      Title      Asked by      Age".into(), row: Row::Nothing, look: Look::Head(vec!["State".into(), "Title".into(), "Asked by".into(), "Age".into()]) });
        }
        for &i in &shown_cards {
            let card = &self.cards[i];
            let open_now = self.expanded == Some(card.id);
            let mark = if open_now { "v" } else { ">" };
            let (word, kind) = card.state_word();
            let who = name(&card.asker);
            let ago = age_label(now, card.at);
            lines.push(Line {
                text: format!("{mark} {:>4}  {word:<9}  {}", card.id, card.title),
                row: Row::Card(i),
                look: Look::Row { mark: kind, cells: vec![word.to_string(), card.title.clone(), who, ago], open: open_now, focused: false },
            });
            if open_now {
                self.detail(&mut lines, card, now, name);
            }
        }
        if self.top + self.per() < self.cards.len() || self.next.is_some() {
            lines.push(Line { text: "  Later >   (Page Down)".into(), row: Row::Later, look: Look::Pager { label: "Later >".into(), focused: false } });
        }
        if let Some(at) = self.focus.filter(|f| *f < lines.len()) {
            lines[at].look.focus(self.tab);
        }
        lines
    }

    fn detail(&self, lines: &mut Vec<Line>, card: &CardView, now: u64, name: &dyn Fn(&str) -> String) {
        let said = |lines: &mut Vec<Line>, t: String| lines.push(Line { text: t, row: Row::Nothing, look: Look::Plain });
        let ago = match age_label(now, card.at).as_str() {
            "now" => "just now".to_string(),
            a => format!("{a} ago"),
        };
        said(lines, format!("        Asked by {}, {ago}", name(&card.asker)));
        if !card.amended_by.is_empty() {
            said(lines, format!("        Amended by {}", name(&card.amended_by)));
        }
        for body in card.body.lines().filter(|l| !l.trim().is_empty()).take(3) {
            said(lines, format!("        {}", shown(body)));
        }
        let answered = card.state != "open" && card.state != "withdrawn";
        let choosing = !answered || self.changing;
        for o in &card.options {
            let stands = !self.changing && answered && self.earlier.as_deref() == Some(o.id.as_str());
            let on = (choosing && self.chosen.as_deref() == Some(o.id.as_str())) || stands;
            let mark = if on {
                "(*)"
            } else if self.earlier.as_deref() == Some(o.id.as_str()) {
                "(=)"
            } else {
                "( )"
            };
            let rec = if card.recommends(&o.id) { "   Recommended" } else { "" };
            let tail = match (self.earlier.as_deref() == Some(o.id.as_str()) && answered, self.changing) {
                (true, true) => "   Earlier",
                (true, false) => "   Your answer",
                _ => "",
            };
            let row = if choosing { Row::Option(o.id.clone()) } else { Row::Nothing };
            let label = format!("{}  {}", o.id.to_uppercase(), shown(&o.text));
            let tag = format!("{}{}", rec.trim(), if rec.is_empty() || tail.is_empty() { "" } else { ",  " }) + tail.trim();
            lines.push(Line { text: format!("      {mark} {label}{rec}{tail}"), row, look: Look::Radio { on, label, tag, focused: false } });
            for (word, text) in [("For", &o.pro), ("Against", &o.con)].into_iter().filter(|(_, text)| !text.is_empty()) {
                lines.push(part(o, choosing, format!("              {word}: {}", shown(text))));
            }
        }
        if choosing {
            let on = self.chosen.as_deref() == Some(OTHER);
            let mark = if on { "(*)" } else { "( )" };
            lines.push(Line { text: format!("      {mark} Other (your own words)"), row: Row::Option(OTHER.into()), look: Look::Radio { on, label: "Other (your own words)".into(), tag: String::new(), focused: false } });
        }
        if !card.if_undecided.is_empty() {
            said(lines, format!("        If nobody decides: {}", shown(&card.if_undecided)));
        }
        if !card.not_approved.is_empty() {
            said(lines, format!("        Not approved: {}", shown(&card.not_approved)));
        }
        let button = |lines: &mut Vec<Line>, label: &str, row: Row| lines.push(Line { text: format!("      [ {label} ]"), row, look: Look::Button { label: label.to_string(), focused: false } });
        if card.state == "open" {
            said(lines, "        Write a note if you like, choose an option, then press Send.".into());
            lines.push(Line { text: "        Your note is written on the line below.".into(), row: Row::Nothing, look: Look::Note });
            button(lines, "Send", Row::Send);
        } else if answered {
            let told = match card.delivery.as_str() {
                "waiting" => "Waiting for a session of this project".to_string(),
                "" => String::new(),
                _ => format!("Delivered to {}", name(&card.asker)),
            };
            if !told.is_empty() {
                said(lines, format!("        {told}"));
            }
            if card.revision > 1 {
                said(lines, format!("        Changed {} times", card.revision - 1));
            }
            if self.changing {
                let e = self.earlier.clone().unwrap_or_default().to_uppercase();
                said(lines, format!("        Change your answer. {} already has the earlier one ({e}).", name(&card.asker)));
                let label = "Tell the session about the change".to_string();
                lines.push(Line { text: format!("      [{}] {label}", if self.tell { "x" } else { " " }), row: Row::Tell, look: Look::Check { on: self.tell, label, focused: false } });
                said(lines, "        Only one short line is sent: was B, now C. Untick it if you already told the session in the chat.".into());
                lines.push(Line { text: "        Your note is written on the line below.".into(), row: Row::Nothing, look: Look::Note });
                button(lines, "Save change", Row::Send);
            } else {
                button(lines, "Change answer", Row::Change);
            }
        }
    }

    /// The indexes of the lines the arrows can stop on.
    pub(crate) fn stops(rows: &[(String, Row)]) -> Vec<usize> {
        rows.iter().enumerate().filter(|(_, r)| !matches!(r.1, Row::Nothing | Row::Part(_))).map(|(i, _)| i).collect()
    }
}

/// A further line of the option `o`: a press on it is a press on the option while a choice can be made.
pub(super) fn part(o: &Opt, choosing: bool, text: String) -> Line {
    Line { row: if choosing { Row::Part(o.id.clone()) } else { Row::Nothing }, look: Look::More(text.clone()), text }
}

impl CardView {
    /// Whether the asker's recommendation is this option: it begins with its id, large or small, alone or as in `Option B`, `(B)` and their Korean forms.
    pub(super) fn recommends(&self, id: &str) -> bool {
        let words = self.recommendation.trim_start_matches(|c: char| !c.is_alphanumeric());
        let words = ["option ", "\u{c635}\u{c158} ", "\u{c120}\u{d0dd}\u{c9c0} "].iter().find_map(|w| words.get(..w.len()).filter(|head| head.eq_ignore_ascii_case(w)).map(|_| &words[w.len()..])).unwrap_or(words);
        words.get(..id.len()).is_some_and(|head| head.eq_ignore_ascii_case(id)) && !words[id.len()..].starts_with(|c: char| c.is_ascii_alphanumeric())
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
        (format!("{}  {}", if d.solo { "Question for you" } else { "Dashboard" }, d.dir), self.dashboard_lines(d, &name).into_iter().map(|l| l.text).collect())
    }

    pub(crate) fn dashboard_rows(&self) -> Vec<(String, Row)> {
        let name = |id: &str| self.session_word(id);
        self.dashboard_ref().map(|d| self.dashboard_lines(d, &name).into_iter().map(|l| (l.text, l.row)).collect()).unwrap_or_default()
    }

    /// The lines of the open Dashboard, or of the one question that came up.
    fn dashboard_lines(&self, d: &Dashboard, name: &dyn Fn(&str) -> String) -> Vec<Line> {
        if d.solo { d.solo_lines(self.clock_now(), name, self.ui.over.size) } else { d.lines(self.clock_now(), name) }
    }

    /// What a press on line `line` does: a card opens or folds, an option is chosen, `Send` sends, `Change answer` offers the options again, the tick box turns, the pages turn.
    fn dashboard_activate(&mut self, line: usize) -> bool {
        let Some((_, row)) = self.dashboard_rows().get(line).cloned() else { return false };
        match row {
            Row::Nothing => return false,
            Row::Card(i) => self.dashboard_expand(i),
            Row::Option(id) | Row::Part(id) => {
                if let Some(d) = self.dashboard_mut() {
                    d.chosen = Some(id);
                }
            }
            Row::Send => self.dashboard_send(""),
            Row::Change => {
                if let Some(d) = self.dashboard_mut() {
                    d.changing = true;
                    d.chosen = None;
                }
            }
            Row::Tell => {
                if let Some(d) = self.dashboard_mut() {
                    d.tell = !d.tell;
                }
            }
            Row::ReadOn => {
                if let Some(d) = self.dashboard_mut() {
                    d.part += 1;
                }
            }
            Row::PutOff => self.questions_put_off(),
            Row::Earlier => self.dashboard_turn(false),
            Row::Later => self.dashboard_turn(true),
            Row::Tabs => {
                let next = self.dashboard_ref().map_or(0, |d| (d.tab + 1) % TABS.len());
                self.dashboard_tab(next);
            }
        }
        self.dirty = true;
        true
    }

    /// The keys of the screen: Down and Up move between the lines that can be pressed, Enter presses one (Enter on the input line is the panel's: it sends the note with the chosen option), Page Down
    /// and Page Up turn the pages. A letter typed while the arrows are on a line takes the keys back to the input line.
    pub(crate) fn dashboard_key(&mut self, event: &KeyEvent) -> bool {
        self.dashboard_press(&event.logical_key, event.repeat)
    }

    pub(crate) fn dashboard_press(&mut self, key: &Key, repeat: bool) -> bool {
        if self.ui.mods.control_key() || self.ui.mods.alt_key() {
            return false;
        }
        let Some(focus) = self.dashboard_ref().map(|d| d.focus) else { return false };
        let rows = self.dashboard_rows();
        let stops = Dashboard::stops(&rows);
        let on_tabs = focus.and_then(|f| rows.get(f)).is_some_and(|r| r.1 == Row::Tabs);
        match key {
            Key::Named(NamedKey::ArrowLeft) if on_tabs => {
                let to = self.dashboard_ref().map_or(0, |d| d.tab.saturating_sub(1));
                self.dashboard_tab(to);
            }
            Key::Named(NamedKey::ArrowRight) if on_tabs => {
                let to = self.dashboard_ref().map_or(0, |d| (d.tab + 1).min(TABS.len() - 1));
                self.dashboard_tab(to);
            }
            Key::Named(NamedKey::ArrowDown) if !stops.is_empty() => {
                let to = focus.and_then(|f| stops.iter().copied().find(|s| *s > f)).or_else(|| focus.is_none().then(|| stops[0])).or(focus);
                self.dashboard_focus(to);
            }
            Key::Named(NamedKey::ArrowUp) if focus.is_some() => {
                let to = focus.and_then(|f| stops.iter().copied().rev().find(|s| *s < f));
                self.dashboard_focus(to);
            }
            Key::Named(NamedKey::Escape) if self.dashboard_ref().is_some_and(|d| d.solo) => self.questions_put_off(),
            Key::Named(NamedKey::PageDown | NamedKey::PageUp) if self.dashboard_ref().is_some_and(|d| d.solo) => {
                if let Some(d) = self.dashboard_mut() {
                    d.part += 1;
                }
            }
            Key::Named(NamedKey::PageDown) => self.dashboard_turn(true),
            Key::Named(NamedKey::PageUp) => self.dashboard_turn(false),
            Key::Named(NamedKey::Enter) if focus.is_some() => {
                if !repeat {
                    self.dashboard_activate(focus.unwrap_or(0));
                }
            }
            Key::Character(_) | Key::Named(NamedKey::Space | NamedKey::Backspace) if focus.is_some() => {
                self.dashboard_focus(None);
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
        let d = self.dashboard_ref().filter(|d| !d.solo)?;
        let name = |id: &str| self.session_word(id);
        Some(self.dashboard_lines(d, &name).into_iter().map(|l| l.look).collect())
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

    /// A click on a tab of the drawn row of tabs.
    pub(crate) fn board_click(&mut self, action: &super::controls::Action) -> bool {
        let super::controls::Action::BoardTab(i) = action else { return false };
        self.dashboard_tab(*i);
        self.dirty = true;
        true
    }

    /// The screen in the window's dump: the project, the cards by number and state, the tabs with the box each was drawn at, what is chosen and where the keys are.
    pub(crate) fn dashboard_json(&self) -> Value {
        let Some(d) = self.dashboard_ref() else { return Value::Null };
        let (open, waiting, answered) = d.counts();
        let cards: Vec<Value> = d.cards.iter().map(|c| json!({"card": c.id, "title": c.title, "state": c.state, "delivery": c.delivery, "asker": c.asker, "options": c.options.iter().map(|o| o.id.clone()).collect::<Vec<_>>()})).collect();
        let counts = d.tab_counts();
        let rect = |i: usize| self.ui.toolbar_geom.board.iter().find(|(n, k, _)| *n == "tab" && *k == i).map(|(_, _, r)| json!(r));
        let tabs: Vec<Value> = TABS.iter().enumerate().map(|(i, (id, word))| json!({"id": id, "name": word, "count": counts[i], "active": i == d.tab, "rect": rect(i)})).collect();
        json!({
            "dir": d.dir, "solo": d.solo, "open": open, "waiting": waiting, "answered": answered, "cards": cards, "expanded": d.expanded, "chosen": d.chosen, "changing": d.changing, "tell": d.tell, "focus": d.focus, "top": d.top, "line": d.line,
            "tab": TABS[d.tab.min(TABS.len() - 1)].0, "tabs": tabs, "rev": d.rev, "page": d.trail.len(), "more": d.next.is_some(), "per_page": d.per(), "watching": d.held != 0, "pictured": !self.ui.toolbar_geom.board.is_empty(),
        })
    }
}

#[cfg(test)]
#[path = "dashboard_ui_tests.rs"]
mod tests;

//! `M27-P04`: the Dashboard of a work directory (the owner's words of 2026-12-09: a directory is a project, the Dashboard is opened from the toolbar and belongs to the directory of the session on the
//! screen). The screen shows the decision cards of the project's board (`decision.list`): the counts, then the cards, the open ones first, each with its options, their pros and cons and what the
//! asker recommends; the person writes a note if they like, chooses an option and presses `Send` once (`decision.answer`). An answer can be changed afterwards (`decision.change`): the session is told
//! in one short line, and a tick box says whether (the person unticks it when they told the session in the chat). The host's board is the only place a card lives; nothing is kept here.

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::chatcard::age_label;
use super::panel::{Panel, Step};
use super::App;

/// How many cards the host is asked for: the newest page of the board (the host allows at most 200).
const LIST: u64 = 200;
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
    Send,
    Change,
    Tell,
    Earlier,
    Later,
}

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
}

/// `text` on one line, cut at `SHOWN` characters.
fn shown(text: &str) -> String {
    crate::bot_find::clean(text, SHOWN)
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
    fn from_json(v: &Value) -> Option<CardView> {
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
            delivery: v["delivery"]["state"].as_str().unwrap_or_default().to_string(),
            revision: v["revision"].as_u64().unwrap_or(1),
            amended_by: text("amended_by"),
        })
    }

    /// The option an id names, or the person's own words.
    fn option(&self, id: &str) -> Option<&Opt> {
        self.options.iter().find(|o| o.id == id)
    }
}

impl Dashboard {
    fn counts(&self) -> (usize, usize, usize) {
        let open = self.cards.iter().filter(|c| c.state == "open").count();
        let waiting = self.cards.iter().filter(|c| c.delivery == "waiting").count();
        let answered = self.cards.iter().filter(|c| c.state != "open" && c.state != "withdrawn").count();
        (open, waiting, answered)
    }

    /// The lines of the screen and what each stands for. `now` counts the ages from; `name` gives the words of a session for the id that asked.
    pub(crate) fn rows(&self, now: u64, name: &dyn Fn(&str) -> String) -> Vec<(String, Row)> {
        let mut rows: Vec<(String, Row)> = Vec::new();
        let line = |rows: &mut Vec<(String, Row)>, t: String| rows.push((t, Row::Nothing));
        let (open, waiting, answered) = self.counts();
        line(&mut rows, format!("Open {open}   Waiting {waiting}   Answered {answered}"));
        if !self.line.is_empty() {
            line(&mut rows, self.line.clone());
        }
        line(&mut rows, String::new());
        let shown_cards: Vec<usize> = (self.top..self.cards.len()).take(VISIBLE).collect();
        if self.cards.is_empty() {
            line(&mut rows, "No cards yet. An agent in this folder asks here with the tool decision.".into());
        } else if open == 0 {
            line(&mut rows, "No decisions are waiting for you.".into());
        }
        if self.top > 0 {
            rows.push(("  < Earlier   (Page Up)".into(), Row::Earlier));
        }
        for &i in &shown_cards {
            let card = &self.cards[i];
            let mark = if self.expanded == Some(card.id) { "v" } else { ">" };
            let state = match (card.state.as_str(), card.delivery.as_str()) {
                ("open", _) => "open".to_string(),
                ("withdrawn", _) => "withdrawn".to_string(),
                (_, "waiting") => "waiting".to_string(),
                _ => "answered".to_string(),
            };
            rows.push((format!("{mark} {:>4}  {state:<9}  {}", card.id, card.title), Row::Card(i)));
            if self.expanded == Some(card.id) {
                self.detail(&mut rows, card, now, name);
            }
        }
        if self.top + VISIBLE < self.cards.len() {
            rows.push(("  Later >   (Page Down)".into(), Row::Later));
        }
        rows
    }

    fn detail(&self, rows: &mut Vec<(String, Row)>, card: &CardView, now: u64, name: &dyn Fn(&str) -> String) {
        let said = |rows: &mut Vec<(String, Row)>, t: String| rows.push((t, Row::Nothing));
        let ago = match age_label(now, card.at).as_str() {
            "now" => "just now".to_string(),
            a => format!("{a} ago"),
        };
        said(rows, format!("        Asked by {}, {ago}", name(&card.asker)));
        if !card.amended_by.is_empty() {
            said(rows, format!("        Amended by {}", name(&card.amended_by)));
        }
        for body in card.body.lines().filter(|l| !l.trim().is_empty()).take(3) {
            said(rows, format!("        {}", shown(body)));
        }
        let answered = card.state != "open" && card.state != "withdrawn";
        let choosing = !answered || self.changing;
        for o in &card.options {
            let mark = if choosing && self.chosen.as_deref() == Some(o.id.as_str()) {
                "(*)"
            } else if self.earlier.as_deref() == Some(o.id.as_str()) {
                "(=)"
            } else {
                "( )"
            };
            let rec = if card.recommendation.starts_with(&format!("{}.", o.id)) || card.recommendation.starts_with(&format!("{} ", o.id)) { "   recommended" } else { "" };
            let tail = match (self.earlier.as_deref() == Some(o.id.as_str()) && answered, self.changing) {
                (true, true) => "   Earlier",
                (true, false) => "   Your answer",
                _ => "",
            };
            let row = if choosing { Row::Option(o.id.clone()) } else { Row::Nothing };
            rows.push((format!("      {mark} {}  {}{rec}{tail}", o.id.to_uppercase(), shown(&o.text)), row));
            if !o.pro.is_empty() {
                said(rows, format!("              For: {}", shown(&o.pro)));
            }
            if !o.con.is_empty() {
                said(rows, format!("              Against: {}", shown(&o.con)));
            }
        }
        if choosing {
            let mark = if self.chosen.as_deref() == Some(OTHER) { "(*)" } else { "( )" };
            rows.push((format!("      {mark} Other (your own words)"), Row::Option(OTHER.into())));
        }
        if !card.if_undecided.is_empty() {
            said(rows, format!("        If nobody decides: {}", shown(&card.if_undecided)));
        }
        if !card.not_approved.is_empty() {
            said(rows, format!("        Not approved: {}", shown(&card.not_approved)));
        }
        if card.state == "open" {
            said(rows, "        Write a note if you like, choose an option, then press Send.".into());
            rows.push(("      [ Send ]".into(), Row::Send));
        } else if answered {
            let told = match card.delivery.as_str() {
                "waiting" => "Waiting for a session of this project".to_string(),
                "" => String::new(),
                _ => format!("Delivered to {}", name(&card.asker)),
            };
            if !told.is_empty() {
                said(rows, format!("        {told}"));
            }
            if card.revision > 1 {
                said(rows, format!("        Changed {} times", card.revision - 1));
            }
            if self.changing {
                let e = self.earlier.clone().unwrap_or_default().to_uppercase();
                said(rows, format!("        Change your answer. {} already has the earlier one ({e}).", name(&card.asker)));
                rows.push((format!("      [{}] Tell the session about the change", if self.tell { "x" } else { " " }), Row::Tell));
                said(rows, "        Only one short line is sent: was B, now C. Untick it if you already told the session in the chat.".into());
                rows.push(("      [ Save change ]".into(), Row::Send));
            } else {
                rows.push(("      [ Change answer ]".into(), Row::Change));
            }
        }
    }

    /// The indexes of the lines the arrows can stop on.
    pub(crate) fn stops(rows: &[(String, Row)]) -> Vec<usize> {
        rows.iter().enumerate().filter(|(_, r)| r.1 != Row::Nothing).map(|(i, _)| i).collect()
    }
}

impl App {
    fn dashboard_ref(&self) -> Option<&Dashboard> {
        self.ui.panel.as_ref().filter(|p| p.step == Step::Dashboard).and_then(|p| p.dashboard.as_ref())
    }

    fn dashboard_mut(&mut self) -> Option<&mut Dashboard> {
        self.ui.panel.as_mut().filter(|p| p.step == Step::Dashboard).and_then(|p| p.dashboard.as_mut())
    }

    /// The word a session goes by on the screen: the name the person gave it, else its title, else the program's.
    fn session_word(&self, id: &str) -> String {
        self.ui
            .rows
            .iter()
            .find(|r| r.session == id)
            .map(|r| if !r.name.is_empty() { r.name.clone() } else if !r.auto_title.is_empty() { r.auto_title.clone() } else { r.provider.clone() })
            .map(|w| shown(&w))
            .unwrap_or_else(|| "the session".to_string())
    }

    /// The button of the bar: opens the Dashboard of the folder, or closes it when it is open (one for each project: it never opens a second).
    pub(crate) fn dashboard_toggle(&mut self) {
        if self.dashboard_ref().is_some() {
            self.panel_close();
            return;
        }
        let Some(dir) = self.project_dir() else {
            self.ui.flash = Some("Dashboard: open a session in a folder first".into());
            self.dirty = true;
            return;
        };
        self.panel_open(Step::Dashboard);
        if let Some(p) = self.ui.panel.as_mut() {
            p.dashboard = Some(Dashboard { dir, tell: true, ..Dashboard::default() });
        }
        self.dashboard_load();
    }

    /// Asks the host for the cards (the open ones first, then the answered ones: the newest page of each).
    pub(crate) fn dashboard_load(&mut self) {
        let Some(dir) = self.dashboard_ref().map(|d| d.dir.clone()) else { return };
        let mut cards: Vec<CardView> = Vec::new();
        let mut failure = None;
        let reply = self.host_call(json!({"op": "decision.list", "dir": dir, "limit": LIST}));
        if reply["ok"] != json!(1) {
            failure = Some(refusal(reply["error"].as_str().unwrap_or("unknown")));
        } else {
            cards = reply["cards"].as_array().into_iter().flatten().filter_map(CardView::from_json).collect();
            cards.reverse(); // the host lists the oldest first: the newest is the one the person wants
            cards.sort_by_key(|c| c.state != "open"); // the open ones first, each group newest first (the sort keeps the order)
        }
        if let Some(d) = self.dashboard_mut() {
            if let Some(why) = failure {
                d.line = why;
            } else {
                d.cards = cards;
                d.top = d.top.min(d.cards.len().saturating_sub(1));
            }
        }
        self.dirty = true;
    }

    pub(crate) fn dashboard_view(&self, p: &Panel) -> (String, Vec<String>) {
        let Some(d) = p.dashboard.as_ref() else { return ("Dashboard".into(), Vec::new()) };
        let name = |id: &str| self.session_word(id);
        (format!("Dashboard  {}", d.dir), d.rows(self.clock_now(), &name).into_iter().map(|r| r.0).collect())
    }

    fn dashboard_rows(&self) -> Vec<(String, Row)> {
        let name = |id: &str| self.session_word(id);
        self.dashboard_ref().map(|d| d.rows(self.clock_now(), &name)).unwrap_or_default()
    }

    /// What a press on line `line` does: a card opens or folds, an option is chosen, `Send` sends, `Change answer` offers the options again, the tick box turns, the pages turn.
    fn dashboard_activate(&mut self, line: usize) -> bool {
        let Some((_, row)) = self.dashboard_rows().get(line).cloned() else { return false };
        match row {
            Row::Nothing => return false,
            Row::Card(i) => self.dashboard_expand(i),
            Row::Option(id) => {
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
            Row::Earlier => self.dashboard_turn(false),
            Row::Later => self.dashboard_turn(true),
        }
        self.dirty = true;
        true
    }

    fn dashboard_turn(&mut self, later: bool) {
        if let Some(d) = self.dashboard_mut() {
            d.top = if later { (d.top + VISIBLE).min(d.cards.len().saturating_sub(1)) } else { d.top.saturating_sub(VISIBLE) };
            d.focus = None;
        }
    }

    fn dashboard_expand(&mut self, i: usize) {
        let Some(card) = self.dashboard_ref().and_then(|d| d.cards.get(i)).cloned() else { return };
        let folded = self.dashboard_ref().is_some_and(|d| d.expanded == Some(card.id));
        let mut earlier = None;
        if !folded && card.state != "open" {
            let dir = self.dashboard_ref().map(|d| d.dir.clone()).unwrap_or_default();
            let reply = self.host_call(json!({"op": "decision.get", "dir": dir, "card": card.id}));
            earlier = reply["answer"]["option"].as_str().map(str::to_string);
        }
        if let Some(d) = self.dashboard_mut() {
            d.expanded = (!folded).then_some(card.id);
            (d.chosen, d.changing, d.earlier, d.line) = (None, false, earlier, String::new());
        }
    }

    /// Enter on the input line is the note: it sends when an option is chosen.
    pub(crate) fn dashboard_submit(&mut self, text: &str) {
        self.dashboard_send(text);
    }

    /// Sends the answer (or the change): the option chosen on the open card and the note on the input line (the person's own words when `Other` is chosen).
    fn dashboard_send(&mut self, typed: &str) {
        let Some(d) = self.dashboard_ref().cloned() else { return };
        let Some(card) = d.expanded.and_then(|id| d.cards.iter().find(|c| c.id == id)).cloned() else { return };
        let Some(option) = d.chosen.clone() else {
            self.dashboard_say("Choose an option first.");
            return;
        };
        let note = if typed.is_empty() { self.ed.text().to_string() } else { typed.to_string() };
        let note = note.trim().to_string();
        if option == OTHER && note.is_empty() {
            self.dashboard_say("Write your own words on the input line first.");
            return;
        }
        let change = card.state != "open";
        let mut request = json!({"op": if change { "decision.change" } else { "decision.answer" }, "dir": d.dir, "card": card.id, "option": option, "via": "window"});
        if !note.is_empty() {
            request["note"] = json!(note);
        }
        if change {
            request["tell"] = json!(d.tell);
        }
        let reply = self.host_call(request);
        if reply["ok"] != json!(1) {
            self.dashboard_say(&refusal(reply["error"].as_str().unwrap_or("unknown")));
            self.dashboard_load();
            return;
        }
        self.ed.clear();
        let who = self.session_word(&card.asker);
        let word = card.option(&option).map_or_else(|| "your own words".to_string(), |o| o.id.to_uppercase());
        let line = match (change, d.tell) {
            (false, _) => format!("Answered: {word}. Delivered to {who}."),
            (true, true) => format!("Changed to {word}. The session is told in one line."),
            (true, false) => format!("Changed to {word}. The session is not told."),
        };
        if let Some(dd) = self.dashboard_mut() {
            (dd.chosen, dd.changing, dd.expanded) = (None, false, None);
        }
        self.dashboard_load();
        self.dashboard_say(&line);
    }

    fn dashboard_say(&mut self, text: &str) {
        if let Some(d) = self.dashboard_mut() {
            d.line = text.to_string();
        }
        self.dirty = true;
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
        match key {
            Key::Named(NamedKey::ArrowDown) if !stops.is_empty() => {
                let to = focus.and_then(|f| stops.iter().copied().find(|s| *s > f)).or_else(|| focus.is_none().then(|| stops[0])).or(focus);
                self.dashboard_focus(to);
            }
            Key::Named(NamedKey::ArrowUp) if focus.is_some() => {
                let to = focus.and_then(|f| stops.iter().copied().rev().find(|s| *s < f));
                self.dashboard_focus(to);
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

    /// The screen in the window's dump: the project, the cards by number and state, what is chosen and where the keys are.
    pub(crate) fn dashboard_json(&self) -> Value {
        let Some(d) = self.dashboard_ref() else { return Value::Null };
        let (open, waiting, answered) = d.counts();
        let cards: Vec<Value> = d.cards.iter().map(|c| json!({"card": c.id, "title": c.title, "state": c.state, "delivery": c.delivery, "asker": c.asker, "options": c.options.iter().map(|o| o.id.clone()).collect::<Vec<_>>()})).collect();
        json!({"dir": d.dir, "open": open, "waiting": waiting, "answered": answered, "cards": cards, "expanded": d.expanded, "chosen": d.chosen, "changing": d.changing, "tell": d.tell, "focus": d.focus, "top": d.top, "line": d.line})
    }
}

#[cfg(test)]
#[path = "dashboard_ui_tests.rs"]
mod tests;

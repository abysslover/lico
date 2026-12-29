//! `M31-P07m`: a question an agent asked with the tool `decision` comes up by itself (the owner's words of 2026-12-25: a window that asks, with the background, the options with what speaks for and
//! against each, and a recommendation, answered while he works). The host says with its list of sessions which cards are open in any project. One this window has not shown yet is laid
//! over the conversation (`overchat.rs`), the Dashboard with that one card (`Dashboard::card_sheet`), once nothing is being typed or answered; `Later` or Esc puts it off, and the Dashboard icon stays lit until all are answered.

use cosmic_text::{Color, FontSystem, SwashCache};
use serde_json::{json, Value};

use super::board_ui::Look;
use super::cardscroll::Sheet;
use super::chatcard::age_label;
use super::controls::{wrap_cols, Controls};
use super::dashboard_ui::{part, CardView, Dashboard, Line, Opt, Row};
use super::panel::Step;
use super::ui::filelink::cardlink::Drawn;
use super::ui::toolbar::board_cards::{disc, CARD_CELLS};
use super::App;

/// The most rows of a title that stand still above the background: a longer one is scrolled with it.
const TITLE_ROWS: usize = 3;
/// The pill of the number and its ink, as in the dark theme (the light one tones both).
const BADGE: u32 = 0xFFF0_9A3E;
const BADGE_INK: u32 = 0xFF10_1318;

/// An open card of any project: the folder of the project and the number of the card there.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Question {
    pub dir: String,
    pub card: i64,
}

#[derive(Default)]
pub(crate) struct State {
    /// The open cards, the oldest first, as the host said them last.
    pub open: Vec<Question>,
    /// Those this window has brought up already: they do not come up by themselves again.
    pub shown: std::collections::HashSet<Question>,
    /// The number on the Dashboard icon and where the last frame drew it.
    pub badge: Option<(String, [f32; 4])>,
}

/// A paragraph in rows of `cols`, each after `lead`.
fn wrapped(lead: &str, text: &str, cols: usize) -> Vec<String> {
    wrap_cols(&super::clean_line(text), cols.saturating_sub(lead.len() + 1)).into_iter().map(|row| format!("{lead}{row}")).collect()
}

impl Dashboard {
    /// The lines of one card that are in sight.
    #[cfg(test)]
    pub(crate) fn card_lines(&self, now: u64, name: &dyn Fn(&str) -> String, size: (usize, usize)) -> Vec<Line> {
        self.card_sheet(now, name, size).lines()
    }

    /// The screen of one card, over the conversation or in the Dashboard: what is asked and by whom, the background, the choices (or the answer it has), the note and the buttons. The background is
    /// scrolled in its own lines when they are too few for it, so that the choices are there from the first moment (`cardscroll.rs`).
    pub(crate) fn card_sheet(&self, now: u64, name: &dyn Fn(&str) -> String, (rows, cols): (usize, usize)) -> Sheet {
        let mut head = Vec::new();
        if !self.solo {
            head.push(Line { text: "  < Back".into(), row: Row::Back, look: Look::Pager { label: "< Back".into(), focused: false } });
            head.push(plain(" ".into()));
        }
        let (rows, cols) = (if rows == 0 { 40 } else { rows }, if cols < 40 { 100 } else { cols.min(CARD_CELLS - 4) });
        let mut sheet = match self.cards.iter().find(|c| Some(c.id) == self.expanded) {
            None => Sheet::new([head, vec![plain("This question is gone.".into())], Vec::new(), Vec::new()], rows, [0; 2]),
            Some(card) => {
                let cols = cols - if self.solo { 0 } else { 2 }; // (the bar's room, which the box over the conversation has in its edge)
                let title: Vec<Line> = wrapped("  ", &card.title, cols).into_iter().map(plain).collect();
                let (still, mut text) = if title.len() > TITLE_ROWS { (Vec::new(), title) } else { (title, Vec::new()) };
                head.extend(still);
                head.push(dim(self.asked_line(card, now, name)));
                head.push(plain(" ".into()));
                text.extend(card.body.lines().map(str::trim_end).filter(|l| !l.is_empty()).flat_map(|l| wrapped("  ", l, cols)).map(plain));
                let mut choices = Vec::new();
                if self.takes_a_note() {
                    text.push(plain(" ".into()));
                    remarks(&mut text, [("If nobody decides", &card.if_undecided), ("Not approved", &card.not_approved)], cols);
                    self.choices(&mut choices, card, cols);
                } else if card.state != "withdrawn" {
                    self.standing(&mut choices, card, cols);
                }
                for part in [&mut text, &mut choices] {
                    while part.last().is_some_and(|l| l.text == " ") {
                        part.pop(); // (an empty line follows each of them anyway)
                    }
                }
                Sheet::new([head, text, choices, self.foot(card)], rows, self.scroll)
            }
        };
        sheet.focus(self.focus, self.tab);
        sheet
    }

    /// Who asked and when, and what happened to the card since.
    fn asked_line(&self, card: &CardView, now: u64, name: &dyn Fn(&str) -> String) -> String {
        let mut said = match age_label(now, card.at).as_str() {
            "now" => format!("{}, just now", name(&card.asker)),
            ago => format!("{}, {ago} ago", name(&card.asker)),
        };
        if !card.amended_by.is_empty() {
            said.push_str(&format!(", amended by {}", name(&card.amended_by)));
        }
        if card.was_automatic {
            said.push_str(", first decided automatically");
        }
        match card.revision {
            0 | 1 => {}
            2 if card.was_automatic => {}
            2 => said.push_str(", answer changed once"),
            n => said.push_str(&format!(", answer changed {} times", n - 1)),
        }
        match (card.state.as_str(), card.delivery.as_str()) {
            ("withdrawn", _) => said.push_str(", withdrawn"),
            ("answered", "pending" | "waiting" | "stalled") => said.push_str(", not delivered yet"),
            _ => {}
        }
        said
    }

    /// What stands still under the text: the tick box of a change, the note and `Send`, or `Change answer` (and `Keep it` for an automatic decision), and what the last action said.
    fn foot(&self, card: &CardView) -> Vec<Line> {
        let mut lines = vec![plain(" ".into())];
        let choosing = self.takes_a_note();
        if choosing {
            if self.changing {
                let label = "Tell the session about the change".to_string();
                lines.push(Line { text: format!("      [{}] {label}", if self.tell { "x" } else { " " }), row: Row::Tell, look: Look::Check { on: self.tell, label, focused: false } });
                lines.push(plain(" ".into()));
            }
            lines.push(Line { text: "      Note (optional)".into(), row: Row::Nothing, look: Look::Note });
        }
        if !self.line.is_empty() {
            lines.push(plain(format!("  {}", self.line)));
        }
        if choosing {
            lines.push(plain(" ".into()));
            lines.push(button(if self.changing { "Save change" } else { "Send" }, Row::Send));
        } else if card.state != "withdrawn" {
            if card.automatic {
                lines.push(button("Keep it", Row::Keep));
                lines.push(plain(" ".into()));
            }
            lines.push(button("Change answer", Row::Change));
        }
        if self.solo {
            lines.push(plain(" ".into()));
            lines.push(button("Later", Row::PutOff));
        }
        lines
    }

    /// The answer that stands: the option (or the person's own words), the note that went with it and what speaks for and against it. Under it, only to be read, the options that were not chosen, and
    /// what the asker recommended.
    fn standing(&self, lines: &mut Vec<Line>, card: &CardView, cols: usize) {
        let Some(id) = self.earlier.as_deref() else { return };
        let option = card.options.iter().find(|o| o.id == id);
        let (label, note) = option.map_or_else(|| (self.earlier_note.clone(), ""), |o| (labelled(&o.id, &o.text), self.earlier_note.as_str()));
        let mut words = wrap_cols(&super::clean_line(&label), cols.saturating_sub(32)).into_iter();
        let first = words.next().unwrap_or_default();
        let tag = if card.automatic { "Decided automatically" } else { "Your answer" };
        lines.push(Line { text: format!("      (*) {first}   {tag}"), row: Row::Nothing, look: Look::Radio { on: true, label: first, tag: tag.into(), focused: false } });
        for row in words.flat_map(|w| rows_of("", &w, cols)).chain(rows_of("", note, cols)) {
            lines.push(read(row));
        }
        lines.extend(option.into_iter().flat_map(|o| for_and_against(o, cols)).map(read));
        lines.push(plain(" ".into()));
        let others: Vec<&Opt> = card.options.iter().filter(|o| o.id != id).collect();
        if !others.is_empty() {
            lines.push(dim("Not chosen".into()));
        }
        for o in others {
            let mut words = wrap_cols(&super::clean_line(&labelled(&o.id, &o.text)), cols.saturating_sub(16)).into_iter();
            lines.push(plain(format!("          {}", words.next().unwrap_or_default())));
            lines.extend(words.flat_map(|w| rows_of("", &w, cols)).chain(for_and_against(o, cols)).map(read));
            lines.push(plain(" ".into()));
        }
        remarks(lines, [("Recommended", &card.recommendation), ("Not approved", &card.not_approved)], cols);
    }

    /// The choices of a card with what speaks for and against each, what the asker recommends, and the person's own words.
    fn choices(&self, lines: &mut Vec<Line>, card: &CardView, cols: usize) {
        let named = card.options.iter().any(|o| card.recommends(&o.id));
        for o in &card.options {
            let on = self.chosen.as_deref() == Some(o.id.as_str());
            let best = card.recommends(&o.id);
            let had = self.changing && self.earlier.as_deref() == Some(o.id.as_str());
            let mut words = wrap_cols(&super::clean_line(&labelled(&o.id, &o.text)), cols.saturating_sub(32)).into_iter();
            let label = words.next().unwrap_or_default();
            let tag = match (best, had) {
                (true, true) if card.automatic => "Recommended, decided automatically",
                (true, true) => "Recommended, your answer now",
                (true, false) => "Recommended",
                (false, true) => "Your answer now",
                _ => "",
            };
            lines.push(Line { text: format!("      ({}) {label}   {tag}", if on { "*" } else { " " }), row: Row::Option(o.id.clone()), look: Look::Radio { on, label, tag: tag.into(), focused: false } });
            let more = words.flat_map(|w| rows_of("", &w, cols)).chain(for_and_against(o, cols));
            let why = if best { rows_of("", card.reason(), cols) } else { Vec::new() };
            lines.extend(more.chain(why).map(|row| part(o, true, row)));
        }
        let on = self.chosen.as_deref() == Some(super::dashboard_ui::OTHER);
        let label = "Other (your own words)".to_string();
        lines.push(Line { text: format!("      ({}) {label}", if on { "*" } else { " " }), row: Row::Option(super::dashboard_ui::OTHER.into()), look: Look::Radio { on, label, tag: String::new(), focused: false } });
        lines.push(plain(" ".into()));
        remarks(lines, [("Recommended", if named { "" } else { &card.recommendation })], cols);
    }
}

/// What is said of the whole question under its options, each with its word; one that is empty is left out.
fn remarks<const N: usize>(lines: &mut Vec<Line>, said: [(&str, &str); N], cols: usize) {
    for (word, text) in said.into_iter().filter(|s| !s.1.is_empty()) {
        lines.extend(wrapped("", &format!("{word}: {text}"), cols.saturating_sub(4)).into_iter().map(dim));
        lines.push(plain(" ".into()));
    }
}

/// What speaks for an option and what against it.
fn for_and_against(o: &Opt, cols: usize) -> Vec<String> {
    [rows_of("+ ", &o.pro, cols), rows_of("\u{2212} ", &o.con, cols)].concat()
}

/// A further line of an option that is only to be read.
fn read(row: String) -> Line {
    Line { text: row.clone(), row: Row::Nothing, look: Look::More(row) }
}

fn plain(text: String) -> Line {
    Line { text, row: Row::Nothing, look: Look::Plain }
}

fn dim(words: String) -> Line {
    Line { text: format!("  {words}"), row: Row::Nothing, look: Look::Dim(words) }
}

fn button(label: &str, row: Row) -> Line {
    Line { text: format!("      [ {label} ]"), row, look: Look::Button { label: label.to_string(), focused: false } }
}

/// An option by its letter and its words.
fn labelled(id: &str, text: &str) -> String {
    if id == text { text.to_string() } else { format!("{}  {text}", id.to_uppercase()) }
}

/// A text of an option in rows, `mark` in front of the first and the others under its words.
fn rows_of(mark: &str, text: &str, cols: usize) -> Vec<String> {
    const LEAD: &str = "             ";
    if text.is_empty() {
        return Vec::new();
    }
    let under = " ".repeat(mark.chars().count());
    wrap_cols(&super::clean_line(text), cols.saturating_sub(LEAD.len() + 3)).into_iter().enumerate().map(|(i, row)| format!("{LEAD}{}{row}", if i == 0 { mark } else { &under })).collect()
}

impl CardView {
    /// All the words of the card, for the names in them.
    pub(crate) fn texts(&self) -> Vec<String> {
        let options = self.options.iter().flat_map(|o| [&o.text, &o.pro, &o.con]);
        [&self.title, &self.body, &self.recommendation, &self.if_undecided, &self.not_approved].into_iter().chain(options).cloned().collect()
    }
}

impl App {
    /// The names of files in the card that was just drawn in `rows` (`cardlink.rs`).
    pub(crate) fn decision_drawn(&mut self, buf: &mut [u32], size: (usize, usize), rows: &[Drawn]) {
        let Some(d) = self.dashboard_ref() else { return };
        let Some(card) = d.cards.iter().find(|c| Some(c.id) == d.expanded) else { return self.ui.links.card_gone() };
        let (dir, mut texts) = (d.dir.clone(), card.texts());
        texts.push(d.earlier_note.clone());
        self.card_names(buf, size, (dir, &texts), rows);
    }

    /// The host's list came: the open questions of every project. A new one comes up when nothing else is being done in the window; one on the screen that was answered or withdrawn elsewhere goes.
    pub(crate) fn questions_sync(&mut self, value: &Value) {
        let Some(list) = value.as_array() else { return };
        let open: Vec<Question> = list.iter().filter_map(|q| Some(Question { dir: q["dir"].as_str()?.to_string(), card: q["card"].as_i64()? })).collect();
        if open != self.ui.questions.open {
            self.ui.questions.shown.retain(|q| open.contains(q));
            self.ui.questions.open = open;
            self.dirty = true;
        }
        let on_screen = self.dashboard_ref().filter(|d| d.solo).map(|d| Question { dir: d.dir.clone(), card: d.expanded.unwrap_or(0) });
        if let Some(dir) = self.dashboard_ref().filter(|d| !d.solo).map(|d| d.dir.clone()) {
            // the person has the questions of this project in front in the Dashboard: closing it does not bring one of them up again (`M31-P07q`)
            let seen: Vec<Question> = self.ui.questions.open.iter().filter(|q| q.dir == dir).cloned().collect();
            self.ui.questions.shown.extend(seen);
        }
        match on_screen {
            Some(q) if self.approval_row_any_panel().is_some() => {
                self.ui.questions.shown.remove(&q); // an approval goes first: the question comes back after it
                self.panel_close();
            }
            Some(q) if !self.ui.questions.open.contains(&q) => self.question_next(None),
            None if self.free_for_a_question() => {
                if let Some(q) = self.ui.questions.open.iter().find(|q| !self.ui.questions.shown.contains(q)).cloned() {
                    self.question_open(q);
                }
            }
            _ => {}
        }
    }

    /// Nothing is typed, chosen or answered in the window at this moment, so a screen that comes up takes no key that was meant for something else.
    fn free_for_a_question(&self) -> bool {
        let ui = &self.ui;
        ui.workbench && ui.panel.is_none() && ui.menu_open.is_none() && ui.chatmenu.is_none() && !ui.sidebar.filter_focused && !ui.dragging && !ui.search.open && ui.sandbox.is_none()
            && self.modal_approval_row().is_none() && !self.page_active() && self.ed.text().is_empty() && self.preedit.is_empty()
    }

    fn question_open(&mut self, q: Question) {
        let reply = self.host_call(json!({"op": "decision.get", "dir": q.dir, "card": q.card}));
        self.ui.questions.shown.insert(q.clone()); // (asked once: a card that cannot be read does not come back each second)
        let Some(card) = CardView::from_json(&reply).filter(|c| c.state == "open") else { return };
        self.panel_open(Step::Dashboard);
        if let Some(p) = self.ui.panel.as_mut() {
            p.dashboard = Some(Dashboard { dir: q.dir, cards: vec![card], expanded: Some(q.card), solo: true, tell: true, ..Dashboard::default() });
        }
        self.dirty = true;
    }

    /// The question on the screen is done. After an answer the window goes to the conversation that asked, with its folder, where the answer arrives; the next open question that was not shown comes up over it.
    pub(super) fn question_next(&mut self, answered: Option<&str>) {
        let next = self.ui.questions.open.iter().find(|q| !self.ui.questions.shown.contains(q)).cloned();
        self.panel_close();
        if let Some(asker) = answered {
            self.go_to_the_asker(asker);
        }
        if let Some(q) = next {
            self.question_open(q);
        }
    }

    /// The conversation that asked comes in front and the left side shows its folder (nothing when it is gone or in front already).
    pub(super) fn go_to_the_asker(&mut self, asker: &str) {
        if self.session != asker && self.ui.rows.iter().any(|r| r.session == asker) {
            self.switch_to(asker);
        }
    }

    /// The window goes to another session by a click on a notice: the question on the screen comes up again over it (it may be what the notice was about).
    pub(crate) fn question_comes_back(&mut self) {
        if let Some(asked) = self.dashboard_ref().filter(|d| d.solo).map(|d| Question { dir: d.dir.clone(), card: d.expanded.unwrap_or(0) }) {
            self.ui.questions.shown.remove(&asked);
        }
    }

    /// `Later`: none of those that wait now comes up by itself again; the lit Dashboard icon brings them back.
    pub(super) fn questions_put_off(&mut self) {
        self.ui.questions.shown.extend(self.ui.questions.open.iter().cloned());
        self.panel_close();
        self.ui.flash = Some("Put off: the Dashboard icon brings the question back.".into());
    }

    /// How many questions wait in the project of the folder in front, and how many in all.
    pub(crate) fn questions_count(&self) -> (usize, usize) {
        let here = self.project_dir();
        let of_here = |q: &&Question| here.as_ref().is_some_and(|d| std::path::Path::new(d).starts_with(&q.dir));
        (self.ui.questions.open.iter().filter(of_here).count(), self.ui.questions.open.len())
    }

    /// The Dashboard icon where the project in front has no open question and another one has: that question. False when there is none.
    pub(super) fn question_from_the_icon(&mut self) -> bool {
        match (self.questions_count(), self.ui.questions.open.first().cloned()) {
            ((0, _), Some(q)) => {
                self.question_open(q);
                true
            }
            _ => false,
        }
    }

    /// The words of the Dashboard icon while questions wait.
    pub(crate) fn questions_word(&self) -> Option<String> {
        let wait = |n: usize| if n == 1 { "1 question waits for you".to_string() } else { format!("{n} questions wait for you") };
        match self.questions_count() {
            (_, 0) => None,
            (0, all) => Some(format!("Dashboard: {} in another folder", wait(all))),
            (here, all) if all > here => Some(format!("Dashboard: {}, {} more in other folders", wait(here), all - here)),
            (here, _) => Some(format!("Dashboard: {}", wait(here))),
        }
    }

    /// The number on the Dashboard icon: the questions of the project in front, which is what a click opens; with none there, those of the other projects.
    pub(crate) fn questions_badge(&self) -> Option<String> {
        let (here, all) = self.questions_count();
        match if here > 0 { here } else { all } {
            0 => None,
            n if n > 99 => Some("99+".into()),
            n => Some(n.to_string()),
        }
    }

    /// The number and its box in the window's dump.
    pub(crate) fn questions_badge_json(&self) -> Value {
        self.ui.questions.badge.as_ref().map_or(Value::Null, |(number, pill)| json!({"number": number, "rect": pill}))
    }
}

/// The pill with `number` over the upper right corner of the icon's box `r`; its own box.
pub(super) fn paint_badge(controls: &mut Controls, (fs, swash): (&mut FontSystem, &mut SwashCache), (buf, width, height): (&mut [u32], usize, usize), r: [f32; 4], s: f32, number: &str) -> [f32; 4] {
    let high = (16.0 * s).round();
    let words = controls.width(fs, number);
    let wide = (words + 8.0 * s).max(high).round();
    let (right, top) = (r[2] + (3.0 * s).round(), r[1] - (2.0 * s).round());
    let pill = [right - wide, top, right, top + high];
    let half = high * 0.5;
    for x in [pill[0] + half, pill[2] - half] {
        disc(buf, width, height, (x, pill[1] + half), half, BADGE);
    }
    super::controls::fill(buf, width, height, [pill[0] + half, pill[1], pill[2] - half, pill[3]], BADGE);
    let label_h = (controls.font_px + 4.0) * controls.scale;
    controls.text(fs, swash, buf, width, height, pill[0] + ((wide - words) * 0.5).floor(), pill[1] + ((high - label_h) * 0.5).floor(), pill[2] as i32, number, Color(BADGE_INK));
    pill
}

#[cfg(test)]
#[path = "question_tests.rs"]
mod tests;

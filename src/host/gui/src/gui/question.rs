//! `M31-P07m`: a question an agent asked with the tool `decision` comes up by itself (the owner's words of 2026-12-25: a window that asks, with the background, the options with what speaks for and
//! against each, and a recommendation, answered while he works). The host says with its list of sessions which cards are open in any project. One this window has not shown yet is laid
//! over the conversation (`overchat.rs`), the Dashboard with that one card (`Dashboard::solo`), once nothing is being typed or answered; `Later` or Esc puts it off, and the Dashboard icon stays lit until all are answered.

use cosmic_text::{Color, FontSystem, SwashCache};
use serde_json::{json, Value};

use super::board_ui::Look;
use super::chatcard::age_label;
use super::controls::{wrap_cols, Controls};
use super::dashboard_ui::{part, CardView, Dashboard, Line, Row};
use super::panel::Step;
use super::ui::toolbar::board_cards::disc;
use super::App;

/// The rows of the background that are shown at least, however low the window is.
const LEAST: usize = 3;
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
    wrap_cols(&super::clean(text), cols.saturating_sub(lead.len() + 1)).into_iter().map(|row| format!("{lead}{row}")).collect()
}

impl Dashboard {
    /// The screen of one question: who asks, the background (a part of it at a time when it is long), then the choices as in the Dashboard, and `Later` beside `Send`.
    pub(crate) fn solo_lines(&self, now: u64, name: &dyn Fn(&str) -> String, (rows, cols): (usize, usize)) -> Vec<Line> {
        let plain = |text: String| Line { text, row: Row::Nothing, look: Look::Plain };
        let button = |label: &str, row: Row| Line { text: format!("      [ {label} ]"), row, look: Look::Button { label: label.to_string(), focused: false } };
        let Some(card) = self.cards.iter().find(|c| Some(c.id) == self.expanded) else { return vec![plain("This question is gone.".into())] };
        let cols = if cols < 40 { 100 } else { cols };
        let mut head: Vec<Line> = wrapped("  ", &card.title, cols).into_iter().map(plain).collect();
        let ago = match age_label(now, card.at).as_str() {
            "now" => "just now".to_string(),
            a => format!("{a} ago"),
        };
        head.push(plain(format!("  {} asks, {ago}", name(&card.asker))));
        if !self.line.is_empty() {
            head.push(plain(format!("  {}", self.line)));
        }
        head.push(plain(" ".into()));
        let mut tail = vec![plain(" ".into())];
        self.choices(&mut tail, card, cols);
        tail.push(button("Later", Row::PutOff));
        let body: Vec<String> = card.body.lines().map(str::trim_end).filter(|l| !l.is_empty()).flat_map(|l| wrapped("  ", l, cols)).collect();
        let taken: usize = head.iter().chain(&tail).map(|l| wrap_cols(&l.text, cols).len().max(1)).sum();
        let room = rows.saturating_sub(taken + 1).max(LEAST);
        let pages = body.len().div_ceil(room).max(1);
        let page = self.part % pages;
        let mut lines = head;
        lines.extend(body.into_iter().skip(page * room).take(room).map(plain));
        if pages > 1 {
            let label = format!("Background {} of {pages}: read on", page + 1);
            lines.push(button(&label, Row::ReadOn));
        }
        lines.extend(tail);
        if let Some(at) = self.focus.filter(|f| *f < lines.len()) {
            lines[at].look.focus(self.tab);
        }
        lines
    }

    /// The choices of an open card with what speaks for and against each in full, the person's own words, what the asker recommends, and `Send`.
    fn choices(&self, lines: &mut Vec<Line>, card: &CardView, cols: usize) {
        let said = |lines: &mut Vec<Line>, lead: &str, text: String| lines.extend(wrapped(lead, &text, cols).into_iter().map(|text| Line { text, row: Row::Nothing, look: Look::Plain }));
        for o in &card.options {
            let on = self.chosen.as_deref() == Some(o.id.as_str());
            let best = card.recommends(&o.id);
            let mut words = wrap_cols(&super::clean(&o.text), cols.saturating_sub(32)).into_iter();
            let label = format!("{}  {}", o.id.to_uppercase(), words.next().unwrap_or_default());
            let tag = if best { "Recommended" } else { "" };
            lines.push(Line { text: format!("      ({}) {label}   {tag}", if on { "*" } else { " " }), row: Row::Option(o.id.clone()), look: Look::Radio { on, label, tag: tag.into(), focused: false } });
            let why = [("For", &o.pro), ("Against", &o.con)].into_iter().filter(|(_, text)| !text.is_empty()).map(|(word, text)| format!("{word}: {text}"));
            for text in words.chain(why) {
                lines.extend(wrapped("             ", &text, cols).into_iter().map(|row| part(o, true, row)));
            }
        }
        let on = self.chosen.as_deref() == Some(super::dashboard_ui::OTHER);
        let label = "Other (your own words)".to_string();
        lines.push(Line { text: format!("      ({}) {label}", if on { "*" } else { " " }), row: Row::Option(super::dashboard_ui::OTHER.into()), look: Look::Radio { on, label, tag: String::new(), focused: false } });
        lines.push(Line { text: " ".into(), row: Row::Nothing, look: Look::Plain });
        for (word, text) in [("Recommended", &card.recommendation), ("If nobody decides", &card.if_undecided), ("Not approved", &card.not_approved)] {
            if !text.is_empty() {
                said(lines, "        ", format!("{word}: {text}"));
            }
        }
        lines.push(Line { text: "        Your note is written on the line below.".into(), row: Row::Nothing, look: Look::Note });
        lines.push(Line { text: "      [ Send ]".into(), row: Row::Send, look: Look::Button { label: "Send".into(), focused: false } });
    }
}

impl App {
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
        disc(buf, width, height, (x, pill[1] + half), half, super::theme::tone(BADGE));
    }
    super::controls::fill(buf, width, height, [pill[0] + half, pill[1], pill[2] - half, pill[3]], BADGE);
    let label_h = (controls.font_px + 4.0) * controls.scale;
    controls.text(fs, swash, buf, width, height, pill[0] + ((wide - words) * 0.5).floor(), pill[1] + ((high - label_h) * 0.5).floor(), pill[2] as i32, number, Color(BADGE_INK));
    pill
}

#[cfg(test)]
#[path = "question_tests.rs"]
mod tests;

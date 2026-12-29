//! `M31-P07m`: a question laid over the conversation, as an approval is (the owner's words of 2026-12-25: the conversation stays in sight and a window asks what to do, instead of a screen that takes
//! its place). What is asked is a list of lines with their looks, the ones a panel has; this gives them a box in the middle of the conversation, dims what lies behind and takes the clicks.

use lico_gui_primitives::lang;
use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};

use super::approval_modal::{darken_region, DIVIDER, MODAL_BG, SHADOW_BG};
use super::board_ui::Look;
use super::controls::{wrap_cols, Action};
use super::dashboard_ui::{Line, Row};
use super::panel::confirm::Ask;
use super::panel::ctxask::{question, Choice};
use super::ui::rect;
use super::ui::row::ctxrow;
use super::ui::toolbar::board_cards::{drawn_words, Sheet};
use super::App;

const EDGE: u32 = 0xFFE5_A93C;
const HEAD: u32 = 0xFF23_1E16;
/// The widest the box is, in logical pixels.
const WIDEST: f32 = 860.0;

#[derive(Default)]
pub(crate) struct State {
    /// The rows and the columns the box holds, from the last frame.
    pub size: (usize, usize),
    /// Where each line of the last frame can be pressed.
    lines: Vec<(usize, [f32; 4])>,
    /// The scroll bars of the background and of the choices of the card that is open (`cardscroll.rs`), and where its choices begin on the screen.
    pub bars: [super::scrollbar::Bar; 2],
    pub choices_top: Option<f32>,
}

impl App {
    /// Whether the panel that is open is laid over the conversation instead of taking its place.
    pub(crate) fn over_chat(&self) -> bool {
        self.dashboard_ref().is_some_and(|d| d.solo) || self.context_asked().is_some()
    }

    /// The text of a panel that takes the place of the conversation; none when none is open or the open one lies over it.
    pub(crate) fn full_panel_view(&self) -> Option<(String, Vec<String>)> {
        if self.over_chat() { None } else { self.panel_view() }
    }

    pub(crate) fn draw_over_chat(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, chat_top: f32, bottom: f32) {
        self.ui.over.lines.clear();
        if !self.over_chat() {
            return;
        }
        let s = self.ui.scale.max(1.0);
        let (lh, cw, pad) = ((self.line_h() * s).floor().max(18.0), self.char_w() * s, (16.0 * s).floor());
        let left = list_w as f32;
        let wide = (WIDEST * s).min(width as f32 - left - 2.0 * pad).floor();
        let (rows, cols) = ((((bottom - chat_top - 2.0 * pad) / lh) as usize).saturating_sub(2), ((wide - 2.0 * pad) / cw).max(0.0) as usize);
        self.ui.over.size = (rows, cols);
        let Some((heading, lines)) = self.over_chat_lines() else { return };
        let high = (lines.len() as f32 + 1.0) * lh + 1.5 * pad;
        let x0 = (left + (width as f32 - left - wide) * 0.5).floor();
        let y0 = (chat_top + (bottom - chat_top - high) * 0.45).max(chat_top + 2.0 * s).floor();
        let (x1, y1) = (x0 + wide, (y0 + high).min(bottom).floor());
        darken_region(buf, width, height, list_w, chat_top.max(0.0) as usize, width, bottom.max(0.0) as usize, 150);
        let edge = (2.0 * s).round().max(2.0);
        let mut block = |r: [f32; 4], colour: u32| rect(buf, width, height, r[0] as i32, r[1] as i32, (r[2] - r[0]) as i32, (r[3] - r[1]) as i32, colour);
        let shade = (6.0 * s).floor();
        let head = y0 + edge + lh + 0.5 * pad;
        block([x0 + shade, y0 + shade, x1 + shade, y1 + shade], SHADOW_BG);
        block([x0, y0, x1, y1], EDGE);
        block([x0 + edge, y0 + edge, x1 - edge, y1 - edge], MODAL_BG);
        block([x0 + edge, y0 + edge, x1 - edge, head], HEAD);
        block([x0 + edge, head, x1 - edge, head + s.round().max(1.0)], DIVIDER);
        let card = self.context_asked().is_none();
        let said: Vec<bool> = lines.iter().map(|line| self.card_says(&line.text)).collect();
        let ranges: Vec<Option<(f32, f32)>> = (0..lines.len()).map(|i| head + 0.25 * pad + i as f32 * lh).map(|y| (y + lh <= y1).then_some((y, y + lh))).collect();
        if let Some(fs) = self.font_system.as_mut() {
            let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
            let controls = &mut self.ui.controls;
            controls.target([left, chat_top, width as f32, bottom], Action::ModalBackdrop);
            controls.text(fs, swash, buf, width, height, x0 + pad, y0 + edge + 0.25 * pad, (x1 - pad) as i32, &heading, Color::rgb(0xFF, 0xCC, 0x66));
            for (i, line) in lines.iter().enumerate() {
                let Some((top, end)) = ranges[i] else { continue };
                if line.look == Look::Plain {
                    let _own = (card && !said[i]).then(lang::as_is);
                    controls.text(fs, swash, buf, width, height, x0 + pad, top, (x1 - 0.5 * pad) as i32, &line.text, Color::rgb(0xEE, 0xF2, 0xF8));
                }
                if line.row != Row::Nothing {
                    let place = [x0 + edge, top, x1 - edge, end];
                    controls.target(place, Action::OverChat(i));
                    self.ui.over.lines.push((i, place));
                }
            }
        }
        let looks: Vec<Look> = lines.iter().map(|l| l.look.clone()).collect();
        let above = self.card_sheet().and_then(|c| c.above());
        let sheet = Sheet { looks: &looks, specs: &[], ranges: &ranges, across: [x0 + pad, x1 - pad, x1 - edge], ground: MODAL_BG, above };
        self.looks_paint(buf, (width, height), s, sheet);
        self.draw_card_bars(buf, (width, height), (x0 + pad, x1 - edge - (super::scrollbar::BAR + 2.0) * s), &ranges, s);
        self.decision_drawn(buf, (width, height), &drawn_words(&lines, &ranges, x0 + pad, cw, s));
        self.draw_image_peek(buf, width, height, (left, chat_top, bottom)); // (over the question, not under it)
        self.draw_chatmenu(buf, width, height);
    }

    /// The heading and the lines of the question of the context (`ctxask.rs` says what it offers).
    pub(crate) fn context_lines(&self, ask: &Ask) -> (String, Vec<Line>) {
        let plain = |text: String| Line { text, row: Row::Nothing, look: Look::Plain };
        let Some(row) = self.ui.rows.iter().find(|r| r.session == ask.session) else { return ("Reset session".into(), vec![plain("  This session is gone.".into())]) };
        let (said, choices) = question(row, ctxrow::limits().limit);
        let cols = match self.ui.over.size.1 {
            0 => 70, // before the first frame
            wide => wide.saturating_sub(16).max(20),
        };
        let _language = lang::scoped(self.ui.language); // (the rows of an explanation are as many for a press as they are for the eye)
        let mut lines = vec![plain(format!("  {said}")), plain("  Every answer reads all of it again: a long one is slower and costs more.".into()), plain(" ".into())];
        for Choice { key, label, means, best, over } in choices {
            if let Some(over) = over {
                lines.push(plain(" ".into()));
                lines.extend(wrap_cols(&lang::say(over), cols).into_iter().filter(|said| !said.is_empty()).map(|said| plain(format!("  {said}"))));
            }
            let tag = if best { "Recommended".to_string() } else { String::new() };
            let text = format!("  {key}  {label}{}", if best { "   (recommended)" } else { "" });
            lines.push(Line { text, row: Row::Option(key.into()), look: Look::Radio { on: false, label: label.into(), tag, focused: false } });
            for means in wrap_cols(&lang::say(&means), cols).into_iter().filter(|m| !m.is_empty()) {
                let text = format!("        {means}");
                lines.push(Line { row: Row::Part(key.into()), look: Look::More(text.clone()), text });
            }
        }
        ("Reset session".into(), lines)
    }

    /// A press on a line of that question: a choice is done at once.
    pub(crate) fn context_pick_line(&mut self, line: usize) {
        let Some((_, lines)) = self.context_asked().map(|ask| self.context_lines(ask)) else { return };
        if let Some(Row::Option(key) | Row::Part(key)) = lines.into_iter().nth(line).map(|l| l.row) {
            self.context_pick(&key);
        }
    }

    /// A press on a line of the question.
    pub(crate) fn over_chat_click(&mut self, action: &Action) -> bool {
        let Action::OverChat(line) = action else { return false };
        if self.context_asked().is_some() {
            self.context_pick_line(*line);
        } else {
            self.dashboard_click(*line);
        }
        self.dirty = true;
        true
    }

    /// Where the lines that can be pressed were drawn, for the window's dump.
    pub(crate) fn over_chat_json(&self) -> Value {
        if !self.over_chat() {
            return Value::Null;
        }
        json!(self.ui.over.lines.iter().map(|(i, r)| json!({"line": i, "rect": r})).collect::<Vec<_>>())
    }
}

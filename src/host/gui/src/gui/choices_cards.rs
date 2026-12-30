//! The model and the effort as pictures (`M25-P14b`). The model cards (a box with the name, a tick on the one that runs now, the ring on the one the keys are on) and the efforts as pictures of bars
//! of the wizard's size (`Icon::Level`: as many bars filled as the effort is high, the rest hollow) are painted over the text lines of `choices_ui.rs`, as the sign-in screen's pictures are over its
//! lines (`login_cards.rs`): a veil of the window's own ground covers the lines, the text stays the model (the dump, the keys, the words the tests read) and shows alone when the window is too
//! small. A card or a picture that cannot be chosen now (the program is busy, has not said what it offers, or the model does not take that effort) is grey, and a click on it says why.

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};

use super::super::super::controls::{self, Action};
use super::super::super::panel::choices_ui::{card_cols, Group, View, CARD_ROW_LINES, LABEL_LINES, TILE_LINES, WHO_ROW_LINES};
use super::super::super::panel::Step;
use super::super::super::{App, BACKGROUND};
use super::icons::{self, Icon};
use super::login_cards::{badge, DIM, OK};
use super::picker::{draw_tiles, tile_rects, Look, FILL, GREY_FILL, GREY_INK, INK, LIT, RING};

const EDGE: u32 = 0xFF3A_4658;
/// What is chosen and in use when the turn has ended.
const NEXT: u32 = 0xFFE8_B04A;

/// Where the parts are, inside the band the veil covers: the label of the models, the cards in rows of `card_cols` columns, the label of the efforts and the row of pictures.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layout {
    /// The cards of the first row of an Orchestrator of agy (whose model the rows show), three in one row; none for any other session.
    pub(crate) whos: Vec<(usize, [f32; 4])>,
    pub(crate) model_label: [f32; 4],
    /// The index of the model (in the program's list) and the box of its card.
    pub(crate) cards: Vec<(usize, [f32; 4])>,
    pub(crate) effort_label: Option<[f32; 4]>,
    pub(crate) tiles: Vec<(usize, [f32; 4])>,
}

/// The layout of `view` in `band` (left, top, right, bottom in pixels) with lines `lh` tall and a character `cw` wide at scale `s`; none when the band cannot hold it (a window too small: the text
/// stays, nothing is painted over it).
pub(crate) fn layout(band: [f32; 4], s: f32, lh: f32, cw: f32, view: &View) -> Option<Layout> {
    let n = view.cards.len();
    if n == 0 {
        return None;
    }
    let (cols, gap) = (card_cols(n), (0.5 * lh).round());
    let rows = n.div_ceil(cols);
    let width = (band[2] - band[0] - 4.0 * s).min(96.0 * cw);
    let card_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    if card_w < 10.0 * cw {
        return None;
    }
    let (card_h, pitch) = ((1.6 * lh).round(), CARD_ROW_LINES as f32 * lh);
    let mut y = band[1];
    let who_w = ((width - gap * (view.whos.len().max(1) as f32 - 1.0)) / view.whos.len().max(1) as f32).floor();
    let whos: Vec<(usize, [f32; 4])> = view.whos.iter().enumerate().map(|(k, w)| (w.index, [(band[0] + k as f32 * (who_w + gap)).round(), y.round(), (band[0] + k as f32 * (who_w + gap) + who_w).round(), y.round() + card_h + lh.round()])).collect();
    if !whos.is_empty() {
        if who_w < 10.0 * cw {
            return None;
        }
        y += WHO_ROW_LINES as f32 * lh;
    }
    let model_label = [band[0], y, band[2], y + lh];
    y += LABEL_LINES as f32 * lh;
    let cards = view
        .cards
        .iter()
        .enumerate()
        .map(|(k, c)| {
            let (row, col) = (k / cols, k % cols);
            let x = band[0] + col as f32 * (card_w + gap);
            (c.index, [x.round(), (y + row as f32 * pitch).round(), (x + card_w).round(), (y + row as f32 * pitch).round() + card_h])
        })
        .collect();
    y += pitch * rows as f32;
    let (mut effort_label, mut tiles) = (None, Vec::new());
    if !view.levels.is_empty() {
        effort_label = Some([band[0], y, band[2], y + lh]);
        y += LABEL_LINES as f32 * lh;
        let rects = tile_rects([band[0], y, band[2], y + TILE_LINES as f32 * lh], s, view.levels.len());
        if rects.is_empty() {
            return None;
        }
        tiles = view.levels.iter().zip(rects).map(|(l, r)| (l.index, r)).collect();
        y += TILE_LINES as f32 * lh;
    }
    (y <= band[3] + 1.0).then_some(Layout { whos, model_label, cards, effort_label, tiles })
}

impl App {
    /// The pictures over the veil (nothing on any other screen, and nothing when the band does not fit on the screen: then the text shows).
    pub(super) fn choices_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        self.ui.toolbar_geom.choices.clear();
        let Some(c) = self.ui.panel.as_ref().filter(|p| p.step == Step::Choices).and_then(|p| p.choices.as_ref()) else { return };
        let (view, lines) = (c.view(), c.band_lines());
        let (Some(first), Some(last)) = (self.line_range(0), self.line_range(lines - 1)) else { return };
        let (lh, cw) = ((last.1 - first.0) / lines as f32, self.char_w() * s);
        let band = [list_w as f32 + 4.0 * s, first.0, width as f32 - 4.0 * s, last.1];
        let Some(lay) = layout(band, s, lh, cw, &view) else { return };
        controls::fill(buf, width, height, [list_w as f32 + 1.0, first.0, width as f32, last.1], BACKGROUND); // the veil over the text
        let mouse = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let over = |r: &[f32; 4]| mouse.0 >= r[0] && mouse.0 < r[2] && mouse.1 >= r[1] && mouse.1 < r[3];
        let (b, ring) = (s.round().max(1.0), (2.0 * s).round().max(2.0));
        for ((_, r), card) in lay.cards.iter().zip(&view.cards) {
            let (fill, edge) = match (card.enabled, card.focused || over(r)) {
                (false, _) => (GREY_FILL, GREY_FILL),
                (true, true) => (LIT, RING),
                (true, false) => (FILL, if card.current { OK } else if card.next { NEXT } else { EDGE }),
            };
            if card.focused {
                controls::fill(buf, width, height, [r[0] - ring, r[1] - ring, r[2] + ring, r[3] + ring], RING);
            }
            controls::fill(buf, width, height, *r, edge);
            controls::fill(buf, width, height, [r[0] + b, r[1] + b, r[2] - b, r[3] - b], fill);
            if card.current {
                let side = r[3] - r[1];
                icons::draw(buf, width, height, Icon::Check, [r[2] - side, r[1], r[2], r[3]], OK, fill);
            }
        }
        for ((_, r), who) in lay.whos.iter().zip(&view.whos) {
            let (fill, edge) = if who.focused || over(r) { (LIT, RING) } else { (FILL, if who.shown { OK } else { EDGE }) };
            if who.focused {
                controls::fill(buf, width, height, [r[0] - ring, r[1] - ring, r[2] + ring, r[3] + ring], RING);
            }
            controls::fill(buf, width, height, *r, edge);
            let inner = if who.shown { (2.0 * b).max(2.0) } else { b }; // the one the rows show has the thicker edge
            controls::fill(buf, width, height, [r[0] + inner, r[1] + inner, r[2] - inner, r[3] - inner], fill);
        }
        let looks: Vec<Look> = lay.tiles.iter().zip(&view.levels).map(|((_, r), l)| Look { icon: Icon::Level(l.lit, l.of), enabled: l.enabled, focused: l.focused, hovered: l.enabled && over(r) }).collect();
        let rects: Vec<[f32; 4]> = lay.tiles.iter().map(|(_, r)| *r).collect();
        draw_tiles(buf, width, height, s, &rects, &looks);
        for ((_, r), l) in lay.tiles.iter().zip(&view.levels) {
            if l.next {
                let e = (2.0 * b).max(2.0);
                for side in [[r[0], r[1], r[2], r[1] + e], [r[0], r[3] - e, r[2], r[3]], [r[0], r[1], r[0] + e, r[3]], [r[2] - e, r[1], r[2], r[3]]] {
                    controls::fill(buf, width, height, side, NEXT);
                }
            }
            if l.current {
                badge(buf, width, height, *r, Icon::Check, OK, s);
            }
        }
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let (label_h, pad) = ((controls.font_px + 4.0) * controls.scale, (8.0 * s).round());
        let page = if view.page.1 > 1 { format!("Model   page {} of {}", view.page.0, view.page.1) } else { "Model".to_string() };
        controls.text(fs, swash, buf, width, height, lay.model_label[0], lay.model_label[1] + (lh - label_h) * 0.5, lay.model_label[2] as i32, &page, Color(DIM));
        if let Some(r) = lay.effort_label {
            controls.text(fs, swash, buf, width, height, r[0], r[1] + (lh - label_h) * 0.5, r[2] as i32, "Effort", Color(DIM));
        }
        for ((_, r), card) in lay.cards.iter().zip(&view.cards) {
            let next_w = if card.next { controls.width(fs, "next") + pad } else { 0.0 };
            if card.next {
                controls.text(fs, swash, buf, width, height, r[2] - next_w, r[1] + (r[3] - r[1] - label_h) * 0.5, r[2] as i32, "next", Color(NEXT));
            }
            let room = r[2] - pad - next_w - if card.current { r[3] - r[1] } else { 0.0 };
            controls.text(fs, swash, buf, width, height, r[0] + pad, r[1] + (r[3] - r[1] - label_h) * 0.5, room as i32, &card.name, Color(if card.enabled { INK } else { GREY_INK }));
        }
        for ((_, r), who) in lay.whos.iter().zip(&view.whos) {
            let half = (r[3] - r[1]) * 0.5; // the name in the upper half, what it is on in the lower
            controls.text(fs, swash, buf, width, height, r[0] + pad, r[1] + (half - label_h) * 0.5 + 2.0 * s, (r[2] - pad) as i32, who.name, Color(INK));
            controls.text(fs, swash, buf, width, height, r[0] + pad, r[1] + half + (half - label_h) * 0.5 - 2.0 * s, (r[2] - pad) as i32, &who.on, Color(DIM));
        }
        for ((_, r), l) in lay.tiles.iter().zip(&view.levels) {
            let w = controls.width(fs, &l.name);
            let x = (r[0] + (r[2] - r[0] - w) * 0.5).max(r[0] + cw * 0.25);
            controls.text(fs, swash, buf, width, height, x, r[3] - label_h - 2.0 * s, r[2] as i32, &l.name, Color(if l.next { NEXT } else if l.enabled { DIM } else { GREY_INK }));
        }
        let mut geom: Vec<(&'static str, usize, [f32; 4])> = Vec::new();
        for (i, r) in &lay.whos {
            controls.target(*r, Action::ChoiceWho(*i));
            geom.push(("who", *i, *r));
        }
        for (i, r) in &lay.cards {
            controls.target(*r, Action::ChoiceModel(*i));
            geom.push(("model", *i, *r));
        }
        for (i, r) in &lay.tiles {
            controls.target(*r, Action::ChoiceEffort(*i));
            geom.push(("effort", *i, *r));
        }
        self.ui.toolbar_geom.choices = geom;
    }

    /// A click on a card or on a picture of an effort: the same as the keys on it and Enter. True when the action was one of these.
    pub(crate) fn choices_click(&mut self, action: &Action) -> bool {
        match action {
            Action::ChoiceModel(i) => self.choices_click_at(Group::Model, *i),
            Action::ChoiceEffort(i) => self.choices_click_at(Group::Effort, *i),
            Action::ChoiceWho(i) => self.choices_click_at(Group::Who, *i),
            _ => return false,
        }
        true
    }

    /// The window for the dump: what runs now, what is offered, the keys' row, the sentence, and the rectangle each card and each picture was painted at (none when the text shows alone).
    pub(crate) fn choices_json(&self) -> Value {
        let Some(c) = self.ui.panel.as_ref().filter(|p| p.step == Step::Choices).and_then(|p| p.choices.as_ref()) else { return Value::Null };
        let g = &self.ui.toolbar_geom.choices;
        let rect = |name: &str, i: usize| g.iter().find(|(n, k, _)| *n == name && *k == i).map(|(_, _, r)| json!(r));
        let v = c.view();
        json!({
            "session": c.session, "provider": c.provider, "ready": c.ready, "busy": c.busy, "loading": c.loading, "model": c.model, "effort": c.effort, "ultracode": c.ultra, "next": c.next.words(),
            "group": c.group.name(), "sentence": c.sentence, "page": [v.page.0, v.page.1], "ids": c.models.iter().map(|m| &m.id).collect::<Vec<_>>(),
            "models": v.cards.iter().map(|k| json!({"index": k.index, "name": k.name, "current": k.current, "next": k.next, "focused": k.focused, "enabled": k.enabled, "rect": rect("model", k.index)})).collect::<Vec<_>>(),
            "efforts": v.levels.iter().map(|l| json!({"index": l.index, "name": l.name, "lit": l.lit, "of": l.of, "current": l.current, "next": l.next, "focused": l.focused, "enabled": l.enabled, "rect": rect("effort", l.index)})).collect::<Vec<_>>(),
            "whos": v.whos.iter().map(|w| json!({"index": w.index, "name": w.name, "on": w.on, "shown": w.shown, "focused": w.focused, "rect": rect("who", w.index)})).collect::<Vec<_>>(),
            "pictured": !g.is_empty(),
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/choices_cards_tests.rs"]
mod tests;

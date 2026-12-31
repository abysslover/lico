//! `M27-P04c-S1`: the board drawn over its text lines. The Dashboard stays a list of text lines (the text is the model for the keys, the dump and the tests); `Look` (in `board_ui.rs`) says how each
//! line is drawn, and this paints it as the sign-in screen and the model cards are painted (`login_cards.rs`, `choices_cards.rs`): a veil of the window's own ground over the line, then the tabs as
//! boxes, the columns of a row, round choices, a tick box, buttons and the box of the note, each on the line it stands for, so a click on a picture is a click on its line. When the window is too small
//! for the columns nothing is painted over the text and the lines show as they are.

use cosmic_text::{Attrs, AttrsList, Buffer, BufferLine, Color, Family, FontSystem, LineEnding, Metrics, Shaping, SwashCache, Wrap};

use super::super::super::board_ui::{columns, note_shown, tab_boxes, ColSpec, Look, Mark, DASHBOARD_COLS, WORDS_COLS};
use super::super::super::controls::{self, Action, Controls};
use super::super::super::{App, BACKGROUND};
use super::icons::{self, Icon};
use super::login_cards::{DIM, OK};
use super::picker::{FILL, GREY_INK, INK, LIT, RING};
use super::super::search;
use super::super::super::dashboard_ui::{one_row, Line, Row};
use super::super::super::numbers_view::CLOSE;
use super::numbers_paint;
use super::reports_paint;
use super::super::filelink::cardlink::Drawn;
use super::super::super::theme::tone;

const FIELD: u32 = 0xFF13_1922;
const EDGE: u32 = 0xFF3A_4658;
const OPEN: u32 = 0xFFE8_C468;
const RECORDED: u32 = 0xFF8E_C8F0;
/// The box of a choice, of the one the asker recommends (another ground, a green edge), and of each while the pointer is on it; the ink on a green tag.
const BEST: u32 = 0xFF1B_3B2C;
const BEST_OVER: u32 = 0xFF25_4E3A;
const OVER: u32 = 0xFF2E_3C50;
const TAG_INK: u32 = 0xFF0E_1A14;
/// The mark of what speaks against a choice.
const AGAINST: u32 = 0xFFE8_8A7A;
/// The cells the rows of the board are indented by: the arrow of a hit stands there.
const INDENT: usize = 2;
/// The part of a line by which a card, a button and the box of the note are higher than their line, above and below: the lines beside them are empty (`M31-P11`).
const ROOM: f32 = 0.28;
/// The widest the page of one card is, in cells: longer lines are hard to read.
pub(crate) const CARD_CELLS: usize = 112;
/// The cells the choices, the tick box and the buttons of an open card are indented by.
const IN_CARD: usize = 6;

/// A filled disc (the round choice and the dot of a state) in the look of the window; pixels outside the buffer are left alone.
pub(crate) fn disc(buf: &mut [u32], width: usize, height: usize, (cx, cy): (f32, f32), r: f32, color: u32) {
    let color = tone(color);
    let (x0, x1, y0, y1) = ((cx - r).floor().max(0.0) as usize, ((cx + r).ceil() as usize).min(width.saturating_sub(1)), (cy - r).floor().max(0.0) as usize, ((cy + r).ceil() as usize).min(height.saturating_sub(1)));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= r * r {
                buf[y * width + x] = color;
            }
        }
    }
}

/// Where the words of a round choice begin, and the radius of its circle, in a line between `y0` and `y1`.
fn choice_words(x0: f32, (y0, y1): (f32, f32), cw: f32, s: f32) -> (f32, f32) {
    let r = (y1 - y0 - 2.0 * s.round().max(1.0)) * 0.36;
    (x0 + IN_CARD as f32 * cw + 2.0 * r + (8.0 * s).round(), r)
}

/// The words of a line of a card as they are drawn and where they begin; none for a line that is a control.
fn words_of(line: &Line, x0: f32, y: (f32, f32), cw: f32, s: f32) -> Option<(f32, &str)> {
    match &line.look {
        Look::Plain => Some((x0, &line.text)),
        Look::Dim(words) => Some((x0 + INDENT as f32 * cw, words)),
        Look::More(words) => Some((x0, words)),
        Look::Radio { label, .. } => Some((choice_words(x0, y, cw, s).0, label)),
        _ => None,
    }
}

/// The words of a card as they were drawn at `ranges`, from `x0` in cells of `cw`.
pub(crate) fn drawn_words(lines: &[Line], ranges: &[Option<(f32, f32)>], x0: f32, cw: f32, s: f32) -> Vec<Drawn> {
    let one = |(line, range): (&Line, &Option<(f32, f32)>)| {
        let y = (*range)?;
        let (x, words) = words_of(line, x0, y, cw, s)?;
        Some(Drawn { words: words.to_string(), x, y, chooses: line.row != Row::Nothing })
    };
    lines.iter().zip(ranges).filter_map(one).collect()
}

fn mark_colour(mark: Mark) -> u32 {
    match mark {
        Mark::Open => OPEN,
        Mark::Recorded => RECORDED,
        Mark::Decided => OK,
        Mark::Withdrawn => GREY_INK,
        Mark::Neutral => RECORDED,
    }
}

/// Paints a single-line `Search words` label with amber pills and high-contrast ink on every matched term (`M33-P91`).
#[allow(clippy::too_many_arguments)]
fn paint_highlighted_text(
    controls: &mut Controls,
    fs: &mut FontSystem,
    swash: &mut SwashCache,
    buf: &mut [u32],
    (width, height): (usize, usize),
    (x, y0, y1, ty, clip, air): (f32, f32, f32, f32, i32, f32),
    text: &str,
    ink: Color,
    terms: &[String],
) -> f32 {
    let ranges = search::match_ranges(text, terms);
    if ranges.is_empty() {
        return controls.text(fs, swash, buf, width, height, x, ty, clip, text, ink);
    }
    let s = controls.scale;
    let fp = if controls.font_px <= 0.0 { 14.0 } else { controls.font_px };
    let lh = fp + 4.0;
    let mut b = Buffer::new(fs, Metrics::new(fp * s, lh * s));
    b.set_wrap(Wrap::None);
    b.set_size(Some(4000.0), Some(lh * s));
    let base = Attrs::new().family(Family::Monospace);
    let attrs = search::tint_match_ranges(AttrsList::new(&base), &ranges, search::KEYWORD_INK);
    b.lines.clear();
    b.lines.push(BufferLine::new(text, LineEnding::None, attrs, Shaping::Advanced));
    b.shape_until_scroll(fs, true);
    let mut w = 0.0f32;
    let mut glyphs = Vec::new();
    for run in b.layout_runs() {
        w = w.max(run.line_w);
        for g in run.glyphs {
            glyphs.push((g.start, g.end, g.x, g.x + g.w));
        }
    }
    for (gx0, gx1) in search::span_x_boxes(glyphs, &ranges) {
        let px0 = (x + gx0 - 1.0).max(x);
        let px1 = (x + gx1 + 1.0).min(clip as f32);
        if px1 > px0 {
            controls::fill(buf, width, height, [px0, y0 + air, px1, y1 - air], search::KEYWORD_BG);
        }
    }
    lico_gui_primitives::pixels::blit(&mut b, fs, swash, buf, width, height, x as i32, ty as i32, clip, ink);
    w
}

/// Lines to draw by their looks: where each stands (`ranges`), and between which two edges and up to where the ground is cleared (`across`).
pub(crate) struct Sheet<'a> {
    pub looks: &'a [Look],
    pub specs: &'a [ColSpec],
    pub ranges: &'a [Option<(f32, f32)>],
    pub across: [f32; 3],
    pub ground: u32,
    /// The choice that begins above the first lines of a scrolled card, and the line at which its further ones begin (`cardscroll.rs`).
    pub above: Option<(usize, Look)>,
}

/// The box a choice stands in with all its lines: any place in it chooses it, so all of it looks like one thing (the owner's words of 2026-12-25: the dot had to be hit).
#[derive(Clone, Copy)]
struct ChoiceBox {
    rect: [f32; 4],
    on: bool,
    best: bool,
    over: bool,
}

impl ChoiceBox {
    /// The part of the box that lies behind the line between `y0` and `y1`; boxes leave a gap between them.
    fn paint(&self, buf: &mut [u32], (width, height): (usize, usize), (y0, y1): (f32, f32), air: f32) {
        let (top, end) = (y0.max(self.rect[1] + 2.0 * air), y1.min(self.rect[3] - air));
        let ground = match (self.on, self.best, self.over) {
            (true, _, _) => LIT,
            (_, true, true) => BEST_OVER,
            (_, true, false) => BEST,
            (_, false, true) => OVER,
            _ => FILL,
        };
        controls::fill(buf, width, height, [self.rect[0], top, self.rect[2], end], ground);
        if self.best || self.on {
            controls::fill(buf, width, height, [self.rect[0], top, self.rect[0] + 4.0 * air, end], if self.best { OK } else { RING });
        }
    }
}

/// The boxes of the choices of a sheet, one for each line that belongs to one (a choice and the lines `More` after it share theirs).
fn choice_boxes(looks: &[Look], ranges: &[Option<(f32, f32)>], above: Option<&(usize, Look)>, mouse: (f32, f32), (x0, x1): (f32, f32)) -> Vec<Option<ChoiceBox>> {
    let mut boxes = vec![None; looks.len()];
    for (i, look) in above.map(|(i, look)| (*i, look)).into_iter().chain(looks.iter().enumerate()) {
        let (Look::Radio { on, tag, .. }, Some((top, mut end))) = (look, ranges.get(i).copied().flatten()) else { continue };
        let more = looks[i + 1..].iter().take_while(|l| matches!(l, Look::More(_))).count();
        for below in ranges[i + 1..=i + more].iter().flatten() {
            end = below.1;
        }
        let rect = [x0, top, x1, end];
        let over = mouse.0 >= x0 && mouse.0 < x1 && mouse.1 >= top && mouse.1 < end;
        boxes[i..=i + more].fill(Some(ChoiceBox { rect, on: *on, best: tag.starts_with("Recommended"), over }));
    }
    boxes
}

impl App {
    /// The board over the text lines of the Dashboard (nothing on any other screen, and nothing when the columns do not fit in the window: then the text shows).
    pub(super) fn board_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        self.ui.toolbar_geom.board.clear();
        if self.dashboard_ref().is_none_or(|d| d.expanded.is_none()) {
            self.ui.links.card_gone();
        }
        let (looks, specs): (Vec<Look>, &[ColSpec]) = if let Some(l) = self.dashboard_looks() {
            (l, &DASHBOARD_COLS)
        } else if let Some(l) = self.words_looks() {
            (l, &WORDS_COLS)
        } else {
            return;
        };
        let ranges: Vec<Option<(f32, f32)>> = (0..looks.len()).map(|i| self.line_range(i)).collect();
        let (x0, mut x1) = (list_w as f32 + 4.0 * s, width as f32 - 4.0 * s);
        if self.dashboard_ref().is_some_and(|d| d.expanded.is_some()) {
            x1 = (x1 - Self::card_bar_room(s)).min(x0 + CARD_CELLS as f32 * self.char_w() * s);
        }
        let sheet = Sheet { looks: &looks, specs, ranges: &ranges, across: [x0, x1, width as f32], ground: BACKGROUND, above: self.card_sheet().and_then(|c| c.above()) };
        self.looks_paint(buf, (width, height), s, sheet);
        self.draw_card_bars(buf, (width, height), (x0, x1 + (super::super::super::scrollbar::BAR * 0.5 * s).round()), &ranges, s);
        if let Some(lines) = self.dashboard_drawn() {
            let rows = drawn_words(&lines, &ranges, x0, self.char_w() * s, s);
            self.decision_drawn(buf, (width, height), &rows);
        }
    }

    /// The looks of a sheet over their lines.
    pub(crate) fn looks_paint(&mut self, buf: &mut [u32], (width, height): (usize, usize), s: f32, sheet: Sheet<'_>) {
        let Sheet { looks, specs, ranges, across: [x0, x1, clear], ground, above } = sheet;
        let cw = self.char_w() * s;
        let cells = ((x1 - x0) / cw).floor().max(0.0) as usize;
        let Some(spans) = columns(cells.saturating_sub(INDENT), specs) else { return };
        let at = self.ed.cursor();
        let note = format!("{}{}{}", &self.ed.text()[..at], self.preedit, &self.ed.text()[at..]); // what the input method composes stands where it will go in
        let (note_at, note_marked) = (at + self.preedit.len(), self.ed.selection_range().filter(|_| self.preedit.is_empty()));
        let mouse = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let card = self.context_asked().is_none(); // (the choices of a card are the asker's words)
        let words_board = specs == WORDS_COLS; // (its rows stand close together)
        let words_terms = if words_board { self.words_highlight_terms() } else { Vec::new() };
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let (label_h, pad, air) = ((controls.font_px + 4.0) * controls.scale, (8.0 * s).round(), s.round().max(1.0));
        let ring = (2.0 * s).round().max(2.0);
        let mut geom: Vec<(&'static str, usize, [f32; 4])> = Vec::new();
        let boxes = choice_boxes(looks, ranges, above.as_ref(), mouse, (x0 + (IN_CARD as f32 - 1.0) * cw, x1));
        for (i, look) in looks.iter().enumerate() {
            let Some((y0, y1)) = ranges[i] else { continue };
            if matches!(look, Look::Plain | Look::Under) {
                continue;
            }
            let line = [x0 - 3.0 * s, y0, clear, y1];
            let (h, ty) = (y1 - y0 - 2.0 * air, y0 + (y1 - y0 - label_h) * 0.5);
            let room = ((y1 - y0) * ROOM).floor();
            let over = |r: &[f32; 4]| mouse.0 >= r[0] && mouse.0 < r[2] && mouse.1 >= r[1] && mouse.1 < r[3];
            match look {
                Look::Plain | Look::Under => {}
                Look::Numbers(view) => {
                    let end = ranges[i..(i + view.lines).min(ranges.len())].iter().flatten().last().map_or(y1, |r| r.1);
                    let mut canvas = numbers_paint::Canvas { buf: &mut *buf, size: (width, height), fs: &mut *fs, swash: &mut *swash, controls: &mut *controls, mouse, s };
                    numbers_paint::paint(&mut canvas, view, [x0, y0, x1, end], (y1 - y0, label_h), &mut geom);
                }
                Look::Reports(view) => {
                    let end = ranges[i..(i + view.lines).min(ranges.len())].iter().flatten().last().map_or(y1, |r| r.1);
                    let mut canvas = reports_paint::Canvas { buf: &mut *buf, size: (width, height), fs: &mut *fs, swash: &mut *swash, controls: &mut *controls, mouse, s };
                    reports_paint::paint(&mut canvas, view, [x0, y0, x1, end], (y1 - y0, label_h), &mut geom);
                }
                Look::Dim(words) => {
                    controls::fill(buf, width, height, line, ground);
                    controls.text(fs, swash, buf, width, height, x0 + INDENT as f32 * cw, ty, x1 as i32, words, Color(DIM));
                }
                Look::Middle(words) => {
                    controls::fill(buf, width, height, line, ground);
                    let x = x0 + ((x1 - x0 - controls.width(fs, words)) * 0.5).floor().max(0.0);
                    controls.text(fs, swash, buf, width, height, x, ty, x1 as i32, words, Color(DIM));
                }
                Look::Tabs(tabs) => {
                    let words: Vec<String> = tabs.iter().map(|t| if t.count > 0 { format!("{}  {}", t.name, t.count) } else { t.name.clone() }).collect();
                    let widths: Vec<f32> = words.iter().map(|w| controls.width(fs, w)).collect();
                    let (bottom, ty) = if words_board { (y1 - air, ty) } else { (y1 + room, ty + room * 0.5) }; // (the title is right above, so all the room is below)
                    let cross = [x1 - controls.width(fs, "\u{d7}") - 2.0 * pad, y0 + air, x1, bottom];
                    let Some(boxes) = tab_boxes(x0, if words_board { x1 } else { cross[0] - pad }, &widths, pad, pad) else { continue };
                    controls::fill(buf, width, height, line, ground);
                    if !words_board { // (the word search is closed by its own button, and a press on it is a press on its line: `words_click`)
                        controls::fill(buf, width, height, cross, if over(&cross) { LIT } else { FILL });
                        controls.text(fs, swash, buf, width, height, cross[0] + pad, ty, cross[2] as i32, "\u{d7}", Color(INK));
                        controls.target(cross, Action::BoardTab(CLOSE));
                        geom.push(("close", 0, cross));
                    }
                    for ((t, words), (l, r)) in tabs.iter().zip(&words).zip(&boxes) {
                        let rect = [*l, y0 + air, *r, bottom];
                        if t.focused {
                            controls::fill(buf, width, height, [rect[0] - ring, rect[1] - ring, rect[2] + ring, rect[3] + ring], RING);
                        }
                        controls::fill(buf, width, height, rect, if t.active { LIT } else if over(&rect) { LIT } else { FILL });
                        if t.active {
                            controls::fill(buf, width, height, [rect[0], rect[3] - 2.0 * air, rect[2], rect[3]], RING);
                        }
                        controls.text(fs, swash, buf, width, height, rect[0] + pad, ty, rect[2] as i32, words, Color(INK));
                        if !words_board {
                            controls.target(rect, Action::BoardTab(t.at));
                        }
                        geom.push(("tab", t.at, rect));
                    }
                }
                Look::SubTabs(tabs) => {
                    let words: Vec<String> = tabs.iter().map(|t| if t.count > 0 { format!("{}  {}", t.name, t.count) } else { t.name.clone() }).collect();
                    let widths: Vec<f32> = words.iter().map(|w| controls.width(fs, w)).collect();
                    let Some(boxes) = tab_boxes(x0, x1, &widths, pad, pad * 0.75) else { continue };
                    controls::fill(buf, width, height, line, ground);
                    for ((t, words), (l, r)) in tabs.iter().zip(&words).zip(&boxes) {
                        let rect = [*l, y0 + air, *r, y1 - air];
                        if t.focused {
                            controls::fill(buf, width, height, [rect[0] - ring, rect[1] - ring, rect[2] + ring, rect[3] + ring], RING);
                        }
                        controls::fill(buf, width, height, rect, if t.active || over(&rect) { LIT } else { FILL });
                        if t.active {
                            controls::fill(buf, width, height, [rect[0], rect[3] - 2.0 * air, rect[2], rect[3]], RING);
                        }
                        controls.text(fs, swash, buf, width, height, rect[0] + pad, ty, rect[2] as i32, words, Color(INK));
                        controls.target(rect, Action::BoardTab(t.at));
                        geom.push(("subtab", t.at, rect));
                    }
                }
                Look::Row { mark, cells: words, tail, focused } => {
                    let room = if *mark == Mark::Neutral { -air } else { room };
                    let band = [x0, y0 - room, x1, y1 + room];
                    controls::fill(buf, width, height, line, ground);
                    if *focused {
                        controls::fill(buf, width, height, [band[0] - ring, band[1] - ring, band[2] + ring, band[3] + ring], RING);
                    }
                    controls::fill(buf, width, height, band, if over(&band) { LIT } else { FILL });
                    if *mark != Mark::Neutral {
                        controls.target(band, Action::OverChat(i));
                    } else {
                        controls.text(fs, swash, buf, width, height, x0 + pad * 0.5, ty, (x0 + INDENT as f32 * cw) as i32, ">", Color(DIM));
                    }
                    for (k, (word, span)) in words.iter().zip(&spans).enumerate() {
                        let mut x = x0 + (INDENT + span.0) as f32 * cw;
                        let end = x0 + (INDENT + span.1) as f32 * cw;
                        // what a hit is stands after its title and is always seen: the title gives it the room, down to its own first cells
                        let what = words_board && k == 1 && !tail.is_empty();
                        let clip = if what { (end - controls.width(fs, tail) - 2.0 * cw).max(x + 8.0 * cw) } else { end } as i32;
                        if k == 0 {
                            let r = h * 0.22;
                            disc(buf, width, height, (x + r, y0 + (y1 - y0) * 0.5), r, mark_colour(*mark));
                            x += 2.0 * r + pad * 0.5;
                        }
                        let own = (k < 3 && !(words_board && k == 2)).then(lico_gui_primitives::lang::as_is); // a title and a name
                        let word = if words_board { word.clone() } else { one_row(word, span.1 - span.0 + usize::from(k == 0)) };
                        let w = if words_board && k == 1 && !words_terms.is_empty() {
                            paint_highlighted_text(controls, fs, swash, buf, (width, height), (x, y0, y1, ty, clip, air), &word, Color(INK), &words_terms)
                        } else {
                            controls.text(fs, swash, buf, width, height, x, ty, clip, &word, Color(if k == 1 { INK } else { DIM }))
                        };
                        drop(own);
                        if what {
                            let x = (x + w).min(clip as f32) + 2.0 * cw;
                            let said = if x + controls.width(fs, tail) <= end + 1.0 { tail.clone() } else { one_row(&lico_gui_primitives::lang::say(tail), ((end - x) / cw) as usize) };
                            controls.text(fs, swash, buf, width, height, x, ty, end as i32, &said, Color(DIM));
                            continue;
                        }
                        let left = ((clip as f32 - x - w) / cw) as usize;
                        if k == 1 && !tail.is_empty() && left > 14 {
                            controls.text(fs, swash, buf, width, height, x + w + 2.0 * cw, ty, clip, &one_row(&lico_gui_primitives::lang::say(tail), left - 2), Color(DIM));
                        }
                    }
                }
                Look::Radio { on, label, tag, focused } => {
                    let x = x0 + IN_CARD as f32 * cw;
                    let (lx, r) = choice_words(x0, (y0, y1), cw, s);
                    controls::fill(buf, width, height, line, ground);
                    let best = boxes[i].is_some_and(|b| b.best);
                    if let Some(b) = &boxes[i] {
                        b.paint(buf, (width, height), (y0, y1), air);
                    }
                    let (cx, cy) = (x + r, y0 + (y1 - y0) * 0.5);
                    if *focused {
                        disc(buf, width, height, (cx, cy), r + ring, RING);
                    }
                    disc(buf, width, height, (cx, cy), r, if *on { OK } else { DIM });
                    disc(buf, width, height, (cx, cy), r - air.max(1.5), if *on { FILL } else { FIELD });
                    if *on {
                        disc(buf, width, height, (cx, cy), r * 0.5, OK);
                    }
                    let own = (card && !label.starts_with("Other (")).then(lico_gui_primitives::lang::as_is);
                    let w = controls.text(fs, swash, buf, width, height, lx, ty, x1 as i32, label, Color(INK));
                    drop(own);
                    if !tag.is_empty() {
                        let tx = lx + w + pad;
                        let tw = controls.width(fs, tag);
                        let chip = [tx, y0 + air * 2.0, (tx + tw + pad).min(x1), y1 - air * 2.0];
                        controls::fill(buf, width, height, chip, if best { OK } else { FILL });
                        controls.text(fs, swash, buf, width, height, tx + pad * 0.5, ty, chip[2] as i32, tag, Color(if best { TAG_INK } else { DIM }));
                    }
                }
                Look::More(words) => {
                    controls::fill(buf, width, height, line, ground);
                    if let Some(b) = &boxes[i] {
                        b.paint(buf, (width, height), (y0, y1), air);
                    }
                    let said = words.trim_start();
                    let mut x = x0 + (words.len() - said.len()) as f32 * cw;
                    let mark = [("+ ", OK), ("\u{2212} ", AGAINST)].into_iter().find_map(|(mark, ink)| said.strip_prefix(mark).map(|rest| (mark, ink, rest)));
                    if let Some((mark, ink, _)) = mark {
                        controls.text(fs, swash, buf, width, height, x, ty, x1 as i32, mark, Color(ink));
                        x += 2.0 * cw;
                    }
                    let _own = card.then(lico_gui_primitives::lang::as_is);
                    controls.text(fs, swash, buf, width, height, x, ty, x1 as i32, mark.map_or(said, |m| m.2), Color(INK));
                }
                Look::Check { on, label, focused } => {
                    let x = x0 + IN_CARD as f32 * cw;
                    let rect = [x, y0 + air, x + h, y1 - air];
                    controls::fill(buf, width, height, line, ground);
                    if *focused {
                        controls::fill(buf, width, height, [rect[0] - ring, rect[1] - ring, rect[2] + ring, rect[3] + ring], RING);
                    }
                    controls::fill(buf, width, height, rect, EDGE);
                    controls::fill(buf, width, height, [rect[0] + air, rect[1] + air, rect[2] - air, rect[3] - air], if *on { FILL } else { FIELD });
                    if *on {
                        icons::draw(buf, width, height, Icon::Check, rect, OK, FILL);
                    }
                    controls.text(fs, swash, buf, width, height, rect[2] + pad, ty, x1 as i32, label, Color(INK));
                }
                Look::Button { label, focused } | Look::Pager { label, focused } => {
                    let x = x0 + if matches!(look, Look::Button { .. }) { IN_CARD } else { INDENT } as f32 * cw;
                    let w = controls.width(fs, label) + 2.0 * pad;
                    let (above, below) = if words_board { (-air, -air) } else if i == 0 { (-air, room) } else { (room, room) }; // (the title is right above the first line)
                    let (rect, ty) = ([x, y0 - above, (x + w).min(x1), y1 + below], ty + (below - above) * 0.5);
                    if !words_board {
                        controls.target(rect, Action::OverChat(i));
                    }
                    controls::fill(buf, width, height, line, ground);
                    if *focused {
                        controls::fill(buf, width, height, [rect[0] - ring, rect[1] - ring, rect[2] + ring, rect[3] + ring], RING);
                    }
                    controls::fill(buf, width, height, rect, if over(&rect) || *focused { RING } else { LIT });
                    controls.text(fs, swash, buf, width, height, rect[0] + pad, ty, rect[2] as i32, label, Color(INK));
                }
                Look::Said(words) => {
                    controls::fill(buf, width, height, line, ground);
                    let x = x0 + (INDENT + spans.get(1).map_or(0, |s| s.0)) as f32 * cw;
                    let _own = lico_gui_primitives::lang::as_is();
                    if words_board && !words_terms.is_empty() {
                        paint_highlighted_text(controls, fs, swash, buf, (width, height), (x, y0, y1, ty, x1 as i32, air), words, Color(DIM), &words_terms);
                    } else {
                        controls.text(fs, swash, buf, width, height, x, ty, x1 as i32, words, Color(DIM));
                    }
                }
                Look::Note => {
                    let x = x0 + IN_CARD as f32 * cw;
                    let rect = [x, y0 - room, x1.min(x + 90.0 * cw), y1 + room];
                    controls::fill(buf, width, height, line, ground);
                    controls::fill(buf, width, height, rect, EDGE);
                    controls::fill(buf, width, height, [rect[0] + air, rect[1] + air, rect[2] - air, rect[3] - air], FIELD);
                    let shown = note_shown(&note, note_at, note_marked, ((rect[2] - rect[0] - 2.0 * pad) / cw) as usize);
                    let _own = (!note.is_empty()).then(lico_gui_primitives::lang::as_is);
                    let mut to = |bytes: usize| rect[0] + pad + if bytes == 0 { 0.0 } else { controls.width(fs, &shown.text[..bytes]) };
                    let (caret, marked) = (to(shown.caret), shown.marked.map(|(a, b)| (to(a), to(b))));
                    if let Some((a, b)) = marked {
                        controls::fill(buf, width, height, [a, y0 + air, b, y1 - air], FILL);
                    }
                    controls.text(fs, swash, buf, width, height, rect[0] + pad, ty, (rect[2] - air) as i32, &shown.text, Color(INK));
                    if note.is_empty() {
                        controls.text(fs, swash, buf, width, height, rect[0] + 1.5 * pad, ty, (rect[2] - air) as i32, "Note (optional)", Color(DIM));
                    }
                    controls::fill(buf, width, height, [caret, y0 + air, caret + 2.0 * air, y1 - air], RING);
                }
            }
        }
        self.ui.toolbar_geom.board = geom;
    }
}

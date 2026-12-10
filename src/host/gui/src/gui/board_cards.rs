//! `M27-P04c-S1`: the board drawn over its text lines. The Dashboard stays a list of text lines (the text is the model for the keys, the dump and the tests); `Look` (in `board_ui.rs`) says how each
//! line is drawn, and this paints it as the sign-in screen and the model cards are painted (`login_cards.rs`, `choices_cards.rs`): a veil of the window's own ground over the line, then the tabs as
//! boxes, the columns of a row, round choices, a tick box, buttons and the box of the note, each on the line it stands for, so a click on a picture is a click on its line. When the window is too small
//! for the columns nothing is painted over the text and the lines show as they are.

use cosmic_text::{Color, SwashCache};

use super::super::super::board_ui::{columns, tab_boxes, ColSpec, Look, Mark, DASHBOARD_COLS, WORDS_COLS};
use super::super::super::controls::{self, Action};
use super::super::super::{App, BACKGROUND};
use super::icons::{self, Icon};
use super::login_cards::{DIM, OK};
use super::picker::{FILL, GREY_INK, INK, LIT, RING};

const FIELD: u32 = 0xFF13_1922;
const EDGE: u32 = 0xFF3A_4658;
const OPEN: u32 = 0xFFE8_C468;
const RECORDED: u32 = 0xFF8E_C8F0;
/// The cells the rows of the board are indented by: the arrow of the accordion stands there.
const INDENT: usize = 2;
/// The cells the choices, the tick box and the buttons of an open card are indented by.
const IN_CARD: usize = 6;

/// A filled disc (the round choice and the dot of a state); pixels outside the buffer are left alone.
fn disc(buf: &mut [u32], width: usize, height: usize, (cx, cy): (f32, f32), r: f32, color: u32) {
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

fn mark_colour(mark: Mark) -> u32 {
    match mark {
        Mark::Open => OPEN,
        Mark::Recorded => RECORDED,
        Mark::Decided => OK,
        Mark::Withdrawn => GREY_INK,
        Mark::Neutral => RECORDED,
    }
}

impl App {
    /// The board over the text lines of the Dashboard (nothing on any other screen, and nothing when the columns do not fit in the window: then the text shows).
    pub(super) fn board_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        self.ui.toolbar_geom.board.clear();
        let (looks, specs): (Vec<Look>, &[ColSpec]) = if let Some(l) = self.dashboard_looks() {
            (l, &DASHBOARD_COLS)
        } else if let Some(l) = self.words_looks() {
            (l, &WORDS_COLS)
        } else {
            return;
        };
        let (x0, x1, cw) = (list_w as f32 + 4.0 * s, width as f32 - 4.0 * s, self.char_w() * s);
        let cells = ((x1 - x0) / cw).floor().max(0.0) as usize;
        let Some(spans) = columns(cells.saturating_sub(INDENT), specs) else { return };
        let ranges: Vec<Option<(f32, f32)>> = (0..looks.len()).map(|i| self.line_range(i)).collect();
        let note = self.ed.text().to_string();
        let mouse = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let (label_h, pad, air) = ((controls.font_px + 4.0) * controls.scale, (8.0 * s).round(), s.round().max(1.0));
        let ring = (2.0 * s).round().max(2.0);
        let mut geom: Vec<(&'static str, usize, [f32; 4])> = Vec::new();
        for (i, look) in looks.iter().enumerate() {
            let Some((y0, y1)) = ranges[i] else { continue };
            if matches!(look, Look::Plain | Look::Counts) {
                continue;
            }
            let line = [x0 - 3.0 * s, y0, width as f32, y1];
            let (h, ty) = (y1 - y0 - 2.0 * air, y0 + (y1 - y0 - label_h) * 0.5);
            let over = |r: &[f32; 4]| mouse.0 >= r[0] && mouse.0 < r[2] && mouse.1 >= r[1] && mouse.1 < r[3];
            match look {
                Look::Plain | Look::Counts => {}
                Look::Tabs(tabs) => {
                    let widths: Vec<f32> = tabs.iter().map(|t| controls.width(fs, &format!("{}  {}", t.name, t.count))).collect();
                    let Some(boxes) = tab_boxes(x0, x1, &widths, pad, pad) else { continue };
                    controls::fill(buf, width, height, line, BACKGROUND);
                    for (k, (t, (l, r))) in tabs.iter().zip(&boxes).enumerate() {
                        let rect = [*l, y0 + air, *r, y1 - air];
                        if t.focused {
                            controls::fill(buf, width, height, [rect[0] - ring, rect[1] - ring, rect[2] + ring, rect[3] + ring], RING);
                        }
                        controls::fill(buf, width, height, rect, if t.active { LIT } else if over(&rect) { LIT } else { FILL });
                        if t.active {
                            controls::fill(buf, width, height, [rect[0], rect[3] - 2.0 * air, rect[2], rect[3]], RING);
                        }
                        controls.text(fs, swash, buf, width, height, rect[0] + pad, ty, rect[2] as i32, &format!("{}  {}", t.name, t.count), Color(INK));
                        controls.target(rect, Action::BoardTab(k));
                        geom.push(("tab", k, rect));
                    }
                }
                Look::Head(words) => {
                    controls::fill(buf, width, height, line, BACKGROUND);
                    for (word, span) in words.iter().zip(&spans) {
                        let x = x0 + (INDENT + span.0) as f32 * cw;
                        controls.text(fs, swash, buf, width, height, x, ty, (x0 + (INDENT + span.1) as f32 * cw) as i32, word, Color(DIM));
                    }
                }
                Look::Row { mark, cells: words, open, focused } => {
                    let band = [x0, y0 + air, x1, y1 - air];
                    controls::fill(buf, width, height, line, BACKGROUND);
                    if *focused {
                        controls::fill(buf, width, height, [band[0] - ring, band[1] - ring, band[2] + ring, band[3] + ring], RING);
                    }
                    controls::fill(buf, width, height, band, if *open || over(&band) { LIT } else { FILL });
                    controls.text(fs, swash, buf, width, height, x0 + pad * 0.5, ty, (x0 + INDENT as f32 * cw) as i32, if *open { "v" } else { ">" }, Color(DIM));
                    for (k, (word, span)) in words.iter().zip(&spans).enumerate() {
                        let mut x = x0 + (INDENT + span.0) as f32 * cw;
                        let clip = (x0 + (INDENT + span.1) as f32 * cw) as i32;
                        if k == 0 {
                            let r = h * 0.22;
                            disc(buf, width, height, (x + r, y0 + (y1 - y0) * 0.5), r, mark_colour(*mark));
                            x += 2.0 * r + pad * 0.5;
                        }
                        controls.text(fs, swash, buf, width, height, x, ty, clip, word, Color(if k == 0 { DIM } else { INK }));
                    }
                }
                Look::Radio { on, label, tag, focused } => {
                    let x = x0 + IN_CARD as f32 * cw;
                    let r = h * 0.36;
                    controls::fill(buf, width, height, line, BACKGROUND);
                    let (cx, cy) = (x + r, y0 + (y1 - y0) * 0.5);
                    if *focused {
                        disc(buf, width, height, (cx, cy), r + ring, RING);
                    }
                    disc(buf, width, height, (cx, cy), r, if *on { OK } else { DIM });
                    disc(buf, width, height, (cx, cy), r - air.max(1.5), if *on { FILL } else { FIELD });
                    if *on {
                        disc(buf, width, height, (cx, cy), r * 0.5, OK);
                    }
                    let lx = x + 2.0 * r + pad;
                    let w = controls.text(fs, swash, buf, width, height, lx, ty, x1 as i32, label, Color(INK));
                    if !tag.is_empty() {
                        let tx = lx + w + pad;
                        let tw = controls.width(fs, tag);
                        let chip = [tx, y0 + air * 2.0, (tx + tw + pad).min(x1), y1 - air * 2.0];
                        controls::fill(buf, width, height, chip, FILL);
                        controls.text(fs, swash, buf, width, height, tx + pad * 0.5, ty, chip[2] as i32, tag, Color(DIM));
                    }
                }
                Look::Check { on, label, focused } => {
                    let x = x0 + IN_CARD as f32 * cw;
                    let rect = [x, y0 + air, x + h, y1 - air];
                    controls::fill(buf, width, height, line, BACKGROUND);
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
                    let rect = [x, y0 + air, (x + w).min(x1), y1 - air];
                    controls::fill(buf, width, height, line, BACKGROUND);
                    if *focused {
                        controls::fill(buf, width, height, [rect[0] - ring, rect[1] - ring, rect[2] + ring, rect[3] + ring], RING);
                    }
                    controls::fill(buf, width, height, rect, if over(&rect) || *focused { RING } else { LIT });
                    controls.text(fs, swash, buf, width, height, rect[0] + pad, ty, rect[2] as i32, label, Color(INK));
                }
                Look::Said(words) => {
                    controls::fill(buf, width, height, line, BACKGROUND);
                    let x = x0 + (INDENT + spans.get(1).map_or(0, |s| s.0)) as f32 * cw;
                    controls.text(fs, swash, buf, width, height, x, ty, x1 as i32, words, Color(DIM));
                }
                Look::Note => {
                    let x = x0 + IN_CARD as f32 * cw;
                    let rect = [x, y0 + air, x1.min(x + 90.0 * cw), y1 - air];
                    controls::fill(buf, width, height, line, BACKGROUND);
                    controls::fill(buf, width, height, rect, EDGE);
                    controls::fill(buf, width, height, [rect[0] + air, rect[1] + air, rect[2] - air, rect[3] - air], FIELD);
                    let tail: String = note.chars().rev().take(((rect[2] - rect[0]) / cw) as usize).collect::<Vec<_>>().into_iter().rev().collect();
                    let (words, ink) = if note.is_empty() { ("Note (optional): write it on the line below", DIM) } else { (tail.as_str(), INK) };
                    controls.text(fs, swash, buf, width, height, rect[0] + pad, ty, (rect[2] - air) as i32, words, Color(ink));
                }
            }
        }
        self.ui.toolbar_geom.board = geom;
    }
}

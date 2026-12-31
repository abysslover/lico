//! A file in the files window drawn over its text lines (`M33`), as the list is (`files_paint.rs`): the buttons over it, how far down it is, and the rows of a Markdown page with their letters, grounds,
//! lines and links. The text lines stay the model for the keys, the selection, the dump and the tests; a file that is no page keeps them as they are.

use cosmic_text::{Color, SwashCache};
use lico_gui_primitives::icons::{self, Icon};
use lico_markdown::{Ground, Ink};

use super::super::controls::{self, Action, Dress, FileSpot, Rect};
use super::super::scrollbar::{Place, BAR};
use super::super::ui::filelink::plain;
use super::super::{App, BACKGROUND};
use super::files_render::{calc_page_size, HEAD};

const FILL: u32 = 0xFF23_2E3E;
const LIT: u32 = 0xFF2C_4A78;
const SAVE_LIT: u32 = 0xFF2B_5B3E;
const INK: u32 = 0xFFE0_E0E0;
const DIM: u32 = 0xFF9A_A6B4;
const OFF_INK: u32 = 0xFF60_6D7C;
/// The bar beside a quotation.
const BESIDE: u32 = 0xFF4A_5D78;
/// Behind the lines the person selected, as in a conversation.
const CHOSEN: u32 = 0xFF2A_4A7A;
const CODE: u32 = 0xFF1A_222D;
const RULE: u32 = 0xFF35_4356;

fn colour(ink: Ink) -> u32 {
    match ink {
        Ink::Plain => INK,
        Ink::Head(_) => 0xFFF4_F6F8,
        Ink::Code => 0xFFD9_B98C,
        Ink::Link => 0xFF6F_A8E8,
        Ink::Quote => 0xFFA9_B4C0,
        Ink::Mark => 0xFF8F_B4D8,
    }
}

impl App {
    pub(super) fn files_page_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        let Some(bar) = self.line_range(0) else { return };
        let cw = self.char_w() * s;
        let (x0, x1) = (list_w as f32 + 4.0 * s, width as f32 - 8.0 * s);
        let page = calc_page_size(self.ui.panel_rows);
        let (editing, dirty, saving, editable, is_md, written, top, total, file_title) = {
            let Some(pv) = self.files_ref().and_then(|ex| ex.preview.as_ref()) else { return };
            let title = if pv.dirty { format!("{} *", pv.name) } else { pv.name.clone() };
            (pv.editing, pv.dirty, pv.saving, pv.editable(), pv.is_page(), pv.written, pv.top, pv.lines.len(), title)
        };
        let shown = total.saturating_sub(top).min(page);
        let chosen = self.ui.sel.map(|(a, b)| a.min(b)..=a.max(b));
        let row_slots: Vec<(usize, (f32, f32), bool)> = if editing {
            Vec::new()
        } else {
            self.files_ref()
                .and_then(|ex| ex.preview.as_ref()?.shape.as_ref())
                .map(|p| {
                    let end = (top + shown).min(p.rows.len());
                    (top..end)
                        .enumerate()
                        .filter_map(|(k, idx)| Some((idx, self.line_range(HEAD + k)?, chosen.as_ref().is_some_and(|c| c.contains(&(HEAD + k))))))
                        .collect()
                })
                .unwrap_or_default()
        };
        let reach = shown.checked_sub(1).and_then(|last| Some((self.line_range(HEAD)?.0, self.line_range(HEAD + last)?.1)));
        let toggle = (is_md && !editing).then_some(if written { "Show as a page" } else { "Show as written" });
        let edit_label = if editing { Some("Preview") } else if editable { Some("Edit") } else { None };
        let save_label = if editing || dirty { Some(if saving { "Saving..." } else { "Save" }) } else { None };
        let hover = self.ui.toolbar_geom.file_hover;
        let goes = match hover {
            Some(FileSpot::Link(n)) if !editing => self.files_link_to(n).map(plain),
            _ => None,
        };
        let foot = self.line_range(HEAD + shown + 1);
        let edit_body = editing.then(|| self.files_edit_body_bounds(list_w, width)).flatten();
        let mut spots: Vec<(FileSpot, Rect)> = Vec::new();
        {
            let Some(fs) = self.font_system.as_mut() else { return };
            let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
            let controls = &mut self.ui.controls;
            let label_h = (controls.font_px + 4.0) * controls.scale;
            let (pad, air) = ((8.0 * s).round(), s.round().max(1.0));
            let line_h = bar.1 - bar.0;
            let veil = |buf: &mut [u32], y: (f32, f32)| controls::fill(buf, width, height, [list_w as f32 + 1.0, y.0, width as f32, y.1], BACKGROUND);

            // the buttons over the file
            veil(buf, bar);
            let picture = (line_h * 1.3).round();
            let mut x = x0;
            let btns = [
                (FileSpot::Back, Some(Icon::Back), Some("Back"), true),
                (FileSpot::Shape, None, toggle, true),
                (FileSpot::Edit, None, edit_label, editable || editing),
                (FileSpot::Save, None, save_label, dirty && !saving),
            ];
            for (spot, icon, label, active) in btns {
                let Some(label) = label else { continue };
                let lead = if icon.is_some() { picture } else { pad };
                let r = [x, bar.0, x + lead + controls.width(fs, label) + pad, bar.1 - 2.0 * air];
                let fill = if spot == FileSpot::Save && active {
                    if hover == Some(spot) { LIT } else { SAVE_LIT }
                } else if hover == Some(spot) && active {
                    LIT
                } else {
                    FILL
                };
                let ink = if active { INK } else { OFF_INK };
                controls::fill(buf, width, height, r, fill);
                if let Some(icon) = icon {
                    icons::draw(buf, width, height, icon, [x, r[1], x + picture, r[3]], ink, fill);
                }
                controls.text(fs, swash, buf, width, height, x + lead, r[1] + (r[3] - r[1] - label_h) * 0.5, r[2] as i32, label, Color(ink));
                spots.push((spot, r));
                x = r[2] + pad;
            }
            if dirty || editing {
                let ty = bar.0 + (bar.1 - 2.0 * air - bar.0 - label_h) * 0.5;
                controls.text(fs, swash, buf, width, height, x + pad, ty, x1 as i32, &file_title, Color(if dirty { INK } else { DIM }));
            }

            if !editing {
                // Borrow `&shape.rows[idx]` directly via disjoint fields (zero Row/Piece/String cloning per frame)
                let shape = self.ui.panel.as_ref().filter(|p| p.step == super::Step::Files).and_then(|p| p.files.as_ref()?.preview.as_ref()?.shape.as_ref());
                if let Some(shape) = shape {
                    for &(idx, y, is_chosen) in &row_slots {
                        let row = &shape.rows[idx];
                        veil(buf, y);
                        let across = |from: usize, to: usize| [x0 + from as f32 * cw, y.0, (x0 + to as f32 * cw).min(x1), y.1];
                        if is_chosen {
                            controls::fill(buf, width, height, [list_w as f32 + 1.0, y.0, width as f32, y.1], CHOSEN);
                        } else if row.ground != Ground::Bare {
                            controls::fill(buf, width, height, across(row.from, row.to), if row.ground == Ground::Code { CODE } else { FILL });
                        }
                        for bar in &row.bars {
                            let bx = x0 + (*bar as f32 + 0.3) * cw;
                            controls::fill(buf, width, height, [bx, y.0, bx + 3.0 * air, y.1], BESIDE);
                        }
                        if row.under {
                            let r = across(row.from, row.to);
                            let at = if row.pieces.is_empty() && row.ground == Ground::Bare { ((y.0 + y.1) * 0.5).round() } else { y.1 - air };
                            controls::fill(buf, width, height, [r[0], at, r[2], at + air], RULE);
                        }
                        let unit = cw * row.large as f32 / 100.0;
                        let tall = label_h * row.large as f32 / 100.0;
                        let ty = y.0 + (y.1 - y.0 - tall) * 0.5;
                        // words that touch in the text touch on the screen; single-pass draw_dressed avoids double lookup
                        let (mut pen, mut cell) = (x0, 0);
                        for p in &row.pieces {
                            let px = if cell > 0 && p.at == cell { pen } else { x0 + p.at as f32 * unit };
                            let dress = Dress { bold: p.style.bold, italic: p.style.italic, large: row.large };
                            let ink = colour(p.style.ink);
                            if p.style.ink == Ink::Code && row.ground == Ground::Bare && !is_chosen {
                                let pw = controls.dressed_width(fs, &p.text, dress);
                                let rx = (px + pw).min(x1);
                                controls::fill(buf, width, height, [px - air, y.0 + 2.0 * air, rx + air, y.1 - 2.0 * air], CODE);
                            }
                            let w = controls.draw_dressed(fs, swash, buf, width, height, px, ty, x1 as i32, &p.text, dress, Color(ink));
                            let r = [px, y.0, (px + w).min(x1), y.1];
                            if let Some(n) = p.style.link {
                                let thick = if hover == Some(FileSpot::Link(n)) { 2.0 * air } else { air };
                                controls::fill(buf, width, height, [px, y.1 - 2.0 * air, r[2], y.1 - 2.0 * air + thick], ink);
                                spots.push((FileSpot::Link(n), r));
                            }
                            if p.style.struck {
                                let middle = ((y.0 + y.1) * 0.5).round();
                                controls::fill(buf, width, height, [px, middle, r[2], middle + air], ink);
                            }
                            (pen, cell) = (px + w, p.at + p.text.chars().map(super::files_page::cells).sum::<usize>());
                        }
                    }
                }
                if let (Some(foot), Some(goes)) = (foot, goes) {
                    veil(buf, foot);
                    controls.text(fs, swash, buf, width, height, x0, foot.0 + (foot.1 - foot.0 - label_h) * 0.5, x1 as i32, &goes, Color(DIM));
                }
            }
        }
        if editing {
            if let Some(body) = edit_body {
                self.files_edit_paint(buf, (width, height, list_w), body, s, &mut spots);
            }
        } else if let Some((from, to)) = reach {
            self.ui.files_bar.draw(buf, (width, height), [width as f32 - BAR * s, from, width as f32, to], Place::lines(top, page, total), s);
        }
        for (spot, rect) in &spots {
            self.ui.controls.target(*rect, Action::Files(*spot));
        }
        self.ui.toolbar_geom.files = spots;
    }
}

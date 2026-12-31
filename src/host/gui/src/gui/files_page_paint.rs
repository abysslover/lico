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
const SWITCH_ON: u32 = 0xFF3F_BF9F;
const SWITCH_OFF: u32 = 0xFF3A_4656;
const SWITCH_OFF_LOCKED: u32 = 0xFF28_3240;
const SWITCH_KNOB: u32 = 0xFFEC_F1F8;
const SWITCH_KNOB_LOCKED: u32 = 0xFF60_6D7C;
const SWITCH_HOVER: u32 = 0xFF1F_2C3D;
/// The bar beside a quotation.
const BESIDE: u32 = 0xFF4A_5D78;
/// Behind the lines the person selected, as in a conversation.
const CHOSEN: u32 = 0xFF2A_4A7A;
const CODE: u32 = 0xFF1A_222D;
const RULE: u32 = 0xFF35_4356;

impl App {
    pub(super) fn files_page_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        let Some(bar) = self.line_range(0) else { return };
        let bar1 = self.line_range(1);
        let cw = self.char_w() * s;
        let (x0, x1) = (list_w as f32 + 4.0 * s, width as f32 - 8.0 * s);
        let page = calc_page_size(self.ui.panel_rows);
        let (editing, dirty, saving, editable, is_md, written, top, total, file_title) = {
            let Some(pv) = self.files_ref().and_then(|ex| ex.preview.as_ref()) else { return };
            let title = if pv.dirty { format!("{} *", pv.name) } else { pv.name.clone() };
            (pv.editing, pv.dirty, pv.saving, pv.editable(), pv.is_page(), pv.written, pv.top, pv.lines.len(), title)
        };
        let rich_toolbar = is_md && !written;
        let rich_live = editing && rich_toolbar;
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
        let toggle = is_md.then_some(if written { "Show as a page" } else { "Show as written" });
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

            // Row 0: [< Back] | Edit slide switch | [Save] | [Show as written/page] | <filename>[ *]
            veil(buf, bar);
            let picture = (line_h * 1.3).round();
            let y_top = bar.0;
            let y_bot = bar.1 - 2.0 * air;
            let mut x = x0;

            let back_r = [x, y_top, x + picture + controls.width(fs, "Back") + pad, y_bot];
            let back_fill = if hover == Some(FileSpot::Back) { LIT } else { FILL };
            controls::fill(buf, width, height, back_r, back_fill);
            icons::draw(buf, width, height, Icon::Back, [x, y_top, x + picture, y_bot], INK, back_fill);
            controls.text(fs, swash, buf, width, height, x + picture, y_top + (y_bot - y_top - label_h) * 0.5, back_r[2] as i32, "Back", Color(INK));
            spots.push((FileSpot::Back, back_r));
            x = back_r[2] + pad;

            // Edit pill slide switch (shared controls::switch_place / controls::draw_switch)
            let can_edit = editable || editing;
            let sw_label = "Edit";
            let sw_label_w = controls.width(fs, sw_label);
            let sw_gap = (6.0 * s).round();
            let sw_track_w = 26.0 * s;
            let sw_r = [x, y_top, x + pad + sw_label_w + sw_gap + sw_track_w + pad, y_bot];
            let sw_bg = if !can_edit {
                BACKGROUND
            } else if hover == Some(FileSpot::Edit) {
                SWITCH_HOVER
            } else {
                0xFF16_1F2A
            };
            controls::fill(buf, width, height, sw_r, sw_bg);
            let sw_ink = if !can_edit { OFF_INK } else if editing || hover == Some(FileSpot::Edit) { INK } else { DIM };
            controls.text(fs, swash, buf, width, height, x + pad, y_top + (y_bot - y_top - label_h) * 0.5, sw_r[2] as i32, sw_label, Color(sw_ink));
            let place = controls::switch_place(sw_r[2] - pad, y_top, y_bot, s, editing);
            let (track_col, knob_col) = if !can_edit {
                (SWITCH_OFF_LOCKED, SWITCH_KNOB_LOCKED)
            } else if editing {
                (SWITCH_ON, SWITCH_KNOB)
            } else {
                (SWITCH_OFF, SWITCH_KNOB)
            };
            controls::draw_switch(buf, width, height, place, track_col, knob_col);
            let mut edit_spot: Option<(FileSpot, Rect)> = None;
            if can_edit {
                edit_spot = Some((FileSpot::Edit, sw_r));
            }
            x = sw_r[2] + pad;

            let mut save_spot: Option<(FileSpot, Rect)> = None;
            for (spot, label, active) in [
                (FileSpot::Save, save_label, dirty && !saving),
                (FileSpot::Shape, toggle, true),
            ] {
                let Some(label) = label else { continue };
                let r = [x, y_top, x + pad + controls.width(fs, label) + pad, y_bot];
                let fill = if spot == FileSpot::Save && active {
                    if hover == Some(spot) { LIT } else { SAVE_LIT }
                } else if hover == Some(spot) && active {
                    LIT
                } else {
                    FILL
                };
                let ink = if active { INK } else { OFF_INK };
                controls::fill(buf, width, height, r, fill);
                controls.text(fs, swash, buf, width, height, x + pad, y_top + (y_bot - y_top - label_h) * 0.5, r[2] as i32, label, Color(ink));
                if spot == FileSpot::Save {
                    save_spot = Some((spot, r));
                } else {
                    spots.push((spot, r));
                }
                x = r[2] + pad;
            }
            if let Some(s) = edit_spot {
                spots.push(s);
            }
            if let Some(s) = save_spot {
                spots.push(s);
            }
            if dirty || editing {
                let ty = y_top + (y_bot - y_top - label_h) * 0.5;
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
                            let ink = super::files_rich::md_ink_color(p.style.ink);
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
        // Row 1: dedicated .md formatting toolbar (muted visual-only when Edit OFF; active spots when ON)
        if let (true, Some(bar1)) = (rich_toolbar, bar1) {
            self.files_rich_toolbar_paint(buf, (width, height, list_w), bar1, s, editing, hover, &mut spots);
        }
        if editing {
            if let Some(body) = edit_body {
                if rich_live {
                    self.files_rich_paint(buf, (width, height, list_w), body, s, &mut spots);
                } else {
                    self.files_edit_paint(buf, (width, height, list_w), body, s, &mut spots);
                }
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

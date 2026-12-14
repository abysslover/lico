//! The chips and cards of the new-session wizard's second and third step (`M22-P07`), painted over the lines of the rows that have choices: the account, the model, the effort, the permission
//! and the worktree as chips in one row, the recent folders, the servers, the sign-in, Back, Next and Start as cards. A veil of the window's own ground covers the row's text (the text stays
//! the model: the keys, the dump and the one-page form read it), then each box is a target of its own (`Action::WizardChoose`). What the boxes are and which is chosen is the wizard's
//! (`newsession_wizard.rs`, `wizard_cards`); nothing here reads the host.

use cosmic_text::{Color, SwashCache};

use super::super::super::controls::{self, Action};
use super::super::super::panel::files_ui::HOST_POPUP_MAX_VIS;
use super::super::super::{App, BACKGROUND};
use super::icons::{self, Icon};
use super::picker::{FILL, GREY_FILL, GREY_INK, INK, LIT, RING};

const DIM: u32 = 0xFF8A_94A0;

/// The icon a box names.
fn icon_of(name: &str) -> Option<Icon> {
    Some(match name {
        "claude" => Icon::Claude,
        "codex" => Icon::Codex,
        "local" => Icon::Local,
        "plus" => Icon::Plus,
        "account" => Icon::Account,
        "back" => Icon::Back,
        "forward" => Icon::Forward,
        "reload" => Icon::Reload,
        _ => return None,
    })
}

/// The rectangles of boxes of the given widths on one line (`y0` to `y1`): left-aligned from `x0`, a gap between them, a little air above and below, and none that would end beyond
/// `x_max` (the first that does not fit and every one after it is left out: it can still be chosen with the keys).
pub(super) fn box_rects(widths: &[f32], (x0, x_max): (f32, f32), (y0, y1): (f32, f32), s: f32) -> Vec<[f32; 4]> {
    let (gap, air) = ((8.0 * s).round(), s.round().max(1.0));
    let mut x = x0;
    let mut out = Vec::new();
    for w in widths {
        if x + w > x_max {
            break;
        }
        out.push([x, y0 + air, x + w, y1 - air]);
        x += w + gap;
    }
    out
}

/// Computes visible `(item_index, rect)` chips inside `(x0, x_max)`, always keeping `chosen` in view when the row overflows.
pub(super) fn chip_window(widths: &[f32], chosen: Option<usize>, (x0, x_max): (f32, f32), (y0, y1): (f32, f32), s: f32) -> Vec<(usize, [f32; 4])> {
    if widths.is_empty() || x_max <= x0 {
        return Vec::new();
    }
    let all = box_rects(widths, (x0, x_max), (y0, y1), s);
    if all.len() == widths.len() {
        return all.into_iter().enumerate().collect();
    }
    let (gap, air) = ((8.0 * s).round(), s.round().max(1.0));
    let focus = chosen.unwrap_or(0).min(widths.len() - 1);
    let avail = (x_max - x0).max(0.0);
    let mut used = widths[focus];
    let (mut start, mut end) = (focus, focus);
    loop {
        let mut grew = false;
        if end + 1 < widths.len() && used + gap + widths[end + 1] <= avail {
            end += 1;
            used += gap + widths[end];
            grew = true;
        }
        if start > 0 && used + gap + widths[start - 1] <= avail {
            start -= 1;
            used += gap + widths[start];
            grew = true;
        }
        if !grew {
            break;
        }
    }
    let mut x = x0;
    let mut out = Vec::with_capacity(end - start + 1);
    for (idx, w) in widths.iter().enumerate().take(end + 1).skip(start) {
        let right = (x + *w).min(x_max);
        out.push((idx, [x, y0 + air, right, y1 - air]));
        x = right + gap;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn paint_ctrl_chip(
    controls: &mut controls::Controls,
    fs: &mut cosmic_text::FontSystem,
    swash: &mut SwashCache,
    buf: &mut [u32],
    width: usize,
    height: usize,
    r: [f32; 4],
    label: &str,
    fill: u32,
    ink: u32,
    pad: f32,
    label_h: f32,
    action: Action,
) {
    controls::fill(buf, width, height, r, fill);
    let ty = r[1] + ((r[3] - r[1]) - label_h) * 0.5;
    controls.text(fs, swash, buf, width, height, r[0] + pad, ty, r[2] as i32, label, Color(ink));
    controls.target(r, action);
}

impl App {
    /// The boxes of the wizard's rows, over the text of the lines they cover. The rectangles are kept for the dump and for the targets.
    pub(super) fn cards_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        self.ui.toolbar_geom.cards.clear();
        self.ui.toolbar_geom.wizard_host_prev = None;
        self.ui.toolbar_geom.wizard_host_btn = None;
        self.ui.toolbar_geom.wizard_host_next = None;
        self.ui.toolbar_geom.wizard_host_items.clear();
        let cards = self.wizard_cards();
        if cards.is_empty() {
            return;
        }
        let host_popup_open = self.wizard_host_popup_open();
        let (x_text, char_w) = (list_w as f32 + 4.0 * s, self.char_w() * s);
        let x_value = x_text + 13.0 * char_w; // (where the value of a row starts in the text: the mark, a space and the word's eleven columns)
        let lines: Vec<(usize, f32, f32)> = cards.iter().filter_map(|c| self.ui.hit_lines.iter().find(|l| l.2 == c.line).map(|l| (c.line, l.0, l.1))).collect();
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let mut drawn: Vec<(usize, Vec<(usize, [f32; 4])>)> = Vec::new();
        for row in &cards {
            let Some(&(_, y0, y1)) = lines.iter().find(|l| l.0 == row.line) else { continue };
            controls::fill(buf, width, height, [list_w as f32 + 1.0, y0, width as f32, y1], BACKGROUND); // the veil
            let label_h = (controls.font_px + 4.0) * controls.scale;
            if !row.label.is_empty() {
                controls.text(fs, swash, buf, width, height, x_text + 2.0 * char_w, y0 + ((y1 - y0 - label_h) * 0.5).max(0.0), x_value as i32, row.label, Color(DIM));
            }
            let (pad, side, gap, air) = ((10.0 * s).round(), ((y1 - y0) - 6.0 * s).max(8.0), (8.0 * s).round(), s.round().max(1.0));
            let widths: Vec<f32> = row
                .items
                .iter()
                .map(|i| {
                    let icon = if i.icon.and_then(icon_of).is_some() { side + pad * 0.5 } else { 0.0 };
                    let hint = if i.hint.is_empty() { 0.0 } else { controls.width(fs, &i.hint) + 2.0 * char_w };
                    2.0 * pad + icon + controls.width(fs, &i.text) + hint
                })
                .collect();
            let x_end = width as f32 - 4.0 * s;
            let fits_all = !row.chips || box_rects(&widths, (x_value, x_end), (y0, y1), s).len() == widths.len();
            // a click beside the boxes is the row's own: nothing for a row of chips, the card for a card
            controls.target([list_w as f32 + 1.0, y0, width as f32, y1], Action::WizardChoose(row.line, if row.chips { usize::MAX } else { 0 }));
            let visible: Vec<(usize, [f32; 4])> = if fits_all {
                box_rects(&widths, (x_value, x_end), (y0, y1), s).into_iter().enumerate().collect()
            } else {
                let c_pad = (7.0 * s).round();
                let prev_w = 2.0 * c_pad + controls.width(fs, "<");
                let next_w = 2.0 * c_pad + controls.width(fs, ">");
                let prev_r = [x_value, y0 + air, (x_value + prev_w).min(x_end), y1 - air];
                let next_r = [(x_end - next_w).max(x_value), y0 + air, x_end, y1 - air];
                let mut chips_max = (next_r[0] - gap).max(x_value);
                if row.label == "Host" {
                    let all_label = format!("All ({}) v", row.items.len());
                    let all_w = 2.0 * c_pad + controls.width(fs, &all_label);
                    let all_r = [(next_r[0] - gap - all_w).max(prev_r[2] + gap), y0 + air, next_r[0] - gap, y1 - air];
                    let btn_fill = if host_popup_open { LIT } else { FILL };
                    paint_ctrl_chip(controls, fs, swash, buf, width, height, all_r, &all_label, btn_fill, INK, c_pad, label_h, Action::WizardHostPopup);
                    self.ui.toolbar_geom.wizard_host_btn = Some(all_r);
                    self.ui.toolbar_geom.wizard_host_prev = Some(prev_r);
                    self.ui.toolbar_geom.wizard_host_next = Some(next_r);
                    chips_max = (all_r[0] - gap).max(prev_r[2] + gap);
                }
                paint_ctrl_chip(controls, fs, swash, buf, width, height, prev_r, "<", FILL, INK, c_pad, label_h, Action::WizardChipStep(row.line, -1));
                paint_ctrl_chip(controls, fs, swash, buf, width, height, next_r, ">", FILL, INK, c_pad, label_h, Action::WizardChipStep(row.line, 1));
                let chips_x0 = (prev_r[2] + gap).min(chips_max);
                chip_window(&widths, row.items.iter().position(|x| x.chosen), (chips_x0, chips_max), (y0, y1), s)
            };
            for &(i, r) in &visible {
                let item = &row.items[i];
                let (fill, ink) = match (item.enabled, item.chosen) {
                    (false, _) => (GREY_FILL, GREY_INK),
                    (true, true) => (LIT, INK),
                    (true, false) => (FILL, INK),
                };
                if row.focused && (item.chosen || !row.chips) {
                    let b = (2.0 * s).round().max(2.0);
                    controls::fill(buf, width, height, [r[0] - b, r[1] - b, r[2] + b, r[3] + b], RING);
                }
                controls::fill(buf, width, height, r, fill);
                let mut x = r[0] + pad;
                let box_h = r[3] - r[1];
                if let Some(icon) = item.icon.and_then(icon_of) {
                    let q = (box_h - 3.0 * s).max(8.0);
                    let at = [x, r[1] + (box_h - q) * 0.5, x + q, r[1] + (box_h - q) * 0.5 + q];
                    icons::draw(buf, width, height, icon, at, ink, fill);
                    x += q + pad * 0.5;
                }
                let y = r[1] + (box_h - label_h) * 0.5; // (the label is a little taller than the box: its glyphs sit in the middle of it)
                x += controls.text(fs, swash, buf, width, height, x, y, r[2] as i32, &item.text, Color(ink));
                if !item.hint.is_empty() {
                    controls.text(fs, swash, buf, width, height, x + 2.0 * char_w, y, r[2] as i32, &item.hint, Color(if item.enabled { DIM } else { GREY_INK }));
                }
                controls.target(r, Action::WizardChoose(row.line, i));
            }
            drawn.push((row.line, visible));
        }
        self.ui.toolbar_geom.cards = drawn;
    }

    pub(crate) fn draw_wizard_host_popup(&mut self, buf: &mut [u32], width: usize, height: usize) {
        let Some(view) = self.wizard_host_popup_view() else { return };
        let choices = &view.choices;
        if choices.is_empty() {
            return;
        }
        let s = self.ui.scale.max(1.0);
        let lh = self.line_h() * s;
        let anchor = self
            .ui
            .toolbar_geom
            .wizard_host_btn
            .or_else(|| {
                view.host_line
                    .and_then(|line| self.ui.hit_lines.iter().find(|l| l.2 == line))
                    .map(|l| [width as f32 * 0.5, l.0, width as f32 - 8.0 * s, l.1])
            })
            .unwrap_or([200.0 * s, 80.0 * s, 460.0 * s, 100.0 * s]);
        let vis = choices.len().min(HOST_POPUP_MAX_VIS);
        let top_idx = view.top_idx.min(choices.len().saturating_sub(vis));
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let pop_w = (320.0 * s).min(width as f32 - 16.0 * s).max(200.0 * s);
        let x0 = (anchor[2] - pop_w).max(8.0 * s).min(width as f32 - pop_w - 4.0 * s);
        let has_more = choices.len() > vis;
        let head_h = if has_more { lh } else { 0.0 };
        let pop_h = head_h + vis as f32 * lh + 6.0 * s;
        let y0 = if anchor[3] + 2.0 * s + pop_h <= height as f32 - 8.0 * s {
            anchor[3] + 2.0 * s
        } else {
            (anchor[1] - 2.0 * s - pop_h).max(4.0 * s)
        };
        controls::fill(buf, width, height, [x0 - 1.0, y0 - 1.0, x0 + pop_w + 1.0, y0 + pop_h + 1.0], 0xFF4A_D6A8);
        controls::fill(buf, width, height, [x0, y0, x0 + pop_w, y0 + pop_h], 0xFF16_202D);
        controls.target([x0, y0, x0 + pop_w, y0 + pop_h], Action::WizardHostPopup);
        let ink = Color::rgb(0xEC, 0xF2, 0xF8);
        let muted = Color::rgb(0x9C, 0xAA, 0xBC);
        if has_more {
            let hdr = format!("Hosts {}-{} of {} (scroll / PgUp / PgDn)", top_idx + 1, top_idx + vis, choices.len());
            controls.text(fs, swash, buf, width, height, x0 + 8.0 * s, y0 + 2.0 * s, (x0 + pop_w - 4.0 * s) as i32, &hdr, muted);
        }
        let mut items = Vec::new();
        for row_i in 0..vis {
            let idx = top_idx + row_i;
            let ry0 = y0 + 3.0 * s + head_h + row_i as f32 * lh;
            let r = [x0 + 2.0 * s, ry0, x0 + pop_w - 2.0 * s, ry0 + lh];
            if idx == view.sel_idx {
                controls::fill(buf, width, height, r, 0xFF28_4260);
            }
            let active = idx == view.active_idx;
            let name = match choices[idx].as_deref() {
                Some(h) => format!("{}ssh:{h}", if active { "* " } else { "  " }),
                None => format!("{}This machine", if active { "* " } else { "  " }),
            };
            controls.text(fs, swash, buf, width, height, r[0] + 6.0 * s, r[1], r[2] as i32, &name, if active || idx == view.sel_idx { ink } else { muted });
            controls.target(r, Action::WizardHostItem(idx));
            items.push((idx, r));
        }
        self.ui.toolbar_geom.wizard_host_items = items;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_are_left_aligned_with_a_gap_and_a_little_air_above_and_below() {
        let r = box_rects(&[60.0, 80.0], (100.0, 400.0), (50.0, 68.0), 1.0);
        assert_eq!(r, vec![[100.0, 51.0, 160.0, 67.0], [168.0, 51.0, 248.0, 67.0]]);
        let twice = box_rects(&[60.0], (100.0, 400.0), (50.0, 86.0), 2.0);
        assert_eq!(twice, vec![[100.0, 52.0, 160.0, 84.0]], "the air grows with the scale");
    }

    #[test]
    fn a_box_that_would_end_beyond_the_edge_and_every_one_after_it_is_left_out() {
        let r = box_rects(&[100.0, 100.0, 10.0], (0.0, 215.0), (0.0, 20.0), 1.0);
        assert_eq!(r.len(), 2, "both of the first two fit and the third, which would end at 226, does not: {r:?}");
        let r = box_rects(&[100.0, 200.0, 10.0], (0.0, 215.0), (0.0, 20.0), 1.0);
        assert_eq!(r.len(), 1, "the second does not fit, so the third, which would, is not drawn either: the order stays the order of the row");
        assert!(box_rects(&[300.0], (0.0, 215.0), (0.0, 20.0), 1.0).is_empty());
        assert_eq!(box_rects(&[100.0, 107.0], (0.0, 215.0), (0.0, 20.0), 1.0).len(), 2, "a box that ends exactly at the edge is kept");
    }

    #[test]
    fn every_name_a_box_may_carry_is_an_icon_and_an_unknown_one_is_none() {
        for name in ["claude", "codex", "local", "plus", "account", "back", "forward", "reload"] {
            assert_eq!(icon_of(name).map(Icon::name), Some(name), "{name}");
        }
        assert!(icon_of("folder").is_none());
    }

    #[test]
    fn chip_window_keeps_overflowing_chosen_index_inside_the_visible_span() {
        let widths = vec![90.0; 20];
        let win = chip_window(&widths, Some(13), (100.0, 420.0), (10.0, 28.0), 1.0);
        assert!(win.iter().any(|(idx, _)| *idx == 13), "index 13 must stay visible: {win:?}");
        assert!(win.len() >= 2 && win.len() < 20, "shows a bounded neighbor window: {win:?}");
        assert!(win.windows(2).all(|w| w[0].0 + 1 == w[1].0), "window stays contiguous: {win:?}");
        assert!(win.iter().all(|(_, r)| r[0] >= 100.0 && r[2] <= 420.0), "all rects fit inside span: {win:?}");
    }
}

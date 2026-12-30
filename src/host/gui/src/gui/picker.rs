//! What the window paints over the main area after its text (`M22-P04b`, `OD-226 B`): the browser page, and the icons of the new-session wizard's first step (Claude, agy, Codex, Local LLM), drawn over
//! the blank lines the panel's body keeps for them. Each icon is a square with a target of its own (`Action::WizardPick`); the one the keys are on has a ring, the one the pointer is on is
//! lit, and an icon of a provider with no account is grey. Nothing here reads the host: what the icons are is the wizard's (`newsession_wizard.rs`).

use super::super::super::controls::{self, Action};
use super::super::super::scroll::{self, Composed};
use super::super::super::App;
use super::icons::{self, Icon};

pub(super) const FILL: u32 = 0xFF23_2E3E;
pub(super) const LIT: u32 = 0xFF2C_4A78;
pub(super) const GREY_FILL: u32 = 0xFF1B_222D;
pub(super) const RING: u32 = 0xFF5C_8AD0;
pub(super) const INK: u32 = 0xFFE0_E0E0;
pub(super) const GREY_INK: u32 = 0xFF70_7880;

/// How one icon is drawn.
pub(super) struct Look {
    pub(super) icon: Icon,
    pub(super) enabled: bool,
    pub(super) focused: bool,
    pub(super) hovered: bool,
}

/// The squares of `n` icons inside `region`: as tall as the region lets them be (at most 112 logical pixels), left-aligned, a gap of a fifth of their side between them. None when the region
/// cannot hold them (a window too small).
pub(super) fn tile_rects(region: [f32; 4], s: f32, n: usize) -> Vec<[f32; 4]> {
    let (pad, gap_k) = (4.0 * s, 0.22);
    let (h, w) = (region[3] - region[1] - 2.0 * pad, region[2] - region[0]);
    let side = h.min(112.0 * s).min(w / (n as f32 + gap_k * (n as f32 - 1.0)));
    if side < 28.0 * s {
        return Vec::new();
    }
    let (gap, top) = (side * gap_k, region[1] + pad + (h - side) * 0.5);
    (0..n)
        .map(|i| {
            let x = region[0] + i as f32 * (side + gap);
            [x.round(), top.round(), (x + side).round(), (top + side).round()]
        })
        .collect()
}

/// Draws the squares: lit when the keys or the pointer are on one, a ring around the one with the focus, its icon in the middle, all grey when it cannot be chosen.
pub(super) fn draw_tiles(buf: &mut [u32], width: usize, height: usize, s: f32, rects: &[[f32; 4]], looks: &[Look]) {
    for (r, look) in rects.iter().zip(looks) {
        let (fill, ink) = match (look.enabled, look.focused || look.hovered) {
            (false, _) => (GREY_FILL, GREY_INK),
            (true, true) => (LIT, INK),
            (true, false) => (FILL, INK),
        };
        if look.focused {
            let b = (2.0 * s).round().max(2.0);
            controls::fill(buf, width, height, [r[0] - b, r[1] - b, r[2] + b, r[3] + b], RING);
        }
        controls::fill(buf, width, height, *r, fill);
        icons::draw(buf, width, height, look.icon, *r, ink, fill);
    }
}

impl App {
    /// Over the text of the main area: the browser page, and the wizard's icons. (One call, so that `ui.rs` stays as small as it is.)
    pub(crate) fn paint_main_overlays(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32, (frame, first_bottom, prompt_fallback): (&Composed, f32, f32)) {
        if self.page_active() {
            let (top, bottom) = (frame.lines.first().map_or(first_bottom, |l| l.bottom), frame.lines.iter().find(|l| l.key == scroll::Key::Prompt).map_or(prompt_fallback, |l| l.top));
            if self.browser_active() {
                self.browser_paint(buf, width, height, (list_w as f32 + 4.0 * s, top, bottom));
            } else {
                self.terminal_paint(buf, width, height, (list_w as f32 + 4.0 * s, top, bottom));
            }
        }
        let bottom = frame.lines.iter().find(|l| matches!(l.key, scroll::Key::Status | scroll::Key::Prompt) && !l.text.trim().is_empty()).map_or(prompt_fallback, |l| l.top);
        let box_top = frame.lines.iter().find(|l| l.key == scroll::Key::Prompt).map_or(prompt_fallback, |l| l.top);
        let title = frame.lines.iter().find(|l| l.key == scroll::Key::Header).map(|l| (l.top, l.bottom));
        self.draw_back(buf, width, height, list_w, s, title);
        self.draw_chat_bar(buf, width, height, list_w, s, (frame.top as f32, bottom, box_top));
        let working = frame.lines.iter().find(|l| l.key == scroll::Key::Status && !l.text.trim().is_empty()).map(|l| (l.top, l.bottom));
        self.draw_turn_stop(buf, width, height, list_w, s, working.filter(|_| self.newest_line().is_none()));
        self.draw_newest(buf, width, height, list_w, s, working);
        self.draw_helpers(buf, width, height, list_w, s, working);
        self.draw_goal(buf, width, height, list_w, s, working);
        self.picker_paint(buf, width, height, list_w, s);
        self.cards_paint(buf, width, height, list_w, s);
        self.account_paint(buf, width, height, list_w, s);
        self.provider_install_paint(buf, width, height, list_w, s);
        self.choices_paint(buf, width, height, list_w, s);
        self.board_paint(buf, width, height, list_w, s);
        self.files_paint(buf, width, height, (list_w, prompt_fallback), s);
    }

    /// The wizard's icons, over the blank lines of its first step (from the top of the first to the bottom of the last that is on screen), each a target of its own.
    fn picker_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        self.ui.toolbar_geom.tiles.clear();
        let lines = self.wizard_tile_lines();
        let Some(tiles) = self.wizard_tiles().filter(|_| lines > 0) else {
            self.ui.toolbar_geom.tile_hover = None;
            return;
        };
        let rows: Vec<(f32, f32)> = self.ui.hit_lines.iter().filter(|l| l.2 < lines).map(|l| (l.0, l.1)).collect();
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else { return };
        let rects = tile_rects([list_w as f32 + 4.0 * s, first.0, width as f32 - 4.0 * s, last.1], s, tiles.len());
        let looks: Vec<Look> = tiles
            .iter()
            .map(|t| Look { icon: match t.provider { "claude" => Icon::Claude, "codex" => Icon::Codex, "agy" => Icon::Agy, _ => Icon::Local }, enabled: t.enabled, focused: t.focused, hovered: t.hovered })
            .collect();
        draw_tiles(buf, width, height, s, &rects, &looks);
        for (i, r) in rects.iter().enumerate() {
            self.ui.controls.target(*r, Action::WizardPick(i));
        }
        self.ui.toolbar_geom.tiles = rects;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/picker_tests.rs"]
mod tests;

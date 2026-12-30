//! The button `< Back` in front of the title of a screen (M33-P31, the owner's words of 2026-12-28: a line that says `Esc` is not how one finds the way back). A press on it does what Esc does
//! in that screen, one step at a time; the key stays. The Dashboard has buttons of its own (`Back` in a card, the cross), and so has a file that is shown.

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};
use std::borrow::Cow;

use super::controls::{self, Action};
use lico_gui_primitives::icons::{self, Icon};
use super::panel::Step;
use super::App;

/// The columns in front of the title that the button takes.
const COLS: usize = 10;
const LABEL: &str = "Back";
const FILL: u32 = 0xFF2A_3644;
const LIT: u32 = 0xFF3C_5066;
const INK: u32 = 0xFFE6_EDF3;

impl App {
    /// Whether the open screen shows the button.
    pub(crate) fn has_back(&self) -> bool {
        let Some(p) = self.ui.panel.as_ref().filter(|_| !self.over_chat()) else { return false };
        !matches!(p.step, Step::Dashboard | Step::Words) && !p.files.as_ref().is_some_and(|ex| p.step == Step::Files && ex.preview.is_some())
    }

    /// The title as it is drawn: with the room of the button in front.
    pub(crate) fn titled<'a>(&self, title: Cow<'a, str>) -> Cow<'a, str> {
        if self.has_back() { format!("{}{title}", " ".repeat(COLS)).into() } else { title }
    }

    /// What Esc does in the open screen.
    pub(crate) fn step_back(&mut self) {
        let Some((step, form, loading)) = self.ui.panel.as_ref().map(|p| (p.step, p.form.is_some(), p.files.as_ref().is_some_and(|ex| ex.loading.is_some()))) else { return };
        self.dirty = true;
        match step {
            Step::Label | Step::Login if form => self.form_back(),
            Step::ProviderInstall => self.provider_install_back(),
            Step::NewSession if form && self.wizard_escape() => {}
            Step::Files if loading => self.cancel_files_loading(),
            Step::Files => {
                self.panel_close();
                self.sync_view_after_panel_close();
            }
            _ => self.panel_escape(step),
        }
    }

    /// Esc where the screen has no use of its own for it: a step back, or out.
    pub(super) fn panel_escape(&mut self, step: Step) {
        if self.signin_escape() || self.services_back() {
            return;
        }
        match step {
            Step::Actions | Step::Label => self.panel_open(Step::Accounts),
            Step::AccountRename | Step::Services => {
                let _ = self.ed.take();
                self.preedit.clear();
                if let Some(p) = self.ui.panel.as_mut() {
                    p.step = Step::Actions;
                    p.notice.clear();
                }
            }
            _ => self.files_ask_end(None),
        }
    }

    /// The button, on the row of the title (`row`: its top and bottom).
    pub(crate) fn draw_back(&mut self, buf: &mut [u32], width: usize, height: usize, left: usize, s: f32, row: Option<(f32, f32)>) {
        let Some((top, bottom)) = row.filter(|_| self.has_back()) else { return };
        let (wide, over) = (self.char_w() * s * (COLS as f32 - 1.0), (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32));
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let x = left as f32 + 4.0 * s;
        let r = [x, top, x + wide.floor(), bottom];
        let lit = over.0 >= r[0] && over.0 < r[2] && over.1 >= r[1] && over.1 < r[3];
        self.ui.back_lit = lit;
        let fill = if lit { LIT } else { FILL };
        let picture = (bottom - top).round();
        controls::fill(buf, width, height, r, fill);
        icons::draw(buf, width, height, Icon::Back, [x, top, x + picture, bottom], INK, fill);
        let words = controls.width(fs, LABEL);
        let label_h = (controls.font_px + 4.0) * controls.scale;
        let at = x + picture + ((r[2] - x - picture - words) * 0.5).max(0.0);
        controls.text(fs, swash, buf, width, height, at, top + (bottom - top - label_h) * 0.5, r[2] as i32, LABEL, Color(INK));
        controls.target(r, Action::StepBack);
    }

    /// The pointer went onto the button or off it: it is drawn again.
    pub(crate) fn back_hover_moved(&self) -> bool {
        let on = self.has_back() && self.ui.controls.hit_at(self.ui.mouse.0 as f32, self.ui.mouse.1 as f32) == Some(Action::StepBack);
        on != (self.ui.back_lit && self.has_back())
    }

    pub(crate) fn back_json(&self) -> Value {
        json!(self.ui.controls.hits.iter().find(|h| h.action == Action::StepBack).map(|h| h.rect))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/back_button_tests.rs"]
mod tests;

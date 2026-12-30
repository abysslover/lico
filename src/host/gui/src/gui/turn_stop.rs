//! The end of a running turn by the person (`M31-P07r`): a button beside the line that says that the session works, and Esc on an empty box. The session goes on, its background tasks run on, and
//! a text that waits is taken up next; so a word can be put in at once: write it, send it, stop.

use cosmic_text::{Color, FontSystem};
use serde_json::{json, Value};

use super::controls::{Action, Rect};
use super::App;

const LABEL: &str = "Stop (Esc)";
const FILL: u32 = 0xFF6E_3434;

/// Where the button stands on the row of the working line, whose words end at `words`: a step after them, or at the right edge when the row has no room for that.
pub(crate) fn place([left, top, right, bottom]: Rect, words: f32, wide: f32, s: f32) -> Rect {
    let x0 = (words + 12.0 * s).min(right - 4.0 * s - wide).max(left).floor();
    [x0, top + s, x0 + wide, bottom - s]
}

/// What the person reads after the host answered.
pub(crate) fn said(reply: &Value) -> String {
    if reply["ok"] == json!(1) {
        return if reply["state"] == "idle" { "The turn had ended already.".into() } else { "Stopping. What you write next goes on from here.".into() };
    }
    match reply["error"].as_str().unwrap_or("unknown") {
        "busy" => "The turn is just beginning: press Stop again in a moment.".into(),
        "option_unavailable" => "A turn of this session cannot be stopped.".into(),
        "read_only" => "Another program drives this conversation: stop it there.".into(),
        "session_disconnected" | "session_exited" => "The session is closed: nothing runs.".into(),
        other => format!("Not stopped: {}.", lico_gui_primitives::words::clause(other)),
    }
}

impl App {
    /// The session of this conversation works at a turn that the person sees.
    pub(crate) fn turn_runs(&self) -> bool {
        !self.active_call_open() && !self.page_active() && self.selected_row().is_some_and(|r| r.state == "running" && r.activity == "working" && r.held_by.is_empty())
    }

    pub(crate) fn turn_stop(&mut self) {
        let Some((session, generation)) = self.selected_row().map(|r| (r.session.clone(), r.generation)) else { return };
        let reply = self.host_call(json!({"op": "session.interrupt", "session": session, "generation": generation}));
        self.ui.flash = Some(said(&reply));
        self.send("{\"op\":\"status\"}");
        self.dirty = true;
    }

    /// The button on the row of the working line (`row`: its top and bottom), when that line is on the screen.
    pub(crate) fn draw_turn_stop(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32, row: Option<(f32, f32)>) {
        let Some((top, bottom)) = row.filter(|_| self.turn_runs()) else { return };
        let Some(line) = self.status_line(false) else { return };
        let left = list_w as f32 + 4.0 * s;
        let fs: &mut FontSystem = match self.font_system.as_mut() {
            Some(fs) => fs,
            None => return,
        };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        let controls = &mut self.ui.controls;
        let (words, wide) = (left + controls.width(fs, &line), controls.width(fs, LABEL) + 16.0 * s);
        controls.button(fs, swash, buf, width, height, place([left, top, width as f32, bottom], words, wide, s), LABEL, FILL, Color::rgb(0xFF, 0xE4, 0xE0), Action::StopTurn);
    }

    pub(crate) fn turn_stop_json(&self) -> Value {
        json!({"runs": self.turn_runs(), "rect": self.ui.controls.hits.iter().find(|h| h.action == Action::StopTurn).map(|h| h.rect)})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/turn_stop_tests.rs"]
mod tests;

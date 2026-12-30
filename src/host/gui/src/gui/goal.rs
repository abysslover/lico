//! `M31-P13`: the goal of a Codex conversation in the window. While it is at work the working line says so; when it stands still the line says why, and a button beside it sets it to work again, so nobody has
//! to know the command. The window only shows what the status of the host says, and the button sends the same line that a person may write.

use cosmic_text::Color;
use serde_json::{json, Value};

use super::controls::{self, Rect};
use super::{clean, App};

const LABEL: &str = "Continue the goal";
const FILL: u32 = 0xFF1F_4A52;

/// The goal of a line of the status: `active`, or why it stands still; empty when there is none.
pub(crate) fn of(entry: &Value) -> String {
    clean(entry["goal"]["state"].as_str().unwrap_or(""))
}

/// What the line says of a goal that stands still.
fn stands(state: &str) -> Option<&'static str> {
    Some(match state {
        "usage" => "The goal stopped at the usage limit",
        "budget" => "The goal used up its budget",
        "blocked" => "The goal waits for something from you",
        "paused" => "The goal is paused",
        _ => return None,
    })
}

impl App {
    fn goal(&self) -> &str {
        self.selected_row().filter(|r| r.state == "running" && r.held_by.is_empty()).map_or("", |r| &r.goal)
    }

    /// What the last lines of the conversation in front depend on, and neither the list nor the cards do: its goal, who else has the conversation, the helpers of agy and what runs beside it. The window is drawn again when it changes.
    pub(crate) fn front_state(&self) -> Option<(String, String, Vec<super::helpers::Helper>, Vec<super::tasks::Task>)> {
        self.selected_row().map(|r| (r.goal.clone(), r.held_by.clone(), r.helpers.clone(), r.tasks.clone()))
    }

    /// The goal stands still and nothing works: the line is the goal's, with its button.
    pub(crate) fn goal_stands(&self) -> bool {
        stands(self.goal()).is_some() && !self.turn_runs()
    }

    /// The line under the conversation: beside the words of a turn that works for the goal, or alone while the goal stands still.
    pub(crate) fn goal_line(&self, turn: Option<String>) -> Option<String> {
        match turn {
            Some(turn) if self.goal() == "active" => Some(format!("{turn}, on its goal")),
            None => stands(self.goal()).map(str::to_string),
            turn => turn,
        }
    }

    /// The button on that line (`row`: its top and bottom), after the words.
    pub(crate) fn draw_goal(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32, row: Option<(f32, f32)>) {
        self.ui.goal = None;
        let stopped = self.goal_stands() && !self.active_call_open() && !self.page_active() && self.newest_line().is_none();
        let Some((top, bottom)) = row.filter(|_| stopped) else { return };
        let Some(line) = self.status_line(false) else { return };
        let left = list_w as f32 + 4.0 * s;
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        let controls = &mut self.ui.controls;
        let (words, wide) = (left + controls.width(fs, &line), controls.width(fs, LABEL) + 16.0 * s);
        let r = super::turn_stop::place([left, top, width as f32, bottom], words, wide, s);
        controls::fill(buf, width, height, r, FILL);
        controls.text(fs, swash, buf, width, height, r[0] + 8.0 * s, r[1], r[2] as i32, LABEL, Color::rgb(0xE0, 0xFA, 0xF4));
        self.ui.goal = Some(r);
    }

    /// A press on the button. True when it was one.
    pub(crate) fn goal_press(&mut self, x: f32, y: f32) -> bool {
        let on: Option<Rect> = self.ui.goal.filter(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
        let Some((session, generation)) = on.and_then(|_| self.selected_row()).map(|r| (r.session.clone(), r.generation)) else { return false };
        self.ui.goal = None; // one press, one line
        self.send_input(&session, generation, "/goal resume".into(), false);
        self.dirty = true;
        true
    }

    pub(crate) fn goal_json(&self) -> Value {
        json!({"state": self.goal(), "button": self.ui.goal})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/goal_tests.rs"]
mod tests;

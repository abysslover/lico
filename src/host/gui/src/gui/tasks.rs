//! `M31-P16`: the background tasks of a conversation. The strip under it says `BG: 2`; a click there opens a list of what runs, since when, and of the last ones that ended, as the host's status
//! says them. The window only shows them: nothing here speaks to a task.

use cosmic_text::Color;
use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::controls::Rect;
use super::helpers::{inside, ListLine};
use super::ui::clock_text;
use super::{clean, App};

/// The words of the strip that open the list, and their ground.
pub(crate) const MARK: &str = "BG: ";
pub(crate) const FILL: u32 = 0xFF1F_4A52;
pub(crate) const INK: Color = Color::rgb(0xE0, 0xFA, 0xF4);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Task {
    what: String,
    kind: String,
    since: u64,
    ended: Option<u64>,
}

/// The tasks of a line of the status.
pub(crate) fn of(entry: &Value) -> Vec<Task> {
    let text = |t: &Value, key: &str| clean(t[key].as_str().unwrap_or(""));
    entry["background_tasks"].as_array().into_iter().flatten().map(|t| Task { what: text(t, "what"), kind: text(t, "kind"), since: t["since"].as_u64().unwrap_or(0), ended: t["ended"].as_u64() }).collect()
}

fn list_line(t: &Task, now: u64) -> ListLine {
    let (state, tone) = match t.ended {
        Some(at) => (format!("ended {} ago", clock_text(now.saturating_sub(at))), Color::rgb(0x98, 0xA8, 0xBA)),
        None if t.since == 0 => ("runs".into(), Color::rgb(0x7E, 0xE0, 0x9A)),
        None => (format!("runs {}", clock_text(now.saturating_sub(t.since))), Color::rgb(0x7E, 0xE0, 0x9A)),
    };
    let what = if t.what.is_empty() { "(the program does not say what it is)".into() } else { t.what.clone() };
    ListLine { name: t.kind.clone(), model: String::new(), model_tone: Color::rgb(0x8A, 0xC8, 0xFF), state, tone, text: what }
}

/// Where `BG: 2` stands in the words of the strip: the words before it, itself, and the ones after it.
pub(crate) fn around_mark(status: &str) -> Option<(&str, &str, &str)> {
    let at = status.find(MARK)?;
    let digits = status[at + MARK.len()..].bytes().take_while(u8::is_ascii_digit).count();
    let (head, tail) = status.split_at(at);
    let (mark, tail) = tail.split_at(MARK.len() + digits);
    Some((head, mark, tail))
}

#[derive(Default)]
pub(crate) struct Board {
    /// The session whose list is open.
    open: String,
    top: usize,
    /// The words of the strip that open and close it.
    pub(crate) button: Option<Rect>,
    rect: Option<Rect>,
    rows: Vec<String>,
    /// The words of `waiting_line` at the last status.
    waiting: Option<String>,
}

impl App {
    pub(crate) fn tasks(&self) -> &[Task] {
        self.selected_row().filter(|r| r.state == "running").map_or(&[], |r| &r.tasks)
    }

    /// What the line over the input says of a conversation that works at nothing and goes on by itself when what it started ends: also after its turn has ended (M33-P03). The time is the one of the
    /// task that runs longest, in minutes: a server that never ends must not make the window draw every second. A goal that stands still and the helpers of agy have words of their own.
    pub(crate) fn waiting_line(&self) -> Option<String> {
        let row = self.selected_row().filter(|r| r.state == "running" && r.waits && r.approvals.is_empty() && r.held_by.is_empty())?;
        let since = row.tasks.iter().filter(|t| t.ended.is_none() && t.since > 0).map(|t| t.since).min();
        let said_by_helpers = since.is_none() && !row.helpers.is_empty();
        if self.active_call_open() || self.page_active() || self.goal_stands() || said_by_helpers {
            return None;
        }
        let what = if row.background == 1 { "the task".to_string() } else { format!("{} tasks", row.background) };
        let time = match since.map_or(0, |at| self.clock_now().saturating_sub(at)) {
            0..=59 => String::new(),
            secs @ 60..=3599 => format!(" ({} m)", secs / 60),
            secs => format!(" ({})", clock_text(secs)),
        };
        Some(format!("… waiting for {what} that it started{time}"))
    }

    /// A new status: the window is drawn again when the words are others than at the last one, so also when a minute has passed.
    pub(crate) fn waiting_follow(&mut self) {
        let line = self.waiting_line();
        self.dirty |= line != self.ui.tasks.waiting;
        self.ui.tasks.waiting = line;
    }

    pub(crate) fn tasks_open(&self) -> bool {
        !self.ui.tasks.open.is_empty() && self.ui.tasks.open == self.session && !self.tasks().is_empty() && !self.active_call_open() && !self.page_active() && self.ui.panel.is_none()
    }

    fn tasks_toggle(&mut self) {
        let open = self.tasks_open();
        self.ui.tasks.open = if open { String::new() } else { self.session.clone() };
        self.ui.tasks.top = 0;
        self.dirty = true;
    }

    /// The open list, its last row over the strip at `bottom`.
    pub(crate) fn draw_tasks(&mut self, buf: &mut [u32], width: usize, height: usize, [left, bottom]: [f32; 2], s: f32) {
        (self.ui.tasks.rect, self.ui.tasks.rows) = (None, Vec::new());
        if self.tasks_open() {
            let now = self.clock_now();
            let lines: Vec<ListLine> = self.tasks().iter().map(|t| list_line(t, now)).collect();
            let drawn = self.draw_list_over(buf, (width, height), [left, bottom], s, "What runs beside this conversation", &lines, self.ui.tasks.top);
            if let Some((rect, top, rows)) = drawn {
                (self.ui.tasks.rect, self.ui.tasks.top, self.ui.tasks.rows) = (Some(rect), top, rows);
            }
        }
    }

    /// A press on the words or in the list. True when it was one: what lies under the list is not pressed.
    pub(crate) fn tasks_press(&mut self, x: f32, y: f32) -> bool {
        if inside(self.ui.tasks.button, (x, y)) {
            self.tasks_toggle();
            return true;
        }
        inside(self.ui.tasks.rect, (x, y))
    }

    pub(crate) fn tasks_wheel(&mut self, lines: isize) -> bool {
        let over = inside(self.ui.tasks.rect, (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32));
        if over {
            self.ui.tasks.top = self.ui.tasks.top.saturating_add_signed(-lines).min(self.tasks().len());
            self.dirty = true;
        }
        over
    }

    /// Esc hides the list, and only that: the turn and the tasks go on.
    pub(crate) fn tasks_key(&mut self, event: &KeyEvent) -> bool {
        let esc = event.logical_key == Key::Named(NamedKey::Escape) && self.tasks_open();
        if esc && !event.repeat {
            self.tasks_toggle();
        }
        esc
    }

    pub(crate) fn tasks_json(&self) -> Value {
        json!({"button": self.ui.tasks.button, "open": self.tasks_open(), "rect": self.ui.tasks.rect, "rows": self.ui.tasks.rows})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/tasks_tests.rs"]
mod tests;

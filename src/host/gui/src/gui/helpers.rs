//! `M31-P07z`: the helpers of an agy conversation (its sub-agents and the workers of its swarm) under the conversation: the line there says how many work, a button beside it opens a list with
//! each one's name, what it does now and its last words. The window only shows what the status of the host says; nothing here speaks to a helper.

use lico_gui_primitives::lang;
use cosmic_text::Color;
use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::controls::{self, Action, Rect};
use super::ui::clock_text;
use super::sidebar_render::clip_cols;
use super::{clean, App};

/// How many helpers the list shows at once; the wheel shows the others.
const MOST: usize = 12;
const SHOW: &str = "Show swarm";
const HIDE: &str = "Hide swarm";
const FILL: u32 = 0xFF1F_4A52;
const MODEL_GEMINI: Color = Color::rgb(0x8A, 0xC8, 0xFF);
const MODEL_THIRD_PARTY: Color = Color::rgb(0xF5, 0xA8, 0x6C);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doing {
    Works,
    Waits,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Helper {
    pub(crate) name: String,
    pub(crate) what: String,
    pub(crate) model: String,
    pub(crate) doing: Doing,
    pub(crate) at: u64,
    pub(crate) text: String,
}

/// The helpers of a line of the status.
pub(crate) fn of(entry: &Value) -> Vec<Helper> {
    let text = |h: &Value, key: &str| clean(h[key].as_str().unwrap_or(""));
    let doing = |h: &Value| match h["state"].as_str() {
        Some("works") => Doing::Works,
        Some("waits") => Doing::Waits,
        _ => Doing::Done,
    };
    entry["helpers"].as_array().into_iter().flatten().map(|h| Helper { name: text(h, "name"), what: text(h, "what"), model: text(h, "model"), doing: doing(h), at: h["at"].as_u64().unwrap_or(0), text: text(h, "text") }).collect()
}

fn title_case(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Formats a raw model identifier into `<Model> (<Thinking>)` and picks a tint distinguishing third-party models from Gemini models.
pub(crate) fn format_model_thinking(raw: &str) -> (String, Color) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), MODEL_GEMINI);
    }
    let lower = trimmed.to_ascii_lowercase();
    let third_party = ["claude", "opus", "sonnet", "haiku", "gpt", "o1-", "o3-", "o4-"].iter().any(|p| lower.contains(p));
    let tone = if third_party { MODEL_THIRD_PARTY } else { MODEL_GEMINI };
    if trimmed.contains('(') && trimmed.contains(')') {
        return (trimmed.to_string(), tone);
    }
    match lower.as_str() {
        "gemini-pro-orchestrator" => return ("Orchestrator (Carbon)".into(), tone),
        "gemini-pro-orchestrator-neon" => return ("Orchestrator (Neon)".into(), tone),
        _ => {}
    }
    let suffixes = [("-xhigh", "XHigh"), ("-high", "High"), ("-medium", "Medium"), ("-low", "Low"), ("-minimal", "Minimal"), ("-none", "None"), ("-thinking", "Thinking")];
    let (base, level) = suffixes.iter().find_map(|(suf, label)| lower.strip_suffix(suf).map(|_| (&trimmed[..trimmed.len() - suf.len()], Some(*label)))).unwrap_or((trimmed, None));
    let base_lower = base.to_ascii_lowercase();
    let pretty = match base_lower.as_str() {
        "gemini-4-neon" => "Gemini Neon".into(),
        "gemini-4-carbon" => "Gemini Carbon".into(),
        "gemini-4-hydrogen" => "Gemini Hydrogen".into(),
        "gemini-helium" => "Gemini Helium".into(),
        _ if base_lower.starts_with("claude-") => {
            let parts: Vec<&str> = base.split('-').collect();
            if parts.len() >= 2 {
                let mut out = format!("Claude {}", title_case(&parts[1].to_ascii_lowercase()));
                let rest = &parts[2..];
                if !rest.is_empty() {
                    let mut version = Vec::new();
                    let mut extra = Vec::new();
                    for part in rest {
                        if !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) {
                            version.push(*part);
                        } else {
                            extra.push(*part);
                        }
                    }
                    if !version.is_empty() {
                        out.push(' ');
                        out.push_str(&version.join("."));
                    }
                    for part in extra {
                        out.push(' ');
                        out.push_str(part);
                    }
                }
                out
            } else {
                base.to_string()
            }
        }
        _ => base.to_string(),
    };
    let label = match level {
        Some(level) => format!("{pretty} ({level})"),
        None => pretty,
    };
    (label, tone)
}

fn count(list: &[Helper], doing: Doing) -> usize {
    list.iter().filter(|h| h.doing == doing).count()
}

/// How the swarm stands, in a few words: `2 swarm at work, 1 waits`; the ones that are done are named only when no other is there.
pub(crate) fn summary(list: &[Helper]) -> Option<String> {
    let (works, waits, done) = (count(list, Doing::Works), count(list, Doing::Waits), count(list, Doing::Done));
    let wait = |n: usize| if n == 1 { "waits" } else { "wait" };
    let base = match (works, waits, done) {
        (0, 0, 0) => return None,
        (0, 0, n) => format!("{n} swarm done"),
        (0, n, _) => format!("{n} swarm {}", wait(n)),
        (n, 0, _) => format!("{n} swarm at work"),
        (n, m, _) => format!("{n} swarm at work, {m} {}", wait(m)),
    };
    let active_only = works > 0 || waits > 0;
    let mut models: Vec<String> = Vec::new();
    for h in list.iter().filter(|h| !active_only || h.doing != Doing::Done) {
        let (label, _) = format_model_thinking(&h.model);
        if !label.is_empty() && !models.contains(&label) {
            models.push(label);
        }
    }
    if models.is_empty() {
        return Some(base);
    }
    let shown: String = models.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
    if models.len() > 2 {
        Some(format!("{base} [{shown}, +{}]", models.len() - 2))
    } else {
        Some(format!("{base} [{shown}]"))
    }
}

/// What a helper does now, with the time since its last sign when that is a while ago.
pub(crate) fn state_words(h: &Helper, now: u64) -> String {
    let ago = now.saturating_sub(h.at);
    match h.doing {
        Doing::Works if ago < 60 => "at work".into(),
        Doing::Works => format!("at work, quiet {}", clock_text(ago)),
        Doing::Waits => format!("waits {}", clock_text(ago)),
        Doing::Done => format!("done {} ago", clock_text(ago)),
    }
}

#[derive(Default)]
pub(crate) struct Board {
    /// The session whose list is open.
    open: String,
    top: usize,
    button: Option<Rect>,
    rect: Option<Rect>,
    rows: Vec<String>,
}

/// A line of a list over the conversation: a name, optional model (with its colour), how it stands (with its colour), and words.
pub(crate) struct ListLine {
    pub(crate) name: String,
    pub(crate) model: String,
    pub(crate) model_tone: Color,
    pub(crate) state: String,
    pub(crate) tone: Color,
    pub(crate) text: String,
}

pub(crate) fn inside(r: Option<Rect>, (x, y): (f32, f32)) -> bool {
    r.is_some_and(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
}

impl App {
    fn helpers(&self) -> &[Helper] {
        self.selected_row().filter(|r| r.state == "running").map_or(&[], |r| &r.helpers)
    }

    /// What the line under the conversation says of them: beside the words of a turn that works, or alone while one of them still works or waits.
    pub(crate) fn helpers_line(&self, turn: Option<String>) -> Option<String> {
        let list = self.helpers();
        match turn {
            Some(turn) => Some(summary(list).map_or(turn.clone(), |s| format!("{turn}, {s}"))),
            None => summary(list).filter(|_| self.helpers_open() || count(list, Doing::Done) < list.len()),
        }
    }

    pub(crate) fn helpers_open(&self) -> bool {
        !self.ui.helpers.open.is_empty() && self.ui.helpers.open == self.session && !self.helpers().is_empty() && !self.active_call_open() && !self.page_active() && self.ui.panel.is_none()
    }

    fn helpers_toggle(&mut self) {
        let open = self.helpers_open();
        self.ui.helpers.open = if open { String::new() } else { self.session.clone() };
        self.ui.helpers.top = 0;
        self.dirty = true;
    }

    /// The button on the line (`row`: its top and bottom), after the words and after the button that ends the turn, and the list over the line while it is open.
    pub(crate) fn draw_helpers(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32, row: Option<(f32, f32)>) {
        (self.ui.helpers.button, self.ui.helpers.rect) = (None, None);
        self.ui.helpers.rows.clear();
        let Some((top, bottom)) = row.filter(|_| !self.helpers().is_empty() && !self.active_call_open() && !self.page_active() && self.newest_line().is_none()) else { return };
        let Some(line) = self.status_line(false) else { return };
        let open = self.helpers_open();
        let left = list_w as f32 + 4.0 * s;
        let stop = self.ui.controls.hits.iter().find(|h| h.action == Action::StopTurn).map(|h| h.rect[2]);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        let controls = &mut self.ui.controls;
        let label = if open { HIDE } else { SHOW };
        let (words, wide) = (stop.unwrap_or(left + controls.width(fs, &line)), controls.width(fs, label) + 16.0 * s);
        let r = super::turn_stop::place([left, top, width as f32, bottom], words, wide, s);
        if stop.is_some_and(|x| r[0] < x) {
            return; // no room beside the button that ends the turn, which goes first
        }
        controls::fill(buf, width, height, r, FILL);
        controls.text(fs, swash, buf, width, height, r[0] + 8.0 * s, r[1], r[2] as i32, label, Color::rgb(0xE0, 0xFA, 0xF4));
        self.ui.helpers.button = Some(r);
        if open {
            self.draw_helpers_list(buf, width, height, [left, top], s);
        }
    }

    /// The list, its last row on the line at `bottom`.
    fn draw_helpers_list(&mut self, buf: &mut [u32], width: usize, height: usize, at: [f32; 2], s: f32) {
        let now = self.clock_now();
        let tone = |doing| match doing {
            Doing::Works => Color::rgb(0x7E, 0xE0, 0x9A),
            Doing::Waits => Color::rgb(0xFF, 0xC8, 0x6B),
            Doing::Done => Color::rgb(0x98, 0xA8, 0xBA),
        };
        let lines: Vec<ListLine> = self.helpers().iter().map(|h| {
            let (model, model_tone) = format_model_thinking(&h.model);
            ListLine { name: h.name.clone(), model, model_tone, state: state_words(h, now), tone: tone(h.doing), text: h.text.clone() }
        }).collect();
        if let Some((rect, top, rows)) = self.draw_list_over(buf, (width, height), at, s, "Swarm of this conversation", &lines, self.ui.helpers.top) {
            (self.ui.helpers.rect, self.ui.helpers.top, self.ui.helpers.rows) = (Some(rect), top, rows);
        }
    }

    /// A list over the conversation, its last row at `bottom`, from the line `top` on when not all have room: where it stands, the first line it shows, and the lines it shows in words.
    pub(crate) fn draw_list_over(&mut self, buf: &mut [u32], (width, height): (usize, usize), [left, bottom]: [f32; 2], s: f32, title: &str, list: &[ListLine], top: usize) -> Option<(Rect, usize, Vec<String>)> {
        let (lh, char_w) = (self.line_h() * s, self.char_w() * s);
        let room = ((bottom - 120.0 * s) / lh).max(1.0) as usize;
        let shown = list.len().min(MOST).min(room);
        let first = top.min(list.len() - shown);
        let pop = [left + 4.0 * s, bottom - (shown as f32 + 1.0) * lh - 10.0 * s, (left + 1000.0 * s).min(width as f32 - 12.0 * s), bottom - 2.0 * s];
        let fs = self.font_system.as_mut()?;
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        let controls = &mut self.ui.controls;
        controls::fill(buf, width, height, [pop[0] - 1.0, pop[1] - 1.0, pop[2] + 1.0, pop[3] + 1.0], 0xFF38_B2AC);
        controls::fill(buf, width, height, pop, 0xFF13_1E2A);
        controls::fill(buf, width, height, [pop[0], pop[1], pop[2], pop[1] + lh + 2.0 * s], 0xFF18_2938);
        let cols = ((pop[2] - pop[0] - 16.0 * s) / char_w).max(16.0) as usize;
        let title = if list.len() > shown { format!("{title}: {} to {} of {}  -  the wheel shows more  -  Esc hides", first + 1, first + shown, list.len()) } else { format!("{title}  -  Esc hides") };
        controls.text(fs, swash, buf, width, height, pop[0] + 8.0 * s, pop[1] + s, pop[2] as i32, &clip_cols(&lang::say(&title), cols), Color::rgb(0x64, 0xE2, 0xCB));
        let longest = |of: fn(&ListLine) -> &str| list.iter().map(|line| super::ui::display_cols(&lang::say(of(line)))).max().unwrap_or(0);
        let has_model = list.iter().any(|line| !line.model.is_empty());
        let (name_cols, model_cols, state_cols) = if has_model {
            let model_max = list.iter().map(|line| super::ui::display_cols(&line.model)).max().unwrap_or(0);
            (longest(|line| &line.name).min((cols / 4).clamp(8, 28)), model_max.min((cols / 3).clamp(12, 28)), longest(|line| &line.state).min((cols / 4).clamp(10, 24)))
        } else {
            (longest(|line| &line.name).min((cols / 4).clamp(8, 28)), 0, longest(|line| &line.state).min((cols / 4).clamp(10, 24)))
        };
        let mut rows = Vec::new();
        for (i, line) in list.iter().skip(first).take(shown).enumerate() {
            let y = pop[1] + lh + 5.0 * s + i as f32 * lh;
            let (x0, x1) = (pop[0] + 8.0 * s, pop[0] + 8.0 * s + (name_cols + 2) as f32 * char_w);
            if has_model {
                let x2 = x1 + (model_cols + 2) as f32 * char_w;
                let x3 = x2 + (state_cols + 2) as f32 * char_w;
                let own = lang::as_is();
                controls.text(fs, swash, buf, width, height, x0, y, x1 as i32, &clip_cols(&line.name, name_cols), Color::rgb(0xEC, 0xF3, 0xFA));
                controls.text(fs, swash, buf, width, height, x1, y, x2 as i32, &clip_cols(&line.model, model_cols), line.model_tone);
                drop(own);
                controls.text(fs, swash, buf, width, height, x2, y, x3 as i32, &clip_cols(&lang::say(&line.state), state_cols), line.tone);
                let _own = lang::as_is();
                controls.text(fs, swash, buf, width, height, x3, y, pop[2] as i32, &clip_cols(&line.text, cols.saturating_sub(name_cols + model_cols + state_cols + 6)), Color::rgb(0xB8, 0xC4, 0xD2));
                rows.push(format!("{} | {} | {} | {}", line.name, line.model, line.state, line.text));
            } else {
                let x2 = x1 + (state_cols + 2) as f32 * char_w;
                let own = lang::as_is();
                controls.text(fs, swash, buf, width, height, x0, y, x1 as i32, &clip_cols(&line.name, name_cols), Color::rgb(0xEC, 0xF3, 0xFA));
                drop(own);
                controls.text(fs, swash, buf, width, height, x1, y, x2 as i32, &clip_cols(&lang::say(&line.state), state_cols), line.tone);
                let _own = lang::as_is();
                controls.text(fs, swash, buf, width, height, x2, y, pop[2] as i32, &clip_cols(&line.text, cols.saturating_sub(name_cols + state_cols + 4)), Color::rgb(0xB8, 0xC4, 0xD2));
                rows.push(format!("{} | {} | {}", line.name, line.state, line.text));
            }
        }
        Some((pop, first, rows))
    }

    /// A press on the button or in the list. True when it was one: what lies under the list is not pressed.
    pub(crate) fn helpers_press(&mut self, x: f32, y: f32) -> bool {
        if inside(self.ui.helpers.button, (x, y)) {
            self.helpers_toggle();
            return true;
        }
        inside(self.ui.helpers.rect, (x, y))
    }

    pub(crate) fn helpers_wheel(&mut self, lines: isize) -> bool {
        let over = inside(self.ui.helpers.rect, (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32));
        if over {
            self.ui.helpers.top = self.ui.helpers.top.saturating_add_signed(-lines).min(self.helpers().len());
            self.dirty = true;
        }
        over
    }

    /// Esc hides the list, and only that: the turn goes on.
    pub(crate) fn helpers_key(&mut self, event: &KeyEvent) -> bool {
        let esc = event.logical_key == Key::Named(NamedKey::Escape) && self.helpers_open();
        if esc && !event.repeat {
            self.helpers_toggle();
        }
        esc
    }

    pub(crate) fn helpers_json(&self) -> Value {
        json!({"line": summary(self.helpers()), "button": self.ui.helpers.button, "open": self.helpers_open(), "rect": self.ui.helpers.rect, "rows": self.ui.helpers.rows})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/helpers_tests.rs"]
mod tests;

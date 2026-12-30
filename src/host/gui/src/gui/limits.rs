//! `M31-P16`: what is left of the limits of every program, at the right end of the last line of the window: `Claude 5h:93% (4h2m) Wk:87% (2d5h) | Codex 5h:40% (1h12m) Wk:69% (3d2h)`. It is about the accounts
//! and not about the conversation, so it stands there always, once, and goes before the hints of the keys. Each part has the colour of what is left.

use cosmic_text::Color;
use serde_json::{json, Value};

use super::ui::telemetry::fmt_reset;
use super::{clean, App};

const BETWEEN: &str = " | ";
const NAME_INK: Color = Color::rgb(0xB4, 0xC2, 0xD2);
const BETWEEN_INK: Color = Color::rgb(0x56, 0x64, 0x76);
/// The part of the line the limits may take before they say less.
const MOST_OF_THE_LINE: f32 = 0.9;

/// One window of a limit: the percentage that is left, and when it begins anew.
type Window = Option<(u8, Option<u64>)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Limit {
    pub(crate) who: String,
    pub(crate) short: Window,
    pub(crate) week: Window,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Ok,
    Low,
    Critical,
    Unknown,
}

impl Level {
    fn of(left: u8) -> Level {
        match left {
            0..=9 => Level::Critical,
            10..=24 => Level::Low,
            _ => Level::Ok,
        }
    }
    pub(crate) fn word(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Low => "low",
            Level::Critical => "critical",
            Level::Unknown => "unknown",
        }
    }
    fn ink(self) -> Color {
        match self {
            Level::Ok => Color::rgb(0x6B, 0xDC, 0x9B),
            Level::Low => Color::rgb(0xF5, 0xBD, 0x58),
            Level::Critical => Color::rgb(0xF6, 0x6E, 0x6E),
            Level::Unknown => Color::rgb(0x88, 0x94, 0xA4),
        }
    }
}

/// The limits of the host's status, one for each program and without the names of the accounts: a program that runs with an account of Lico's and without one is listed twice by the host, mostly with
/// the same limit. What was said last counts; what each account has left stands in the panel of the accounts.
pub(crate) fn of(status: &Value) -> Vec<Limit> {
    let window = |usage: &Value, name: &str| {
        let left = usage[format!("{name}_remaining_pct")].as_u64()?;
        Some((left.min(100) as u8, usage[format!("{name}_resets_at")].as_u64().filter(|&at| at > 0)))
    };
    let mut newest: Vec<(&str, &Value)> = Vec::new();
    for entry in status["limits"].as_array().into_iter().flatten() {
        let (provider, usage) = (entry["provider"].as_str().unwrap_or(""), &entry["usage"]);
        match newest.iter_mut().find(|(name, _)| *name == provider) {
            Some((_, known)) if usage["updated_at"].as_u64() > known["updated_at"].as_u64() => *known = usage,
            Some(_) => {}
            None => newest.push((provider, usage)),
        }
    }
    newest.into_iter().map(|(provider, usage)| Limit { who: titled(&clean(provider)), short: window(usage, "short"), week: window(usage, "weekly") }).collect()
}

/// `Claude` for `claude`.
fn titled(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// How much is said when the window is narrow: all of it, without the times, and for each program only the window that has the least left.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Say {
    All,
    NoTimes,
    Least,
}

/// A window whose time has come began anew, and what is left of the new one is not known until the program says so.
fn part(name: &str, (left, resets): (u8, Option<u64>), now: u64, times: bool) -> (String, Level) {
    match resets {
        Some(at) if at <= now => (format!("{name}:reset"), Level::Ok),
        _ => (format!("{name}:{left}%{}", if times { fmt_reset(now, resets) } else { String::new() }), Level::of(left)),
    }
}

/// Both windows, always in the same order; `--` stands for one the program has not told.
fn parts(limit: &Limit, now: u64, say: Say) -> Vec<(String, Level)> {
    let mut windows = vec![("5h", limit.short), ("Wk", limit.week)];
    if say == Say::Least {
        windows.sort_by_key(|(_, window)| window.map_or(101, |(left, resets)| if resets.is_some_and(|at| at <= now) { 100 } else { left }));
        windows.truncate(1);
    }
    windows.into_iter().map(|(name, window)| window.map_or_else(|| (format!("{name}:--"), Level::Unknown), |known| part(name, known, now, say == Say::All))).collect()
}

/// The pieces of the line with their inks, in the longest form that takes no more than `cols` columns; the shortest when none does.
fn line(limits: &[Limit], now: u64, cols: usize) -> Vec<(String, Color)> {
    let mut pieces = Vec::new();
    for say in [Say::All, Say::NoTimes, Say::Least] {
        pieces.clear();
        for limit in limits {
            if !pieces.is_empty() {
                pieces.push((BETWEEN.to_string(), BETWEEN_INK));
            }
            pieces.push((limit.who.clone(), NAME_INK));
            pieces.extend(parts(limit, now, say).into_iter().map(|(text, level)| (format!(" {text}"), level.ink())));
        }
        if pieces.iter().map(|(text, _)| super::ui::display_cols(&lico_gui_primitives::lang::say(text))).sum::<usize>() <= cols {
            break;
        }
    }
    pieces
}

/// The limits as the window has them: the host's last word, and the line as it was drawn last (its times go on while nothing else changes).
#[derive(Default)]
pub(crate) struct Limits {
    list: Vec<Limit>,
    minute: u64,
    text: String,
    rect: Option<super::controls::Rect>,
}

impl App {
    /// The host said its status, about once a second: the line is drawn again when it says something new, and each minute for its times.
    pub(crate) fn limits_said(&mut self, status: &Value) {
        let (list, minute) = (of(status), self.clock_now() / 60);
        let counts = list.iter().any(|l| [l.short, l.week].iter().flatten().any(|(_, at)| at.is_some()));
        self.dirty |= list != self.ui.limits.list || (counts && minute != self.ui.limits.minute);
        (self.ui.limits.list, self.ui.limits.minute) = (list, minute);
    }

    /// Draws the limits at the right end of the line at `y` and says where they begin; the width of the window when there are none.
    pub(crate) fn draw_limits(&mut self, buf: &mut [u32], width: usize, height: usize, y: f32, s: f32) -> f32 {
        (self.ui.limits.rect, self.ui.limits.text) = (None, String::new());
        if !self.ui.workbench || !self.ui.menu || self.ui.limits.list.is_empty() {
            return width as f32;
        }
        let cols = (width as f32 * MOST_OF_THE_LINE / (self.char_w() * s).max(1.0)) as usize;
        let (pieces, line_h) = (line(&self.ui.limits.list, self.clock_now(), cols), self.line_h() * s);
        let Some(fs) = self.font_system.as_mut() else { return width as f32 };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        let controls = &mut self.ui.controls;
        let text: String = pieces.iter().map(|(text, _)| text.as_str()).collect();
        let wide: f32 = pieces.iter().map(|(text, _)| controls.width(fs, text)).sum();
        let left = (width as f32 - 8.0 * s - wide).max(4.0 * s);
        let mut x = left;
        for (text, ink) in &pieces {
            x += controls.text(fs, swash, buf, width, height, x, y, width as i32, text, *ink);
        }
        (self.ui.limits.rect, self.ui.limits.text) = (Some([left, y, x, y + line_h]), text);
        left
    }

    /// The last line of the window: the limits at its right end, and the hints of the keys in the room before them.
    pub(crate) fn draw_last_line(&mut self, buf: &mut [u32], width: usize, height: usize, y: f32, s: f32) {
        let room = self.draw_limits(buf, width, height, y, s) - 24.0 * s;
        let hint = self.hint_text(room.max(0.0) as usize, s);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        self.ui.controls.text(fs, swash, buf, width, height, 4.0 * s, y, room as i32, &hint, Color::rgb(0x9A, 0xA4, 0xB0));
    }

    pub(crate) fn limits_json(&self) -> Value {
        let now = self.clock_now();
        let levels: Vec<Value> = self.ui.limits.list.iter().map(|l| json!({"who": l.who, "parts": parts(l, now, Say::All).iter().map(|(text, level)| json!([text, level.word()])).collect::<Vec<_>>()})).collect();
        json!({"text": self.ui.limits.text, "rect": self.ui.limits.rect, "list": levels})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/limits_tests.rs"]
mod tests;

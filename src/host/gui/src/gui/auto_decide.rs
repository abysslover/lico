//! `M33-P48`: the switch of the automatic decisions, left of the Call tab (the owner's words of 2026-12-29): while the person is away, asleep say, the host answers the cards with what their askers
//! recommend, so that the work goes on. The host decides and writes (`lico_board::auto`); this file is the picture, the resettable count of decisions made since Automatic was turned on (`decided_since`),
//! and the two clicks: the slide turns it on and off, the picture opens the `Automatic` tab of the Dashboard where unreviewed automatic decisions can be kept or changed.

use cosmic_text::{Color, FontSystem, SwashCache};
use serde_json::{json, Value};

use super::controls::{self, Action, Controls, Rect};
use super::ui::icons::{self, Icon};
use super::App;

/// The colour of the number: something waits for the person.
const WAITS: Color = Color::rgb(0xF6, 0xBD, 0x58);
const QUIET: u32 = 0xFF9E_ABBC;
const SWITCH_ON: u32 = 0xFF3F_BF9F;
const SWITCH_OFF: u32 = 0xFF3A_4656;
const SWITCH_KNOB: u32 = 0xFFEC_F1F8;

#[derive(Clone, Copy, Debug, PartialEq)]
struct SwitchPlace {
    hit: Rect,
    track: Rect,
    knob: Rect,
}

fn switch_place(x1: f32, y0: f32, y1: f32, s: f32, on: bool) -> SwitchPlace {
    let h = (14.0 * s).min((y1 - y0 - 4.0 * s).max(6.0));
    let cy = (y0 + y1) / 2.0;
    let track = [x1 - 26.0 * s, cy - h / 2.0, x1, cy + h / 2.0];
    let pad = 2.0 * s;
    let d = h - 2.0 * pad;
    let knob_x = if on { track[2] - pad - d } else { track[0] + pad };
    let knob = [knob_x, track[1] + pad, knob_x + d, track[3] - pad];
    SwitchPlace { hit: [track[0] - 2.0 * s, y0, track[2] + 2.0 * s, y1], track, knob }
}

fn draw_pill(buf: &mut [u32], width: usize, height: usize, r: Rect, colour: u32) {
    let h = r[3] - r[1];
    let radius = h / 2.0;
    let rows = h.ceil() as i32;
    for i in 0..rows {
        let y = r[1] + i as f32;
        let dy = (i as f32 + 0.5 - h / 2.0).abs().min(radius);
        let cut = radius - (radius * radius - dy * dy).sqrt();
        controls::fill(buf, width, height, [r[0] + cut, y, r[2] - cut, (y + 1.0).min(r[3])], colour);
    }
}

fn draw_switch(buf: &mut [u32], width: usize, height: usize, p: &SwitchPlace, on: bool) {
    draw_pill(buf, width, height, p.track, if on { SWITCH_ON } else { SWITCH_OFF });
    draw_pill(buf, width, height, p.knob, SWITCH_KNOB);
}

#[derive(Default)]
pub(crate) struct State {
    /// The host said how it stands: a host of an earlier program does not, and there is no switch then.
    pub known: bool,
    pub on: bool,
    /// When `automatic` mode was turned on (unix ms); `None` when attended (`on == false`).
    pub since: Option<i64>,
    /// Automatic decisions made since `since` (`0` whenever `on == false`).
    pub decided_since: u64,
    /// The projects with automatic decisions nobody has looked at, and how many.
    pub left: Vec<(String, u64)>,
    /// Where the last frame drew the picture (with the number) and the slide.
    pub look: Option<Rect>,
    pub slide: Option<Rect>,
}

impl State {
    fn number(&self) -> u64 {
        self.left.iter().map(|l| l.1).sum()
    }

    fn badge_text(&self) -> String {
        if !self.on {
            String::new()
        } else if self.decided_since > 99 {
            "99+".into()
        } else {
            self.decided_since.to_string()
        }
    }

    /// Draws the switch with its right edge at `x1` and says where it begins; `x1` when there is none.
    pub(crate) fn draw(&mut self, controls: &mut Controls, (fs, swash): (&mut FontSystem, &mut SwashCache), (buf, width, height): (&mut [u32], usize, usize), (x1, y0, y1): (f32, f32, f32), s: f32) -> f32 {
        (self.look, self.slide) = (None, None);
        if !self.known {
            return x1;
        }
        let place = switch_place(x1 - 6.0 * s, y0, y1, s, self.on);
        let side = (y1 - y0 - 2.0 * s).max(8.0);
        let number = self.badge_text();
        let words = if number.is_empty() { 0.0 } else { controls.width(fs, &number) + 4.0 * s };
        let x0 = place.track[0] - 6.0 * s - words - side - 6.0 * s;
        let fill = if self.on { 0xFF19_3338 } else { 0xFF16_1F2A };
        controls::fill(buf, width, height, [x0, y0, x1, y1], fill);
        let at = [x0 + 6.0 * s, y0 + s, x0 + 6.0 * s + side, y0 + s + side];
        icons::draw(buf, width, height, Icon::Decides, at, if self.on { SWITCH_ON } else { QUIET }, fill);
        if !number.is_empty() {
            let ink = if self.decided_since > 0 { WAITS } else { Color::rgb(0x9E, 0xAB, 0xBC) };
            controls.text(fs, swash, buf, width, height, at[2] + 4.0 * s, y0 + s, place.track[0] as i32, &number, ink);
        }
        draw_switch(buf, width, height, &place, self.on);
        let (look, slide) = ([x0, y0, place.hit[0], y1], [place.hit[0], y0, x1, y1]);
        controls.target(look, Action::AutoLeft);
        controls.target(slide, Action::AutoDecide(!self.on));
        (self.look, self.slide) = (Some(look), Some(slide));
        x0
    }
}

/// What the line after the header says when the switch was turned: how many of the questions that wait are answered soon, or how many were decided meanwhile.
fn words(on: bool, open: usize, left: u64) -> String {
    match (on, open, left) {
        (true, 0, _) => "Automatic decisions are on: each question is answered as the agent recommends.".into(),
        (true, 1, _) => "Automatic decisions are on: the question that waits is answered in 5 seconds.".into(),
        (true, n, _) => format!("Automatic decisions are on: the {n} questions that wait are answered in 5 seconds."),
        (false, _, 0) => "Automatic decisions are off: questions wait for you.".into(),
        (false, _, 1) => "Automatic decisions are off. 1 was made without you; the picture beside the switch shows it.".into(),
        (false, _, n) => format!("Automatic decisions are off. {n} were made without you; the picture beside the switch shows them."),
    }
}

impl App {
    /// The host's list came: whether it is on, when it started, how many were decided since, and where decisions wait to be looked at.
    pub(crate) fn auto_sync(&mut self, value: &Value) {
        let left = value["left"].as_array().into_iter().flatten().filter_map(|l| Some((l["dir"].as_str()?.to_string(), l["cards"].as_u64()?))).collect();
        let known = value["on"].is_boolean();
        let on = value["on"] == json!(true);
        let since = if on { value["since"].as_i64() } else { None };
        let decided_since = if on { value["decided_since"].as_u64().unwrap_or(0) } else { 0 };
        let next = (known, on, since, decided_since, left);
        let auto = &mut self.ui.auto;
        if next != (auto.known, auto.on, auto.since, auto.decided_since, std::mem::take(&mut auto.left)) {
            self.dirty = true;
        }
        (auto.known, auto.on, auto.since, auto.decided_since, auto.left) = next;
        if let Some(d) = self.dashboard_mut() {
            d.reports.sync_live_auto(on, since, decided_since);
        }
    }

    /// A click on the slide or on the picture beside it; false for any other action.
    pub(crate) fn auto_click(&mut self, action: &Action) -> bool {
        match action {
            Action::AutoDecide(on) => self.auto_turn(*on),
            Action::AutoLeft => self.auto_look(),
            _ => return false,
        }
        self.dirty = true;
        true
    }

    fn auto_turn(&mut self, on: bool) {
        let reply = self.host_call(json!({"op": "decision.auto", "on": on}));
        if reply["ok"] != json!(1) {
            self.ui.flash = Some(format!("Automatic decisions: {}", lico_gui_primitives::words::clause(reply["error"].as_str().unwrap_or("unknown"))));
            return;
        }
        let made = self.ui.auto.decided_since;
        self.ui.auto.on = on;
        if on {
            self.ui.auto.since = reply["since"].as_i64().or_else(|| Some((self.clock_now() as i64) * 1000));
            self.ui.auto.decided_since = reply["decided_since"].as_u64().unwrap_or(0);
        } else {
            self.ui.auto.since = None;
            self.ui.auto.decided_since = 0;
        }
        let (since, decided_since) = (self.ui.auto.since, self.ui.auto.decided_since);
        let refresh_reports = self.dashboard_mut().is_some_and(|d| {
            d.reports.sync_live_auto(on, since, decided_since);
            !d.solo && d.tab < super::numbers_ui::NUMBERS
        });
        self.ui.flash = Some(words(on, self.ui.questions.open.len(), made));
        self.send("{\"op\":\"status\"}");
        if refresh_reports && self.ui.proxy.is_some() {
            self.reports_ask(false);
        }
    }

    /// The decisions nobody has looked at: those of the project in front, else of the first project that has some;
    /// when none are unreviewed, falls back to the current project's Automatic tab in the Dashboard.
    fn auto_look(&mut self) {
        let here = self.project_dir();
        let left = &self.ui.auto.left;
        let of_here = left.iter().find(|l| here.as_ref().is_some_and(|d| std::path::Path::new(d).starts_with(&l.0)));
        if let Some(dir) = of_here.or(left.first()).map(|l| l.0.clone()).or(here) {
            self.dashboard_open(dir, super::dashboard_ui::AUTOMATIC);
        } else {
            self.ui.flash = Some("No automatic decision waits for a look.".into());
        }
    }

    pub(crate) fn auto_json(&self) -> Value {
        let auto = &self.ui.auto;
        let badge = auto.badge_text();
        json!({
            "shown": auto.slide.is_some(),
            "on": auto.on,
            "since": auto.since,
            "decided_since": auto.decided_since,
            "badge": (!badge.is_empty()).then_some(badge),
            "left": auto.number(),
            "picture": auto.look,
            "switch": auto.slide
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/auto_decide_tests.rs"]
mod tests;

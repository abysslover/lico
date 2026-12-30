//! Moving a tab by dragging it (`M29-P18`, the owner's answer to OD-227: the place of a tab is fixed, and the person may move it by drag and drop).
//!
//! A press on a tab selects it, as before, and arms a drag unless the tab is a pinned Bot's. Once the pointer has gone further than a few points the drag is on: a
//! bright bar stands in the gap where the tab would land, and the release asks the host to put the session there (`session.place`), because the order of the tabs
//! is the order of the host's list. The pinned Bots stay the first tabs: a pinned tab is not dragged and nothing lands before one. Esc, or a release away from the
//! strip, leaves every tab where it was, and so does the window losing the focus. While the tab is held over one of the two arrows of a strip too long for the window, the strip moves one tab at a time.

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::App;
use super::tabs::TabItemGeom;

/// How far the pointer goes, in points, before a press on a tab is a drag and no longer a click.
const START: f32 = 6.0;
/// How far above or below the strip, in heights of a tab, the pointer may be and the drag still lands.
const REACH: f32 = 2.0;
/// The strip moves at most one tab in this time while the tab is held over an arrow.
const STEP_EVERY: Duration = Duration::from_millis(350);
/// The colour of the bar and half its width in points.
pub(crate) const MARK: u32 = 0xFF56_B4FF;
pub(crate) const MARK_HALF: f32 = 2.0;
const CALL_SECONDS: u64 = 10;

pub struct TabDrag {
    pub session: String,
    /// where the press was
    pub from: (f32, f32),
    /// the pointer has gone far enough: the drag is on
    pub moving: bool,
    /// where the tab would land now: before the tab of this session, or last (`Some(None)`); `None` while its place would not change
    pub landing: Option<Option<String>>,
    stepped: Option<Instant>,
}

/// Where the dragged tab would land for a pointer at `x`: `Some(Some(id))` before the tab of `id`, `Some(None)` after the last tab, `None` when its place would
/// not change. `order` is every tab, `pinned` how many of the first are pinned Bots, `shown` the tabs on the strip now with their left and right edge.
pub(crate) fn landing(order: &[String], pinned: usize, shown: &[(&str, f32, f32)], dragged: &str, x: f32) -> Option<Option<String>> {
    let place = |id: &str| order.iter().position(|o| o == id);
    let from = place(dragged)?;
    let gap = match shown.iter().find(|(_, x0, x1)| x < (x0 + x1) / 2.0) {
        Some((id, ..)) => place(id)?,
        None => place(shown.last()?.0)? + 1,
    }
    .max(pinned);
    (gap != from && gap != from + 1).then(|| order.get(gap).cloned())
}

/// The x of the bar on the strip as it is drawn now: the middle of the gap before the tab of `before`, or after the last tab that is shown.
pub(crate) fn mark_x(drag: Option<&TabDrag>, shown: &[TabItemGeom], gap: f32) -> Option<f32> {
    let before = drag.filter(|d| d.moving)?.landing.as_ref()?;
    let at = before.as_ref().and_then(|id| shown.iter().find(|t| &t.session == id));
    Some(at.map_or(shown.last()?.rect[2] + gap / 2.0, |t| t.rect[0] - gap / 2.0))
}

/// What the state of the window says of a drag that is on (for the tests and for `lico gui` state readers).
pub(crate) fn state(drag: Option<&TabDrag>, mark: Option<f32>) -> Value {
    drag.filter(|d| d.moving).map_or(Value::Null, |d| json!({"session": d.session, "lands": d.landing.is_some(), "before": d.landing.clone().flatten(), "mark_x": mark}))
}

/// The line shown when the host did not move the tab.
fn words(code: &str) -> String {
    match code {
        "unknown_session" => "Move tab: this tab is gone.".into(),
        _ => "Move tab: it did not work this time. Try again.".into(),
    }
}

impl App {
    /// The person opens a tab that was dismissed: it is a tab again and stands last, as a new tab does, so that no other tab moves (M29-P20, the owner's answer to OD-235). The host
    /// puts the session at the same place of its list when it hears of it; a tab that is open stays where it is, and so does a line of the list when no tabs are shown.
    pub(crate) fn tab_opened_again(&mut self, session: &str) {
        let Some(at) = self.ui.rows.iter().position(|r| r.session == session && r.tab_closed) else { return };
        self.ui.rows[at].tab_closed = false;
        if self.tabs_shown() {
            let row = self.ui.rows.remove(at);
            self.ui.rows.push(row);
        }
    }

    /// A press on the tab of `session`: the drag is armed unless it is the only tab.
    pub(crate) fn tab_drag_arm(&mut self, session: &str, x: f32, y: f32) {
        let drawn = self.ui.tabs_geom.items.iter().any(|t| t.session == session); // the box of the conversations elsewhere names a session that has no tab here (M29-P19)
        self.ui.tab_drag = (drawn && self.ui.numbered.len() > 1).then(|| TabDrag { session: session.into(), from: (x, y), moving: false, landing: None, stepped: None });
    }

    /// The pointer moved: true when the picture changed.
    pub(crate) fn tab_drag_move(&mut self) -> bool {
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let s = self.ui.scale.max(1.0);
        let Some(drag) = self.ui.tab_drag.as_mut() else { return false };
        if !drag.moving && (x - drag.from.0).abs().max((y - drag.from.1).abs()) < START * s {
            return false;
        }
        let started = !std::mem::replace(&mut drag.moving, true);
        let geom = &self.ui.tabs_geom;
        let over = |r: &Option<[f32; 4]>| r.is_some_and(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
        let step = match (over(&geom.prev_rect), over(&geom.next_rect)) {
            (true, _) => -1,
            (_, true) => 1,
            _ => 0,
        };
        let shown: Vec<(&str, f32, f32)> = geom.items.iter().map(|t| (t.session.as_str(), t.rect[0], t.rect[2])).collect();
        let near = geom.items.first().is_some_and(|t| {
            let reach = (t.rect[3] - t.rect[1]) * REACH;
            y >= t.rect[1] - reach && y < t.rect[3] + reach
        });
        let lands = if near && step == 0 { landing(&self.ui.numbered, 0, &shown, &drag.session, x) } else { None };
        let changed = started || lands != drag.landing;
        drag.landing = lands;
        if step != 0 && drag.stepped.is_none_or(|at| at.elapsed() >= STEP_EVERY) {
            drag.stepped = Some(Instant::now());
            self.step_tab_scroll(step);
        }
        changed
    }

    /// The button was let go: what the host is asked, when the tab was dragged to another place. The drag is over either way.
    fn tab_drag_request(&mut self) -> Option<Value> {
        let drag = self.ui.tab_drag.take()?;
        let before = drag.landing.filter(|_| drag.moving)?;
        let mut request = json!({"op": "session.place", "session": drag.session});
        if let Some(before) = before {
            request["before"] = json!(before);
        }
        Some(request)
    }

    /// The tab is put at its new place in the list this window holds, so that it stands there at once; the host's next list says the same.
    fn tab_drag_apply(&mut self, session: &str, before: Option<&str>) {
        let Some(from) = self.ui.rows.iter().position(|r| r.session == session) else { return };
        let row = self.ui.rows.remove(from);
        let at = before.and_then(|b| self.ui.rows.iter().position(|r| r.session == b)).unwrap_or(self.ui.rows.len());
        self.ui.rows.insert(at, row);
        self.refresh_list();
    }

    /// The left button was let go: asks the host asynchronously so the window never blocks.
    pub(crate) fn tab_drag_drop(&mut self) {
        self.dirty |= self.ui.tab_drag.as_ref().is_some_and(|d| d.moving);
        let Some(request) = self.tab_drag_request() else { return };
        let session = request["session"].as_str().unwrap_or("").to_string();
        let before = request["before"].as_str().map(str::to_string);
        let _ = self.spawn_host_call(request, CALL_SECONDS, move |_| super::super::jobs::AsyncJob::TabPlace { session, before });
    }

    pub(crate) fn on_tab_place_done(&mut self, session: String, before: Option<String>, reply: Value) {
        if reply["ok"] != json!(1) {
            self.ui.flash = Some(words(reply["error"].as_str().unwrap_or("unknown")));
            self.dirty = true;
            return;
        }
        self.tab_drag_apply(&session, before.as_deref());
        self.send("{\"op\":\"status\"}");
        self.dirty = true;
    }

    /// Esc while a tab is dragged: every tab stays where it was.
    pub(crate) fn tab_drag_key(&mut self, event: &KeyEvent) -> bool {
        let held = self.ui.tab_drag.as_ref().is_some_and(|d| d.moving) && matches!(&event.logical_key, Key::Named(NamedKey::Escape));
        if held {
            (self.ui.tab_drag, self.dirty) = (None, true);
        }
        held
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/tab_drag_tests.rs"]
mod tests;

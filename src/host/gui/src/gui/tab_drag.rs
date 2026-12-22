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

use super::super::bot_switch;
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

    /// A press on the tab of `session`: the drag is armed, unless the tab is a pinned Bot's or the only one.
    pub(crate) fn tab_drag_arm(&mut self, session: &str, x: f32, y: f32) {
        let pinned = self.ui.rows.iter().any(|r| r.session == session && bot_switch::is_pinned(r));
        let drawn = self.ui.tabs_geom.items.iter().any(|t| t.session == session); // the box of the conversations elsewhere names a session that has no tab here (M29-P19)
        self.ui.tab_drag = (!pinned && drawn && self.ui.numbered.len() > 1).then(|| TabDrag { session: session.into(), from: (x, y), moving: false, landing: None, stepped: None });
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
        let pinned = self.ui.numbered.iter().filter(|id| self.ui.rows.iter().any(|r| &r.session == *id && bot_switch::is_pinned(r))).count();
        let lands = if near && step == 0 { landing(&self.ui.numbered, pinned, &shown, &drag.session, x) } else { None };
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

    /// The left button was let go.
    pub(crate) fn tab_drag_drop(&mut self) {
        self.dirty |= self.ui.tab_drag.as_ref().is_some_and(|d| d.moving);
        let Some(request) = self.tab_drag_request() else { return };
        let reply = self.host_call_within(request.clone(), CALL_SECONDS);
        if reply["ok"] != json!(1) {
            self.ui.flash = Some(words(reply["error"].as_str().unwrap_or("unknown")));
            return;
        }
        self.tab_drag_apply(request["session"].as_str().unwrap_or(""), request["before"].as_str());
        self.send("{\"op\":\"status\"}");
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
mod tests {
    use super::*;
    use crate::gui::scroll_oracle::app;
    use crate::gui::ui::Row;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    /// Four tabs of 100 points with a gap of 3, from x = 300.
    const SHOWN: [(&str, f32, f32); 4] = [("a", 300.0, 400.0), ("b", 403.0, 503.0), ("c", 506.0, 606.0), ("d", 609.0, 709.0)];

    #[test]
    fn a_tab_lands_before_the_tab_whose_middle_the_pointer_has_not_passed_and_its_own_two_gaps_change_nothing() {
        let order = ids(&["a", "b", "c", "d"]);
        let at = |dragged: &str, x: f32| landing(&order, 0, &SHOWN, dragged, x);
        assert_eq!(at("c", 310.0), Some(Some("a".into())), "left of the first middle: the first place");
        assert_eq!(at("c", 360.0), Some(Some("b".into())), "past the middle of a: between a and b");
        assert_eq!(at("c", 452.0), Some(Some("b".into())), "not yet past the middle of b");
        assert_eq!(at("c", 454.0), None, "the gap before itself: nothing would change");
        assert_eq!(at("c", 600.0), None, "the gap after itself: nothing would change");
        assert_eq!(at("c", 660.0), Some(None), "past the middle of the last tab: the last place");
        assert_eq!(at("c", 5_000.0), Some(None), "far to the right is the last place too");
        assert_eq!(at("a", 320.0), None);
        assert_eq!(at("a", 460.0), Some(Some("c".into())), "a tab that goes to the right lands before the tab after the gap");
        assert_eq!(at("d", 700.0), None, "the last tab is last already");
        assert_eq!(at("x", 460.0), None, "a session that is no tab");
        assert_eq!(landing(&order, 0, &[], "a", 460.0), None, "no tab is shown");
    }

    #[test]
    fn nothing_lands_before_a_pinned_bot_and_a_strip_that_shows_a_part_lands_on_the_part_it_shows() {
        let order = ids(&["p1", "p2", "a", "b", "c"]);
        let shown = [("p1", 300.0, 400.0), ("p2", 403.0, 503.0), ("a", 506.0, 606.0), ("b", 609.0, 709.0), ("c", 712.0, 812.0)];
        assert_eq!(landing(&order, 2, &shown, "c", 310.0), Some(Some("a".into())), "over the pinned Bots: the first place after them");
        assert_eq!(landing(&order, 2, &shown, "a", 310.0), None, "the first tab after the pinned ones stays");
        assert_eq!(landing(&order, 2, &shown, "b", 420.0), Some(Some("a".into())));
        let part = [("b", 300.0, 400.0), ("c", 403.0, 503.0)]; // the strip was moved: a, and e after c, are not shown
        let long = ids(&["a", "b", "c", "e"]);
        assert_eq!(landing(&long, 0, &part, "b", 480.0), Some(Some("e".into())), "after the last tab that is shown, not after the last of all");
        assert_eq!(landing(&long, 0, &part, "e", 310.0), Some(Some("b".into())));
    }

    fn strip(a: &mut App) {
        a.ui.rows = ["p", "a", "b", "c"].iter().map(|id| Row { session: id.to_string(), provider: "claude".into(), ..Default::default() }).collect();
        (a.ui.rows[0].bot, a.ui.rows[0].bot_pinned_at) = ("aaaaaaaaaaaa".into(), 10);
        a.refresh_list();
        assert_eq!(a.ui.numbered, ["p", "a", "b", "c"]);
        a.ui.tabs_geom.items = a.ui.numbered.iter().enumerate().map(|(i, id)| TabItemGeom { session: id.clone(), rect: [300.0 + 103.0 * i as f32, 40.0, 400.0 + 103.0 * i as f32, 70.0], ..Default::default() }).collect();
    }

    #[test]
    fn a_press_arms_a_small_move_is_a_click_and_a_release_in_a_gap_asks_the_host_for_that_place() {
        let mut a = app(1.0, false);
        strip(&mut a);
        a.tab_drag_arm("p", 350.0, 55.0);
        assert!(a.ui.tab_drag.is_none(), "a pinned Bot's tab is not dragged");
        a.tab_drag_arm("c", 650.0, 55.0);
        a.ui.mouse = (653.0, 57.0);
        assert!(!a.tab_drag_move() && !a.ui.tab_drag.as_ref().unwrap().moving, "a few points are a click");
        assert_eq!(state(a.ui.tab_drag.as_ref(), None), Value::Null);
        a.ui.mouse = (460.0, 60.0);
        assert!(a.tab_drag_move(), "the drag is on and the bar is drawn");
        assert_eq!(mark_x(a.ui.tab_drag.as_ref(), &a.ui.tabs_geom.items, 3.0), Some(504.5), "the middle of the gap between a and b");
        assert_eq!(state(a.ui.tab_drag.as_ref(), Some(504.5)), json!({"session": "c", "lands": true, "before": "b", "mark_x": 504.5}));
        assert!(!a.tab_drag_move(), "the same gap: nothing to draw again");
        a.ui.mouse = (320.0, 60.0);
        assert!(a.tab_drag_move());
        assert_eq!(mark_x(a.ui.tab_drag.as_ref(), &a.ui.tabs_geom.items, 3.0), Some(401.5), "over the pinned Bot: the gap after it");
        a.ui.mouse = (320.0, 400.0);
        assert!(a.tab_drag_move() && a.ui.tab_drag.as_ref().unwrap().landing.is_none(), "far below the strip nothing lands");
        assert_eq!(mark_x(a.ui.tab_drag.as_ref(), &a.ui.tabs_geom.items, 3.0), None);
        a.ui.mouse = (460.0, 20.0);
        assert!(a.tab_drag_move(), "back near the strip the drag lands again");
        assert_eq!(a.tab_drag_request(), Some(json!({"op": "session.place", "session": "c", "before": "b"})));
        assert!(a.ui.tab_drag.is_none(), "the release ends the drag");
        a.tab_drag_apply("c", Some("b"));
        assert_eq!(a.ui.numbered, ["p", "a", "c", "b"], "the tab stands at its new place at once");
        a.tab_drag_apply("a", None);
        assert_eq!(a.ui.numbered, ["p", "c", "b", "a"], "no session after it: the last place");
    }

    #[test]
    fn a_release_where_nothing_changes_or_before_the_drag_began_asks_nothing_and_the_last_place_names_no_session() {
        let mut a = app(1.0, false);
        strip(&mut a);
        a.tab_drag_arm("b", 550.0, 55.0);
        assert_eq!(a.tab_drag_request(), None, "a click");
        a.tab_drag_arm("b", 550.0, 55.0);
        a.ui.mouse = (590.0, 55.0);
        assert!(a.tab_drag_move(), "the drag is on, though the tab would stay");
        assert_eq!(mark_x(a.ui.tab_drag.as_ref(), &a.ui.tabs_geom.items, 3.0), None, "no bar where nothing would change");
        assert_eq!(a.tab_drag_request(), None);
        a.tab_drag_arm("a", 450.0, 55.0);
        a.ui.mouse = (700.0, 55.0);
        assert!(a.tab_drag_move());
        assert_eq!(mark_x(a.ui.tab_drag.as_ref(), &a.ui.tabs_geom.items, 3.0), Some(710.5), "after the last tab");
        assert_eq!(a.tab_drag_request(), Some(json!({"op": "session.place", "session": "a"})));
        a.ui.rows.truncate(1);
        a.refresh_list();
        a.tab_drag_arm("p", 350.0, 55.0);
        assert!(a.ui.tab_drag.is_none(), "one tab has nowhere to go");
        assert!(words("unknown_session").starts_with("Move tab: ") && !words("host_timeout").contains("host_timeout"));
    }

    #[test]
    fn a_tab_held_over_an_arrow_moves_the_strip_one_tab_and_not_again_at_once() {
        let mut a = app(1.0, false);
        strip(&mut a);
        a.ui.tabs_geom.next_rect = Some([720.0, 40.0, 740.0, 70.0]);
        a.tab_drag_arm("a", 450.0, 55.0);
        a.ui.mouse = (730.0, 55.0);
        a.tab_drag_move();
        assert_eq!(a.ui.tab_scroll, 1, "one tab further");
        assert!(a.ui.tab_drag.as_ref().unwrap().landing.is_none(), "over the arrow nothing lands");
        a.ui.mouse = (731.0, 55.0);
        a.tab_drag_move();
        assert_eq!(a.ui.tab_scroll, 1, "not a tab for every point the pointer moves");
        a.ui_window_event(&winit::event::WindowEvent::Focused(false));
        assert!(a.ui.tab_drag.is_none() && a.tab_drag_request().is_none(), "a window that loses the focus lets the tab go where it was");
    }
}

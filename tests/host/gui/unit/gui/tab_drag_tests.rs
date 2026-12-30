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
    a.refresh_list();
    assert_eq!(a.ui.numbered, ["p", "a", "b", "c"]);
    a.ui.tabs_geom.items = a.ui.numbered.iter().enumerate().map(|(i, id)| TabItemGeom { session: id.clone(), rect: [300.0 + 103.0 * i as f32, 40.0, 400.0 + 103.0 * i as f32, 70.0], ..Default::default() }).collect();
}

#[test]
fn a_press_arms_a_small_move_is_a_click_and_a_release_in_a_gap_asks_the_host_for_that_place() {
    let mut a = app(1.0, false);
    strip(&mut a);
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
    assert_eq!(mark_x(a.ui.tab_drag.as_ref(), &a.ui.tabs_geom.items, 3.0), Some(298.5), "left of the first tab: the leading edge");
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

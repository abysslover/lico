//! The button in front of the title of a screen (`M33-P31`).

use super::super::controls::Action;
use super::super::panel::Step;
use crate::gui::scroll_oracle::app;
use crate::gui::App;

const SIZE: (usize, usize) = (400, 60);

fn step(a: &App) -> Option<Step> {
    a.ui.panel.as_ref().map(|p| p.step)
}

/// Draws the button and gives back the rows of the picture that were written.
fn drawn(a: &mut App) -> Vec<u32> {
    let mut buf = vec![0; SIZE.0 * SIZE.1];
    a.ui.controls.begin(1.0, 14.0);
    a.draw_back(&mut buf, SIZE.0, SIZE.1, 100, 1.0, Some((10.0, 30.0)));
    buf
}

#[test]
fn every_screen_but_the_dashboard_has_the_button_and_room_for_it_before_the_title() {
    let mut a = app(1.0, false);
    assert!(!a.has_back() && a.titled("Lico".into()) == "Lico", "a conversation has none");
    assert!(drawn(&mut a).iter().all(|p| *p == 0) && a.back_json().is_null());
    for s in [Step::Accounts, Step::Actions, Step::NewSession, Step::Keys, Step::About, Step::Files, Step::Services, Step::Choices] {
        a.panel_open(Step::Accounts);
        a.ui.panel.as_mut().unwrap().step = s;
        let buf = drawn(&mut a);
        let r = a.ui.controls.hits.iter().find(|h| h.action == Action::StepBack).map(|h| h.rect).unwrap();
        assert_eq!((r[0], r[1], r[3]), (104.0, 10.0, 30.0));
        let title = a.titled("Title".into()).into_owned();
        assert!(title.ends_with(" Title") && 104.0 + (title.len() - 5) as f32 * a.char_w() >= r[2], "the title begins after the button: {r:?}");
        assert!(buf[20 * SIZE.0 + 105] != 0 && buf[5 * SIZE.0 + 105] == 0 && buf[20 * SIZE.0 + 99] == 0, "drawn in its place and nowhere else");
    }
    a.ui.panel.as_mut().unwrap().step = Step::Dashboard;
    assert!(!a.has_back() && a.titled("Dashboard".into()) == "Dashboard", "it has a cross, and `Back` in a card");
    a.ui.panel.as_mut().unwrap().step = Step::Words;
    assert!(!a.has_back() && a.titled("Search words".into()) == "Search words", "Search has its own tab instead of Back");
}

#[test]
fn a_press_goes_one_step_back_as_esc_does() {
    let mut a = app(1.0, false);
    a.step_back();
    assert_eq!(step(&a), None, "nothing is open: nothing to leave");
    a.panel_open(Step::Accounts);
    let set = |a: &mut App, s: Step| { let p = a.ui.panel.as_mut().unwrap(); (p.step, p.account, p.notice) = (s, "a1".into(), "said".into()); };
    for (from, to) in [(Step::Services, Step::Actions), (Step::AccountRename, Step::Actions), (Step::Actions, Step::Accounts), (Step::Label, Step::Accounts)] {
        set(&mut a, from);
        a.dirty = false;
        a.step_back();
        assert_eq!((step(&a), a.dirty), (Some(to), true));
    }
    for s in [Step::Accounts, Step::Keys, Step::About, Step::Files] {
        a.panel_open(Step::Accounts);
        set(&mut a, s);
        a.step_back();
        assert_eq!(step(&a), None);
    }
}

#[test]
fn the_button_is_lit_under_the_pointer_and_drawn_again_when_that_changes() {
    let mut a = app(1.0, false);
    a.panel_open(Step::Accounts);
    a.ui.mouse = (0.0, 0.0);
    let plain = drawn(&mut a);
    assert!(!a.back_hover_moved());
    a.ui.mouse = (110.0, 20.0);
    assert!(a.back_hover_moved(), "the pointer came onto it");
    let lit = drawn(&mut a);
    assert!(lit != plain && !a.back_hover_moved());
    for off in [(103.0, 20.0), (110.0, 9.0), (110.0, 30.0), (300.0, 20.0)] {
        a.ui.mouse = off;
        assert!(a.back_hover_moved() && drawn(&mut a) == plain, "{off:?}");
        a.ui.mouse = (110.0, 20.0);
        drawn(&mut a);
    }
}

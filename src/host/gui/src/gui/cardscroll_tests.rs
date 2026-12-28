//! Tests of the scrolled decision card (`M33-P36`).
use super::super::dashboard_ui::CardView;
use super::super::panel::Step;
use super::*;

/// A card with a background of `rows` lines and two choices, the second with long words for and against it.
fn long(rows: usize, solo: bool) -> Dashboard {
    let body: String = (1..=rows).map(|n| format!("row {n}.\n")).collect();
    let card = CardView::from_json(&json!({"card": 3, "title": "Which engine?", "state": "open", "asker": "s1", "created_at": 1_000_000, "body": body,
        "options": [{"id": "A", "text": "ARM64 first", "pro": "fast", "con": "slow start"}, {"id": "B", "text": "Metal first", "pro": "p ".repeat(400), "con": format!("{}end", "c ".repeat(400))}], "recommendation": "A. it is measured"}));
    Dashboard { cards: card.into_iter().collect(), expanded: Some(3), solo, ..Dashboard::default() }
}

fn sheet(d: &Dashboard, rows: usize) -> Sheet {
    d.card_sheet(2_000, &|_| "Planner".to_string(), (rows, 100))
}

/// A window with that card, drawn once.
fn window(rows: usize, solo: bool) -> (App, Vec<u32>) {
    let mut a = super::super::scroll_oracle::app(1.0, false);
    a.panel_open(Step::Dashboard);
    a.ui.panel.as_mut().unwrap().dashboard = Some(long(rows, solo));
    let mut buf = vec![0u32; W * H];
    for _ in 0..2 {
        assert!(a.compose(&mut buf, W, H, 0).is_some()); // (the first frame says how many rows there are)
    }
    (a, buf)
}

const W: usize = 1200;
const H: usize = 700;

fn at(a: &App) -> usize {
    a.card_sheet().unwrap().at
}

#[test]
fn every_line_of_a_long_card_is_reached_whole_and_the_note_and_the_buttons_stay_in_sight() {
    for solo in [true, false] {
        let mut d = long(80, solo);
        let most = { let c = sheet(&d, 30); c.total - c.page };
        assert!(most > 0);
        let mut seen = std::collections::BTreeSet::new();
        for scroll in 0..=most + 5 {
            d.scroll = scroll;
            let c = sheet(&d, 30);
            let lines = c.lines();
            assert_eq!(lines.len(), 30);
            assert!(lines.iter().any(|l| l.row == Row::Send) && lines.iter().any(|l| l.look == Look::Note));
            assert!(lines.iter().any(|l| l.row == if solo { Row::PutOff } else { Row::Back }));
            for (i, line) in lines.iter().enumerate() {
                assert_eq!((&c.all[c.whole(i)], c.shown(c.whole(i))), (line, Some(i)));
                seen.insert(c.whole(i));
            }
        }
        let c = sheet(&d, 30);
        assert_eq!((c.at, seen.len()), (most, c.all.len()), "it ends at the end, and nothing is left out");
        let whole: String = c.all.iter().map(|l| l.text.as_str()).collect();
        assert_eq!((whole.matches("p ").count() >= 400, whole.matches("c ").count() >= 399, whole.contains("end"), whole.contains('\u{2026}')), (true, true, true, false), "what speaks for and against is never cut");
    }
}

#[test]
fn a_card_that_fits_has_no_bar_and_a_long_one_has_it_over_the_conversation_and_in_the_dashboard() {
    for solo in [true, false] {
        let (a, _) = window(80, solo);
        let said = a.card_scroll_json();
        assert!(said["track"].is_array() && said["below"].as_u64().unwrap() > 0, "{solo}: {said}");
        let mut a = super::super::scroll_oracle::app(1.0, false);
        a.panel_open(Step::Dashboard);
        let mut d = long(1, solo);
        (d.cards[0].options[1].pro, d.cards[0].options[1].con) = ("p".into(), "c".into());
        a.ui.panel.as_mut().unwrap().dashboard = Some(d);
        let mut buf = vec![0u32; W * H];
        for _ in 0..2 {
            assert!(a.compose(&mut buf, W, H, 0).is_some());
        }
        assert!(a.card_scroll_json()["track"].is_null(), "{solo}: {}", a.card_scroll_json());
    }
}

#[test]
fn the_wheel_the_page_keys_and_the_bar_move_the_text_and_stop_at_its_ends() {
    for solo in [true, false] {
        let (mut a, mut buf) = window(80, solo);
        assert!(a.card_wheel(3) && at(&a) == 0, "it does not go above the beginning");
        assert!(a.card_wheel(-3) && at(&a) == 3);
        a.card_page(true);
        let page = a.card_sheet().unwrap().page;
        assert_eq!(at(&a), 3 + page - 1);
        a.card_page(false);
        assert_eq!(at(&a), 3);
        assert!(a.compose(&mut buf, W, H, 0).is_some());
        let track = a.ui.over.bar.track.unwrap();
        let (x, most) = ((track[0] + track[2]) * 0.5, { let c = a.card_sheet().unwrap(); c.total - c.page });
        assert!(!a.card_bar_press(track[0] - 40.0, track[3] - 2.0), "beside the bar is not the bar");
        assert!(a.card_bar_press(x, track[3] - 1.0) && at(&a) == most, "a press at the lower end goes to the end");
        assert!(a.compose(&mut buf, W, H, 0).is_some());
        assert!(a.card_bar_drag(track[1] - 50.0) && at(&a) == 0, "and the drag follows the pointer to the beginning");
        assert!(a.card_bar_release() && !a.card_bar_drag(track[3]) && at(&a) == 0);
        assert!(a.card_wheel(-100_000) && at(&a) == most);
    }
}

#[test]
fn the_arrows_pass_nothing_unread_and_reach_send() {
    let (mut a, _) = window(80, true);
    let mut moved = vec![at(&a)];
    for _ in 0..400 {
        a.card_arrow(true);
        moved.push(at(&a));
    }
    assert!(moved.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < a.card_sheet().unwrap().page), "never further than what is in sight");
    let c = a.card_sheet().unwrap();
    let focus = a.dashboard_ref().unwrap().focus.unwrap();
    assert_eq!((c.at, &c.all[focus].row), (c.total - c.page, &Row::PutOff), "the last line that can be pressed, with the text at its end");
    for _ in 0..400 {
        a.card_arrow(false);
    }
    assert_eq!((at(&a), a.dashboard_ref().unwrap().focus), (0, None), "and back to the beginning");
}

#[test]
fn a_press_on_a_line_of_a_scrolled_card_is_a_press_on_what_is_seen_there() {
    let (mut a, _) = window(80, true);
    a.card_wheel(-100_000);
    let lines = a.card_sheet().unwrap().lines();
    let line = lines.iter().rposition(|l| l.row == Row::Part("B".into())).expect("the last words of B are in sight at the end");
    assert!(a.dashboard_click(line));
    assert_eq!(a.dashboard_ref().unwrap().chosen.as_deref(), Some("B"));
}

#[test]
fn the_further_lines_of_a_choice_whose_first_line_is_out_of_sight_stand_in_its_box() {
    let mut d = long(3, true);
    let first = sheet(&d, 20);
    let b = first.all.iter().position(|l| l.row == Row::Option("B".into())).unwrap();
    d.scroll = b + 2;
    let c = sheet(&d, 20);
    assert_eq!(c.above().map(|(at, look)| (at, matches!(look, Look::Radio { label, .. } if label.contains("Metal")))), Some((0, true)));
    d.scroll = b;
    assert!(sheet(&d, 20).above().is_none(), "its own first line is in sight");
}

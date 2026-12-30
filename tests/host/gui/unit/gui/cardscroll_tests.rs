//! Tests of the scrolled decision card (`M33-P36`, `M33-P50`).
use super::super::dashboard_ui::CardView;
use super::super::panel::Step;
use super::*;

/// A card with a background of `rows` lines and two choices, the second with `words` words for it and as many against it.
fn card(rows: usize, words: usize, solo: bool) -> Dashboard {
    let body: String = (1..=rows).map(|n| format!("row {n}.\n")).collect();
    let card = CardView::from_json(&json!({"card": 3, "title": "Which engine?", "state": "open", "asker": "s1", "created_at": 1_000_000, "body": body, "if_undecided": "nothing starts",
        "options": [{"id": "A", "text": "ARM64 first", "pro": "fast", "con": "slow start"}, {"id": "B", "text": "Metal first", "pro": "p ".repeat(words), "con": format!("{}end", "c ".repeat(words))}], "recommendation": "A. it is measured"}));
    Dashboard { cards: card.into_iter().collect(), expanded: Some(3), solo, ..Dashboard::default() }
}

fn sheet(d: &Dashboard, rows: usize) -> Sheet {
    d.card_sheet(2_000, &|_| "Planner".to_string(), (rows, 100))
}

const W: usize = 1200;
const H: usize = 700;

fn draw(a: &mut App) {
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
}

/// A window with a card, drawn so often that it knows its rows.
fn window(d: Dashboard) -> App {
    let mut a = super::super::scroll_oracle::app(1.0, false);
    a.panel_open(Step::Dashboard);
    a.ui.panel.as_mut().unwrap().dashboard = Some(d);
    draw(&mut a);
    draw(&mut a);
    a
}

fn at(a: &App) -> [usize; 2] {
    a.card_sheet().unwrap().areas.map(|x| x.at)
}

fn most(a: &App) -> [usize; 2] {
    a.card_sheet().unwrap().areas.map(|x| x.most())
}

fn options(c: &Sheet) -> usize {
    c.lines().iter().filter(|l| matches!(l.row, Row::Option(_))).count()
}

#[test]
fn a_long_background_has_a_height_of_its_own_and_the_choices_and_send_are_there_wherever_it_is() {
    for solo in [true, false] {
        let mut d = card(200, 10, solo);
        let first = sheet(&d, 30);
        let still: Vec<String> = first.lines()[first.first(CHOICES)..].iter().map(|l| l.text.clone()).collect();
        assert!(first.areas[TEXT].page >= 6 && first.areas[TEXT].most() > 100 && first.areas[CHOICES].most() == 0, "{:?}", first.areas);
        for scroll in [0, 1, 70, 100_000] {
            d.scroll = [scroll, 0];
            let c = sheet(&d, 30);
            assert_eq!((c.lines().len(), options(&c), c.areas[TEXT].page), (30, 3, first.areas[TEXT].page), "{scroll}: every choice is in sight and nothing has another height");
            assert_eq!(c.lines()[c.first(CHOICES)..].iter().map(|l| l.text.clone()).collect::<Vec<_>>(), still, "and nothing but the background moves");
            assert!(c.lines().iter().any(|l| l.row == Row::Send) && c.lines().iter().any(|l| l.text.contains("Which engine?")));
        }
    }
}

#[test]
fn every_line_of_a_card_is_reached_whole_also_when_the_choices_alone_are_too_many() {
    for solo in [true, false] {
        let mut d = card(80, 800, solo);
        let most = sheet(&d, 30).areas.map(|a| a.most());
        assert!(most.iter().all(|m| *m > 0), "{most:?}");
        let mut seen = std::collections::BTreeSet::new();
        for scroll in 0..=most[TEXT].max(most[CHOICES]) + 5 {
            d.scroll = [scroll; 2];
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
        assert_eq!((c.areas.map(|a| a.at), seen.len()), (most, c.all.len()), "both end at their end, and nothing is left out");
        let whole: String = c.all.iter().map(|l| l.text.as_str()).collect();
        assert_eq!((whole.matches("p ").count() >= 800, whole.matches("c ").count() >= 799, whole.contains("end"), whole.contains('\u{2026}')), (true, true, true, false), "what speaks for and against is never cut");
    }
}

#[test]
fn a_low_window_still_shows_a_part_of_both_and_a_long_title_is_scrolled_with_the_background() {
    let mut d = card(80, 800, true);
    for rows in 10..40 {
        let c = sheet(&d, rows);
        assert!(c.areas[TEXT].page >= 2 && c.areas[CHOICES].page >= 3, "{rows}: {:?}", c.areas);
    }
    d.cards[0].title = "a long question ".repeat(60);
    let c = sheet(&d, 30);
    assert!(c.lines()[0].text.contains("Planner") && c.all[c.areas[TEXT].from].text.contains("a long question"), "{:?}", c.lines()[0]);
    assert_eq!(c.lines().len(), 30);
}

#[test]
fn a_card_that_fits_has_no_bar_and_a_long_one_has_it_over_the_conversation_and_in_the_dashboard() {
    for solo in [true, false] {
        let said = window(card(80, 1, solo)).card_scroll_json();
        assert!(said["track"].is_array() && said["below"].as_u64().unwrap() > 0 && said["choices"]["track"].is_null(), "{solo}: {said}");
        let said = window(card(80, 800, solo)).card_scroll_json();
        assert!(said["track"].is_array() && said["choices"]["track"].is_array(), "{solo}: {said}");
        let said = window(card(1, 1, solo)).card_scroll_json();
        assert!(said["track"].is_null() && said["choices"]["track"].is_null(), "{solo}: {said}");
    }
}

#[test]
fn the_wheel_and_the_bars_move_the_area_they_are_on_and_the_page_keys_go_through_both() {
    for solo in [true, false] {
        let mut a = window(card(80, 800, solo));
        let [text, choices] = most(&a);
        let y = a.ui.over.choices_top.unwrap() as f64;
        a.ui.mouse = (600.0, y - 40.0);
        assert!(a.card_wheel(3) && at(&a) == [0, 0], "it does not go above the beginning");
        assert!(a.card_wheel(-3) && at(&a) == [3, 0]);
        assert!(a.card_wheel(-100_000) && at(&a) == [text, 0], "and at its end the other one does not begin to move");
        a.ui.mouse = (600.0, y + 10.0);
        assert!(a.card_wheel(-3) && at(&a) == [text, 3]);
        assert!(a.card_wheel(100) && a.card_wheel(3) && at(&a) == [text, 0]);
        for _ in 0..100 {
            a.card_page(true);
        }
        assert_eq!(at(&a), [text, choices]);
        a.card_page(false);
        assert!(at(&a)[TEXT] == text && at(&a)[CHOICES] < choices, "back the same way");
        for _ in 0..100 {
            a.card_page(false);
        }
        assert_eq!(at(&a), [0, 0]);
        draw(&mut a);
        for (k, end) in [(TEXT, [text, 0]), (CHOICES, [0, choices])] {
            let track = a.ui.over.bars[k].track.unwrap();
            assert!(!a.card_bar_press(track[0] - 40.0, track[3] - 2.0), "beside the bar is not the bar");
            assert!(a.card_bar_press(track[0] + 1.0, track[3] - 1.0) && at(&a) == end, "a press at the lower end goes to the end");
            draw(&mut a);
            assert!(a.bars_drag(track[1] - 50.0) && at(&a) == [0, 0], "and the drag follows the pointer to the beginning");
            assert!(a.bars_release() && !a.bars_drag(track[3]) && at(&a) == [0, 0]);
            draw(&mut a);
        }
    }
}

#[test]
fn with_one_area_that_goes_on_the_wheel_moves_it_from_anywhere() {
    for (d, area) in [(card(200, 1, true), TEXT), (card(1, 3_000, true), CHOICES)] {
        let mut a = window(d);
        for y in [150.0, 350.0, 600.0] {
            a.ui.mouse = (600.0, y);
            let before = at(&a);
            a.card_wheel(-3);
            assert_eq!(at(&a)[area], before[area] + 3, "{y}");
        }
    }
}

#[test]
fn the_arrows_go_to_the_choices_at_once_pass_none_unread_and_reach_send() {
    let mut a = window(card(80, 800, true));
    a.card_arrow(true);
    let c = a.card_sheet().unwrap();
    assert_eq!((at(&a), &c.all[a.dashboard_ref().unwrap().focus.unwrap()].row), ([0, 0], &Row::Option("A".into())), "the background does not have to be gone through");
    let mut moved = vec![at(&a)[CHOICES]];
    for _ in 0..400 {
        a.card_arrow(true);
        moved.push(at(&a)[CHOICES]);
    }
    assert!(moved.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < c.areas[CHOICES].page), "never further than what is in sight");
    let c = a.card_sheet().unwrap();
    let focus = a.dashboard_ref().unwrap().focus.unwrap();
    assert_eq!((c.areas[CHOICES].at, &c.all[focus].row), (c.areas[CHOICES].most(), &Row::PutOff), "the last line that can be pressed, with the choices at their end");
    for _ in 0..400 {
        a.card_arrow(false);
    }
    assert_eq!((at(&a), a.dashboard_ref().unwrap().focus), ([0, 0], None), "and back to the beginning");
}

#[test]
fn a_press_on_a_line_of_a_scrolled_card_is_a_press_on_what_is_seen_there() {
    let mut a = window(card(80, 800, true));
    a.dashboard_mut().unwrap().scroll = [usize::MAX; 2];
    draw(&mut a);
    let lines = a.card_sheet().unwrap().lines();
    let line = lines.iter().position(|l| l.row == Row::Part("B".into())).expect("the last words of B are in sight at the end");
    assert!(a.dashboard_click(line));
    assert_eq!(a.dashboard_ref().unwrap().chosen.as_deref(), Some("B"));
}

#[test]
fn the_further_lines_of_a_choice_whose_first_line_is_out_of_sight_stand_in_its_box() {
    let mut d = card(3, 800, true);
    let first = sheet(&d, 25);
    let b = first.all.iter().position(|l| l.row == Row::Option("B".into())).unwrap() - first.areas[CHOICES].from;
    d.scroll = [0, b + 2];
    let c = sheet(&d, 25);
    let begin = c.lines().iter().position(|l| l.row == Row::Part("B".into()));
    assert_eq!(c.above().map(|(at, look)| (Some(at), matches!(look, Look::Radio { label, .. } if label.contains("Metal")))), Some((begin, true)));
    d.scroll = [0, b];
    assert!(sheet(&d, 25).above().is_none(), "its own first line is in sight");
}

//! The pictures of the window of the model and the effort (`M25-P14b`): where the cards and the pictures of the efforts are, that they are painted over the text lines and are targets, and that a window
//! too small keeps the text.

use serde_json::{json, Value};

use super::super::super::super::panel::choices_ui::{Choices, Group, LABEL_LINES};
use super::super::super::super::panel::Step;
use super::super::super::super::scroll_oracle::app;
use super::super::super::super::ui::Row;
use super::*;

const BAND: [f32; 4] = [334.0, 100.0, 1380.0, 700.0];
const LH: f32 = 20.0;
const CW: f32 = 8.5;

fn choices(models: usize, efforts: &[&str], group: Group) -> Choices {
    let list: Vec<Value> = (0..models).map(|i| json!({"id": format!("m{i}"), "name": format!("Model {i}"), "efforts": efforts})).collect();
    let mut c = Choices::asking("session-s0", 1, "claude", group, None);
    c.absorb(&json!({"ok": 1, "ready": true, "busy": false, "model": "m0", "effort": efforts.first(), "models": list, "efforts": efforts}));
    c
}

fn lay(models: usize, efforts: &[&str]) -> Layout {
    layout(BAND, 1.0, LH, CW, &choices(models, efforts, Group::Model).view()).expect("the band holds it")
}

fn inside(r: &[f32; 4], band: &[f32; 4]) -> bool {
    r[0] >= band[0] && r[2] <= band[2] && r[1] >= band[1] && r[3] <= band[3]
}

#[test]
fn four_models_are_two_cards_wide_in_rows_of_two_lines_with_the_label_above_and_the_efforts_under() {
    let l = lay(4, &["low", "medium", "high", "xhigh"]);
    assert_eq!(l.cards.len(), 4);
    assert_eq!(l.model_label[1], BAND[1], "the label is the first line of the band");
    let (a, b, c) = (l.cards[0].1, l.cards[1].1, l.cards[2].1);
    assert_eq!((a[1], b[1]), (BAND[1] + LABEL_LINES as f32 * LH, BAND[1] + LABEL_LINES as f32 * LH), "one row under the label");
    assert!(b[0] > a[2] + 6.0, "two columns with a gap between: {a:?} {b:?}");
    assert_eq!(c[1] - a[1], 2.0 * LH, "a row is two lines");
    assert!(l.cards.iter().all(|(_, r)| inside(r, &BAND) && r[3] - r[1] >= LH && r[2] - r[0] >= 10.0 * CW));
    let widths: Vec<f32> = l.cards.iter().map(|(_, r)| r[2] - r[0]).collect();
    assert!(widths.iter().all(|w| (*w - widths[0]).abs() <= 1.0), "cards of one width: {widths:?}");
    assert!(l.effort_label.unwrap()[1] >= c[3], "the efforts are under the last row of cards");
}

#[test]
fn eleven_models_are_three_columns_and_a_thirteenth_is_on_the_next_page() {
    let l = lay(11, &["low"]);
    assert_eq!(l.cards.len(), 11);
    let columns = l.cards.iter().filter(|(_, r)| r[1] == l.cards[0].1[1]).count();
    assert_eq!(columns, 3, "three cards in the first row");
    assert!(l.cards.iter().map(|(_, r)| r[3]).fold(0.0, f32::max) <= l.effort_label.unwrap()[1], "all the rows are above the efforts' label");
    let paged = layout(BAND, 1.0, LH, CW, &choices(13, &["low"], Group::Model).view()).unwrap();
    assert_eq!(paged.cards.len(), 12, "a page is twelve cards");
}

#[test]
fn the_indexes_in_the_layout_are_the_programs_not_the_pages() {
    let mut c = choices(13, &["low"], Group::Model);
    c.step(12);
    let l = layout(BAND, 1.0, LH, CW, &c.view()).unwrap();
    assert_eq!(l.cards.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [12], "the card of the last model is on the second page and a click on it means model 12");
}

#[test]
fn the_efforts_are_pictures_of_the_wizards_size_in_a_row_left_aligned_under_their_label() {
    let l = lay(3, &["low", "medium", "high"]);
    assert_eq!(l.tiles.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1, 2]);
    let sides: Vec<f32> = l.tiles.iter().map(|(_, r)| r[2] - r[0]).collect();
    assert!(sides.iter().all(|s| (*s - sides[0]).abs() <= 1.0) && sides[0] >= 40.0 && sides[0] <= 112.0, "squares of one size: {sides:?}");
    assert!(l.tiles.iter().all(|(_, r)| ((r[3] - r[1]) - sides[0]).abs() <= 1.0 && inside(r, &BAND)));
    assert!(l.tiles[0].1[1] >= l.effort_label.unwrap()[3], "under the label");
    assert!(l.tiles.windows(2).all(|w| w[1].1[0] - w[0].1[2] > 6.0), "a gap that holds the ring");
}

#[test]
fn a_program_with_no_efforts_has_cards_and_no_label_and_no_pictures_for_them() {
    let l = lay(4, &[]);
    assert!(l.effort_label.is_none() && l.tiles.is_empty());
    assert_eq!(l.cards.len(), 4);
}

#[test]
fn a_window_too_small_for_the_cards_or_the_pictures_shows_the_text() {
    let v = choices(4, &["low", "medium"], Group::Model).view();
    assert!(layout([334.0, 100.0, 1380.0, 130.0], 1.0, LH, CW, &v).is_none(), "no room for the rows");
    assert!(layout([334.0, 100.0, 1380.0, 100.0 + 8.0 * LH], 1.0, LH, CW, &v).is_none(), "room for the cards, not for the pictures under them");
    assert!(layout([334.0, 100.0, 420.0, 700.0], 1.0, LH, CW, &v).is_none(), "a window too narrow for a card");
    assert!(layout(BAND, 1.0, LH, CW, &choices(0, &[], Group::Model).view()).is_none(), "nothing to show");
}

#[test]
fn the_cards_do_not_stretch_over_the_whole_of_a_wide_window() {
    let wide = [334.0, 100.0, 3000.0, 700.0];
    let l = layout(wide, 1.0, LH, CW, &choices(1, &[], Group::Model).view()).unwrap();
    assert!(l.cards[0].1[2] - l.cards[0].1[0] <= 96.0 * CW, "{:?}", l.cards[0]);
}

// painted in a window

const W: usize = 1400;
const H: usize = 900;

fn painted(models: usize, efforts: &[&str]) -> (crate::gui::App, Vec<u32>) {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row { session: "session-s0".into(), provider: "claude".into(), state: "running".into(), generation: 1, ..Default::default() }];
    a.panel_open(Step::Choices);
    a.ui.panel.as_mut().unwrap().choices = Some(choices(models, efforts, Group::Model));
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).expect("a frame");
    (a, buf)
}

fn rect(j: &Value) -> [f32; 4] {
    let v: Vec<f32> = j.as_array().expect("a rectangle").iter().map(|n| n.as_f64().unwrap() as f32).collect();
    [v[0], v[1], v[2], v[3]]
}

#[test]
fn the_window_paints_a_card_for_each_model_and_a_picture_for_each_effort_and_says_where() {
    let (a, buf) = painted(4, &["low", "medium", "high", "xhigh"]);
    let j = a.choices_json();
    assert_eq!(j["pictured"], true, "{j}");
    let cards: Vec<[f32; 4]> = j["models"].as_array().unwrap().iter().map(|m| rect(&m["rect"])).collect();
    let tiles: Vec<[f32; 4]> = j["efforts"].as_array().unwrap().iter().map(|m| rect(&m["rect"])).collect();
    assert_eq!((cards.len(), tiles.len()), (4, 4));
    for r in cards.iter().chain(&tiles) {
        assert!(r[0] > a.effective_list_w(1.0) as f32 && r[2] <= W as f32 && r[3] <= H as f32 && r[2] > r[0] && r[3] > r[1], "{r:?}");
    }
    let px = |r: &[f32; 4], dx: f32, dy: f32| buf[((r[1] + dy) as usize) * W + (r[0] + dx) as usize];
    let first = px(&cards[0], 3.0, 3.0);
    assert!(cards.iter().all(|r| px(r, 3.0, 3.0) != 0), "every card is painted");
    assert_ne!(first, 0, "the card is painted");
    assert_eq!(px(&tiles[1], 3.0, 3.0), px(&tiles[2], 3.0, 3.0), "tiles of the same look");
    assert!(!a.ui.toolbar_geom.choices.is_empty() && a.ui.toolbar_geom.choices.iter().filter(|(n, _, _)| *n == "model").count() == 4);
}

#[test]
fn a_click_on_a_card_and_on_a_picture_is_a_target_of_the_action_that_picks_it() {
    let (a, _) = painted(3, &["low", "medium"]);
    let j = a.choices_json();
    let card = rect(&j["models"][2]["rect"]);
    let tile = rect(&j["efforts"][1]["rect"]);
    let hit = |r: [f32; 4]| a.ui.controls.hits.iter().find(|h| h.rect == r).map(|h| h.action.clone());
    assert_eq!(hit(card), Some(Action::ChoiceModel(2)));
    assert_eq!(hit(tile), Some(Action::ChoiceEffort(1)));
}

#[test]
fn the_current_model_and_effort_and_the_one_the_keys_are_on_are_marked_in_the_dump_and_in_the_pixels() {
    let (a, buf) = painted(3, &["low", "medium"]);
    let j = a.choices_json();
    assert_eq!(j["models"][0]["current"], true);
    assert_eq!(j["models"][0]["focused"], true);
    let (ring, plain) = (rect(&j["models"][0]["rect"]), rect(&j["models"][1]["rect"]));
    // the ring of the card the keys are on is outside its box, in the ring's colour; the other card has none
    assert_eq!(buf[(ring[1] as usize + 4) * W + ring[0] as usize - 1], RING);
    assert_ne!(buf[(plain[1] as usize + 4) * W + plain[0] as usize - 1], RING);
}

#[test]
fn the_card_of_the_model_that_runs_has_the_tick_in_its_right_end_and_no_other_card_has() {
    let (a, buf) = painted(3, &["low", "medium"]);
    let j = a.choices_json();
    let ok_in = |r: [f32; 4]| {
        let side = r[3] - r[1];
        let (x0, x1, y0, y1) = ((r[2] - side) as usize + 3, r[2] as usize - 3, r[1] as usize + 3, r[3] as usize - 3);
        (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| buf[y * W + x] == OK).count()
    };
    assert!(ok_in(rect(&j["models"][0]["rect"])) >= 8, "the tick of the model that runs is drawn in the tick's colour");
    assert_eq!(ok_in(rect(&j["models"][1]["rect"])), 0, "a card of a model that does not run has none");
}

#[test]
fn what_waits_for_the_end_of_the_turn_has_a_frame_of_its_own_colour_and_the_word_next() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row { session: "session-s0".into(), provider: "claude".into(), state: "running".into(), generation: 1, ..Default::default() }];
    a.panel_open(Step::Choices);
    let mut c = choices(3, &["low", "medium"], Group::Model);
    (c.busy, c.next.model, c.next.effort) = (true, Some(c.models[2].id.clone()), Some("medium".into()));
    c.model_at = 0;
    a.ui.panel.as_mut().unwrap().choices = Some(c);
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).unwrap();
    let j = a.choices_json();
    let of = |r: [f32; 4]| (r[1] as usize..r[3] as usize).flat_map(|y| (r[0] as usize..r[2] as usize).map(move |x| (x, y))).filter(|&(x, y)| buf[y * W + x] == NEXT).count();
    let [card, other] = [2, 1].map(|i| of(rect(&j["models"][i]["rect"])));
    let [tile, tile_other] = [1, 0].map(|i| of(rect(&j["efforts"][i]["rect"])));
    assert!(card > 100 && tile > 100, "{card} {tile}");
    assert_eq!((other, tile_other), (0, 0), "only what was chosen");
}

#[test]
fn a_grey_card_and_a_grey_effort_are_painted_grey() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row { session: "session-s0".into(), provider: "claude".into(), state: "running".into(), generation: 1, ..Default::default() }];
    a.panel_open(Step::Choices);
    let mut c = choices(2, &["low"], Group::Model);
    c.ready = false;
    a.ui.panel.as_mut().unwrap().choices = Some(c);
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).unwrap();
    let j = a.choices_json();
    assert!(j["models"].as_array().unwrap().iter().all(|m| m["enabled"] == false) && j["efforts"][0]["enabled"] == false);
    let card = rect(&j["models"][1]["rect"]);
    assert_eq!(buf[(card[1] as usize + 4) * W + card[0] as usize + 4], GREY_FILL);
    let tile = rect(&j["efforts"][0]["rect"]);
    assert_eq!(buf[(tile[1] as usize + 3) * W + tile[0] as usize + 3], GREY_FILL);
}

#[test]
fn the_pictures_go_when_the_window_is_left_and_nothing_is_painted_on_other_screens() {
    let (mut a, _) = painted(3, &["low"]);
    assert_eq!(a.choices_json()["pictured"], true);
    a.panel_close();
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0);
    assert!(a.ui.toolbar_geom.choices.is_empty() && a.choices_json().is_null());
}

#[test]
fn a_window_too_low_for_the_pictures_paints_none_and_the_text_lines_show() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row { session: "session-s0".into(), provider: "claude".into(), state: "running".into(), generation: 1, ..Default::default() }];
    a.panel_open(Step::Choices);
    a.ui.panel.as_mut().unwrap().choices = Some(choices(12, &["low", "medium", "high", "xhigh", "max"], Group::Model));
    let mut buf = vec![0u32; W * 300];
    a.compose(&mut buf, W, 300, 0);
    let j = a.choices_json();
    assert_eq!(j["pictured"], false, "{j}");
    assert!(a.panel_view().unwrap().1[0].starts_with("Model: "), "the text is there");
}

#[test]
fn an_orchestrator_of_agy_has_three_cards_in_one_row_above_the_models_and_each_is_a_target() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row { session: "session-s0".into(), provider: "agy".into(), state: "running".into(), generation: 1, ..Default::default() }];
    a.panel_open(Step::Choices);
    let mut c = Choices::asking("session-s0", 1, "agy", Group::Model, None);
    c.absorb(&json!({
        "ok": 1, "ready": true, "busy": false, "model": "orchestrator-x", "efforts": ["low", "high"],
        "models": [{"id": "orchestrator-x", "name": "Orchestrator", "efforts": []}, {"id": "neon", "name": "Neon", "efforts": ["low", "high"]}],
        "roles": {"planner": "neon-low", "executor": null, "values": ["neon-low", "neon-high"]},
    }));
    a.ui.panel.as_mut().unwrap().choices = Some(c);
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).expect("a frame");
    let j = a.choices_json();
    let whos: Vec<[f32; 4]> = j["whos"].as_array().unwrap().iter().map(|w| rect(&w["rect"])).collect();
    assert_eq!(whos.len(), 3, "{j}");
    assert!(whos.windows(2).all(|w| w[0][1] == w[1][1] && w[0][2] < w[1][0]), "one row, left to right: {whos:?}");
    assert!(whos[0][3] <= rect(&j["models"][0]["rect"])[1], "the row is above the cards of the models");
    assert_eq!((&j["whos"][0]["shown"], &j["whos"][1]["on"], &j["whos"][2]["on"]), (&json!(true), &json!("Neon, low"), &json!("the program's own choice")));
    let hit = |r: [f32; 4]| a.ui.controls.hits.iter().find(|h| h.rect == r).map(|h| h.action.clone());
    assert_eq!(hit(whos[1]), Some(Action::ChoiceWho(1)));
    assert_ne!(buf[(whos[0][1] as usize + 1) * W + whos[0][0] as usize + 1], buf[(whos[1][1] as usize + 1) * W + whos[1][0] as usize + 1], "the one the rows show has its own edge");
}

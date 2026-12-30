use super::*;

#[test]
fn boxes_are_left_aligned_with_a_gap_and_a_little_air_above_and_below() {
    let r = box_rects(&[60.0, 80.0], (100.0, 400.0), (50.0, 68.0), 1.0);
    assert_eq!(r, vec![[100.0, 51.0, 160.0, 67.0], [168.0, 51.0, 248.0, 67.0]]);
    let twice = box_rects(&[60.0], (100.0, 400.0), (50.0, 86.0), 2.0);
    assert_eq!(twice, vec![[100.0, 52.0, 160.0, 84.0]], "the air grows with the scale");
}

#[test]
fn a_box_that_would_end_beyond_the_edge_and_every_one_after_it_is_left_out() {
    let r = box_rects(&[100.0, 100.0, 10.0], (0.0, 215.0), (0.0, 20.0), 1.0);
    assert_eq!(r.len(), 2, "both of the first two fit and the third, which would end at 226, does not: {r:?}");
    let r = box_rects(&[100.0, 200.0, 10.0], (0.0, 215.0), (0.0, 20.0), 1.0);
    assert_eq!(r.len(), 1, "the second does not fit, so the third, which would, is not drawn either: the order stays the order of the row");
    assert!(box_rects(&[300.0], (0.0, 215.0), (0.0, 20.0), 1.0).is_empty());
    assert_eq!(box_rects(&[100.0, 107.0], (0.0, 215.0), (0.0, 20.0), 1.0).len(), 2, "a box that ends exactly at the edge is kept");
}

#[test]
fn every_name_a_box_may_carry_is_an_icon_and_an_unknown_one_is_none() {
    for name in ["claude", "codex", "local", "plus", "account", "back", "forward", "reload"] {
        assert_eq!(icon_of(name).map(Icon::name), Some(name), "{name}");
    }
    assert!(icon_of("folder").is_none());
}

#[test]
fn chip_window_keeps_overflowing_chosen_index_inside_the_visible_span() {
    let widths = vec![90.0; 20];
    let win = chip_window(&widths, Some(13), (100.0, 420.0), (10.0, 28.0), 1.0);
    assert!(win.iter().any(|(idx, _)| *idx == 13), "index 13 must stay visible: {win:?}");
    assert!(win.len() >= 2 && win.len() < 20, "shows a bounded neighbor window: {win:?}");
    assert!(win.windows(2).all(|w| w[0].0 + 1 == w[1].0), "window stays contiguous: {win:?}");
    assert!(win.iter().all(|(_, r)| r[0] >= 100.0 && r[2] <= 420.0), "all rects fit inside span: {win:?}");
}

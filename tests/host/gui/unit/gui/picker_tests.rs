use super::*;

const BG: u32 = 0xFF00_0000;

#[test]
fn three_squares_of_one_size_left_aligned_with_a_gap_and_inside_the_room() {
    let region = [334.0, 100.0, 900.0, 208.0];
    let r = tile_rects(region, 1.0, 3);
    assert_eq!(r.len(), 3);
    let sides: Vec<f32> = r.iter().map(|q| q[2] - q[0]).collect();
    assert!(sides.iter().all(|w| (*w - sides[0]).abs() < 1.0) && r.iter().all(|q| ((q[3] - q[1]) - sides[0]).abs() < 1.0), "squares of one size: {r:?}");
    assert!(sides[0] <= 112.0 && sides[0] >= 96.0, "as tall as the room lets them be: {}", sides[0]);
    assert!(r[0][0] >= region[0] && r[2][2] <= region[2] && r[0][1] >= region[1] && r[0][3] <= region[3], "inside the room: {r:?}");
    let gaps = [r[1][0] - r[0][2], r[2][0] - r[1][2]];
    assert!(gaps[0] > 6.0 && (gaps[0] - gaps[1]).abs() < 1.5, "a gap that holds the focus ring: {gaps:?}");
}

#[test]
fn four_squares_of_one_size_fit_the_room_the_window_gives_them_with_a_gap_between() {
    let region = [334.0, 100.0, 900.0, 208.0];
    let r = tile_rects(region, 1.0, 4);
    assert_eq!(r.len(), 4, "the four icons of the first step (OD-226 B)");
    let sides: Vec<f32> = r.iter().map(|q| q[2] - q[0]).collect();
    assert!(sides.iter().all(|w| (*w - sides[0]).abs() <= 1.0) && sides[0] >= 40.0, "squares of one size, to the pixel: {sides:?}");
    assert!(r[0][0] >= region[0] && r[3][2] <= region[2], "inside the room: {r:?}");
    assert!(r.windows(2).all(|w| w[1][0] - w[0][2] > 6.0), "a gap that holds the focus ring: {r:?}");
}

#[test]
fn a_taller_room_does_not_make_them_bigger_than_112_and_a_narrow_one_makes_them_smaller() {
    let tall = tile_rects([0.0, 0.0, 2000.0, 900.0], 1.0, 3);
    assert!((tall[0][2] - tall[0][0] - 112.0).abs() < 1.0);
    let narrow = tile_rects([0.0, 0.0, 240.0, 300.0], 1.0, 3);
    assert!(narrow[2][2] <= 240.0 && narrow[0][2] - narrow[0][0] < 112.0, "{narrow:?}");
    let scaled = tile_rects([0.0, 0.0, 2000.0, 900.0], 2.0, 3);
    assert!((scaled[0][2] - scaled[0][0] - 224.0).abs() < 1.0, "twice the pixels at twice the scale");
}

#[test]
fn a_room_that_cannot_hold_them_holds_none() {
    assert!(tile_rects([0.0, 0.0, 600.0, 30.0], 1.0, 3).is_empty());
    assert!(tile_rects([0.0, 0.0, 60.0, 300.0], 1.0, 3).is_empty());
}

fn drawn(looks: &[Look]) -> (Vec<u32>, Vec<[f32; 4]>) {
    let mut buf = vec![BG; 600 * 200];
    let rects = tile_rects([10.0, 10.0, 590.0, 190.0], 1.0, looks.len());
    draw_tiles(&mut buf, 600, 200, 1.0, &rects, looks);
    (buf, rects)
}

fn look(icon: Icon, enabled: bool, focused: bool, hovered: bool) -> Look {
    Look { icon, enabled, focused, hovered }
}

#[test]
fn a_tile_is_lit_when_the_pointer_or_the_keys_are_on_it_grey_when_it_cannot_be_chosen_and_the_focus_has_a_ring() {
    let (buf, r) = drawn(&[look(Icon::Claude, true, true, false), look(Icon::Codex, true, false, true), look(Icon::Local, true, false, false)]);
    let corner = |i: usize| buf[(r[i][1] as usize + 2) * 600 + r[i][0] as usize + 2];
    assert_eq!((corner(0), corner(1), corner(2)), (LIT, LIT, FILL));
    let just_outside = |i: usize| buf[(r[i][1] as usize + 20) * 600 + r[i][0] as usize - 1];
    assert_eq!((just_outside(0), just_outside(1)), (RING, BG), "only the focus has a ring");
    let (grey, g) = drawn(&[look(Icon::Claude, false, false, true), look(Icon::Codex, true, false, false)]);
    assert_eq!(grey[(g[0][1] as usize + 2) * 600 + g[0][0] as usize + 2], GREY_FILL, "grey stays grey under the pointer");
    let ink_in = |buf: &[u32], q: [f32; 4], col: u32| (q[1] as usize..q[3] as usize).any(|y| (q[0] as usize..q[2] as usize).any(|x| buf[y * 600 + x] == col));
    assert!(ink_in(&grey, g[0], GREY_INK) && !ink_in(&grey, g[0], INK), "the icon of a grey tile is dim");
    assert!(ink_in(&grey, g[1], INK), "the icon of a tile that can be chosen is not");
}

#[test]
fn each_tile_holds_its_own_picture() {
    let (buf, r) = drawn(&[look(Icon::Claude, true, false, false), look(Icon::Codex, true, false, false), look(Icon::Local, true, false, false)]);
    let crop = |q: [f32; 4]| -> Vec<u32> { (q[1] as usize..q[3] as usize).flat_map(|y| (q[0] as usize..q[2] as usize).map(move |x| (y, x))).map(|(y, x)| buf[y * 600 + x]).collect() };
    let (a, b, c) = (crop(r[0]), crop(r[1]), crop(r[2]));
    assert!(a != b && b != c && a != c);
    assert!(a.iter().any(|p| *p == INK) && b.iter().any(|p| *p == INK) && c.iter().any(|p| *p == INK));
}

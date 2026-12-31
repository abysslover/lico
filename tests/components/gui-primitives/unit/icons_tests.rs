use super::*;

const BG: u32 = 0xFF00_0000;
const INK: u32 = 0xFFFF_FFFF;
const BTN: u32 = 0xFF23_2E3E;

/// The icon in a button 24 pixels smaller than a square canvas of `n`: the canvas, and the button's rectangle.
fn canvas_n(icon: Icon, n: usize) -> (Vec<u32>, Rect) {
    let mut buf = vec![BG; n * n];
    let r = [12.0, 12.0, (n - 12) as f32, (n - 12) as f32];
    fill(&mut buf, n, n, r, BTN);
    draw(&mut buf, n, n, icon, r, INK, BTN);
    (buf, r)
}

/// The icon in a 40x40 button inside a 64x64 canvas.
fn canvas(icon: Icon) -> (Vec<u32>, Rect) {
    canvas_n(icon, 64)
}

fn inked_n(buf: &[u32], n: usize) -> Vec<(usize, usize)> {
    (0..n).flat_map(|y| (0..n).map(move |x| (x, y))).filter(|&(x, y)| buf[y * n + x] == INK).collect()
}

fn inked(buf: &[u32]) -> Vec<(usize, usize)> {
    inked_n(buf, 64)
}

/// How many separate pieces of ink the icon is (4-connected).
fn pieces(buf: &[u32], n: usize) -> usize {
    let mut seen = vec![false; n * n];
    let mut count = 0;
    for start in 0..n * n {
        if buf[start] != INK || seen[start] {
            continue;
        }
        count += 1;
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % n, i / n);
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < n && ny < n && buf[ny * n + nx] == INK && !seen[ny * n + nx] {
                    seen[ny * n + nx] = true;
                    stack.push(ny * n + nx);
                }
            }
        }
    }
    count
}

#[test]
fn every_icon_inks_pixels_inside_its_button_and_never_outside_it() {
    for icon in Icon::ALL {
        let (buf, r) = canvas(icon);
        let px = inked(&buf);
        assert!(px.len() > 60, "{icon:?} draws something: {}", px.len());
        assert!(px.iter().all(|&(x, y)| (x as f32) >= r[0] && (x as f32) < r[2] && (y as f32) >= r[1] && (y as f32) < r[3]), "{icon:?} stays inside the button");
        assert!(buf[..64 * 12].iter().all(|&c| c == BG), "{icon:?}: nothing above the button");
    }
}

#[test]
fn the_icons_are_all_different_pictures_and_have_different_names() {
    let pictures: Vec<Vec<u32>> = Icon::ALL.iter().map(|&i| canvas(i).0).collect();
    for a in 0..pictures.len() {
        for b in a + 1..pictures.len() {
            assert!(pictures[a] != pictures[b], "{:?} and {:?} are one picture", Icon::ALL[a], Icon::ALL[b]);
        }
    }
    let mut names: Vec<&str> = Icon::ALL.iter().map(|i| i.name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), Icon::ALL.len());
}

#[test]
fn the_level_icon_is_as_many_bars_as_it_is_told_the_lit_ones_solid_and_the_rest_hollow_and_the_last_as_tall_as_the_box() {
    for (lit, of) in [(1u8, 4u8), (2, 4), (4, 4), (3, 5), (1, 1)] {
        let (buf, _) = canvas(Icon::Level(lit, of));
        assert_eq!(pieces(&buf, 64), of as usize, "{lit} of {of}: one piece of ink for each bar, lit or hollow");
    }
    let (few, _) = canvas(Icon::Level(1, 4));
    let (many, _) = canvas(Icon::Level(4, 4));
    assert!(inked(&many).len() > inked(&few).len() + 50, "a solid bar is more ink than a hollow one: {} against {}", inked(&many).len(), inked(&few).len());
    let (steps, _) = canvas(Icon::Level(2, 4));
    let px = inked(&steps);
    let (left, right) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap());
    let (top, bottom) = (px.iter().map(|p| p.1).min().unwrap(), px.iter().map(|p| p.1).max().unwrap());
    let tall = |x: usize| {
        let ys: Vec<usize> = px.iter().filter(|p| p.0 == x).map(|p| p.1).collect();
        ys.iter().max().unwrap() - ys.iter().min().unwrap() + 1
    };
    assert_eq!(tall(right), bottom - top + 1, "the last bar is the whole height of the picture");
    assert!(tall(right) >= 3 * tall(left), "and the first is a quarter of it: {} against {}", tall(left), tall(right));
    assert!(px.iter().filter(|p| p.0 == right).all(|p| p.1 <= bottom) && px.iter().filter(|p| p.0 == left).map(|p| p.1).max() == Some(bottom), "all the bars stand on one baseline");
    let bars = |lit: u8| {
        let (b, _) = canvas(Icon::Level(lit, 4));
        (0..64).filter(|&x| (0..64).any(|y| b[y * 64 + x] == INK)).count()
    };
    assert_eq!(bars(1), bars(4), "lit or hollow, the bars stand where they stood");
    for lit in 1..=4u8 {
        let (b, _) = canvas_n(Icon::Level(lit, 4), 128);
        assert_eq!(holes(&b, 128), 4 - lit as usize, "{lit} lit of 4: each bar that is not lit is a frame with the button's colour inside, a lit one is solid");
    }
    let (clamped, _) = canvas(Icon::Level(3, 200));
    assert_eq!(pieces(&clamped, 64), 8, "more than eight bars are eight");
}

#[test]
fn the_plus_and_the_bot_are_centred_and_the_plus_is_a_cross() {
    let (plus, _) = canvas(Icon::Plus);
    let px = inked(&plus);
    let (min_x, max_x) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap());
    let (min_y, max_y) = (px.iter().map(|p| p.1).min().unwrap(), px.iter().map(|p| p.1).max().unwrap());
    assert!((min_x + max_x).abs_diff(64) <= 2 && (min_y + max_y).abs_diff(64) <= 2, "centred at 32,32: x {min_x}..{max_x}, y {min_y}..{max_y}");
    assert!(px.contains(&(32, 22)) && px.contains(&(32, 41)) && px.contains(&(22, 32)) && px.contains(&(41, 32)), "four arms");
    assert!(!px.contains(&(24, 24)) && !px.contains(&(40, 40)), "and a cross, not a square");
    let (bot, _) = canvas(Icon::Bot);
    let bp = inked(&bot);
    let (bmin, bmax) = (bp.iter().map(|p| p.0).min().unwrap(), bp.iter().map(|p| p.0).max().unwrap());
    assert!((bmin + bmax).abs_diff(64) <= 2, "the bot is centred: {bmin}..{bmax}");
}

/// The pieces of the button's colour that the ink shuts in (4-connected): what is cut out of a picture, as the eyes of a face.
fn holes(buf: &[u32], n: usize) -> usize {
    let mut seen = vec![false; n * n];
    let flood = |start: usize, seen: &mut Vec<bool>| {
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % n, i / n);
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < n && ny < n && buf[ny * n + nx] != INK && !seen[ny * n + nx] {
                    seen[ny * n + nx] = true;
                    stack.push(ny * n + nx);
                }
            }
        }
    };
    flood(0, &mut seen); // the outside: the corner of the canvas
    let mut count = 0;
    for start in 0..n * n {
        if buf[start] != INK && !seen[start] {
            count += 1;
            flood(start, &mut seen);
        }
    }
    count
}

#[test]
fn the_bot_is_one_head_with_an_antenna_two_eyes_and_a_mouth_cut_out_of_it() {
    // the owner's words of 2026-11-26: a robot, not a house; one piece of ink, and the three things cut out of it in the button's colour
    let (buf, _) = canvas_n(Icon::Bot, 128);
    assert_eq!(pieces(&buf, 128), 1, "the antenna, the ears and the head are one piece");
    assert_eq!(holes(&buf, 128), 3, "two eyes and a mouth");
    let rows: Vec<usize> = (0..128).filter(|&y| (0..128).any(|x| buf[y * 128 + x] == INK)).collect();
    let width = |y: usize| (0..128).filter(|&x| buf[y * 128 + x] == INK).count();
    let (top, widest) = (width(rows[0]), rows.iter().map(|&y| width(y)).max().unwrap());
    assert!(top * 3 < widest, "the antenna is a narrow tip over a wide head: {top} against {widest}");
    assert!(widest >= width(*rows.last().unwrap()) + 8, "an ear on each side sticks out of the head: {widest} against {}", width(*rows.last().unwrap()));
    let inked: Vec<(usize, usize)> = inked_n(&buf, 128);
    let (min_y, max_y) = (inked.iter().map(|p| p.1).min().unwrap(), inked.iter().map(|p| p.1).max().unwrap());
    assert!(max_y - min_y + 1 >= 56, "it fills the size of the other pictures: {min_y}..{max_y}");
}

#[test]
fn every_icon_is_centred_in_its_button() {
    for icon in Icon::ALL {
        let (buf, _) = canvas(icon);
        let px = inked(&buf);
        let (min_x, max_x) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap());
        let (min_y, max_y) = (px.iter().map(|p| p.1).min().unwrap(), px.iter().map(|p| p.1).max().unwrap());
        assert!((min_x + max_x).abs_diff(63) <= 3, "{icon:?} is centred across: {min_x}..{max_x}");
        assert!((min_y + max_y).abs_diff(63) <= 4, "{icon:?} is centred down: {min_y}..{max_y}");
    }
}

#[test]
fn the_person_is_a_head_over_wider_shoulders_with_a_gap_between() {
    let (buf, _) = canvas_n(Icon::Account, 96);
    let rows: Vec<usize> = (0..96).filter(|&y| (0..96).any(|x| buf[y * 96 + x] == INK)).collect();
    let (top, bottom) = (rows[0], *rows.last().unwrap());
    let gap = (top..=bottom).find(|y| !rows.contains(y)).expect("a row of the button's colour between the head and the shoulders");
    let width = |ys: std::ops::Range<usize>| ys.map(|y| (0..96).filter(|&x| buf[y * 96 + x] == INK).count()).max().unwrap();
    assert!(width(top..gap) < width(gap..bottom + 1), "the head ({}) is narrower than the shoulders ({})", width(top..gap), width(gap..bottom + 1));
    assert_eq!(pieces(&buf, 96), 2, "a head and shoulders, two pieces");
}

#[test]
fn the_pictures_have_the_pieces_they_are_made_of() {
    // at a size the pieces can be told apart: the code brackets are a `<`, a slash and a `>`
    let want = [(Icon::Plus, 1), (Icon::Bot, 1), (Icon::Browser, 1), (Icon::Account, 2), (Icon::Claude, 1), (Icon::Codex, 3), (Icon::Local, 1), (Icon::Terminal, 1), (Icon::Agy, 2), (Icon::Back, 1), (Icon::Forward, 1), (Icon::Reload, 1), (Icon::Moon, 1), (Icon::Sun, 9), (Icon::Auto, 1), (Icon::ChatOnly, 1), (Icon::ChatDetail, 3), (Icon::ChatEvents, 1)];
    for (icon, n) in want {
        let (buf, _) = canvas_n(icon, 128);
        assert_eq!(pieces(&buf, 128), n, "{icon:?}");
    }
}

#[test]
fn chat_detail_adds_interior_lines_inside_the_chat_only_speech_bubble() {
    let (only, _) = canvas_n(Icon::ChatOnly, 128);
    let (detail, _) = canvas_n(Icon::ChatDetail, 128);
    assert_eq!([Icon::ChatOnly.name(), Icon::ChatDetail.name()], ["chat_only", "chat_detail"]);
    assert_eq!(holes(&only, 128), 1, "hollow speech bubble");
    assert!(inked_n(&detail, 128).len() > inked_n(&only, 128).len() + 60);
}

#[test]
fn the_bubble_of_the_internal_events_is_solid_with_a_line_in_brackets_cut_out_and_is_told_from_the_two_of_the_chat_view() {
    assert_eq!(Icon::ChatEvents.name(), "chat_events");
    let (events, _) = canvas_n(Icon::ChatEvents, 128);
    assert_eq!(holes(&events, 128), 3, "two brackets and the line between them");
    for n in [49, 56, 64, 128] {
        // from the smallest button of a narrow row (25 pixels) up
        let ink = |icon: Icon| inked_n(&canvas_n(icon, n).0, n).len();
        let (events, only, detail) = (ink(Icon::ChatEvents), ink(Icon::ChatOnly), ink(Icon::ChatDetail));
        assert!(events * 10 > only * 12 && events > detail, "a button of {}: {events} against {only} and {detail}", n - 24);
    }
}

#[test]
fn the_chip_has_pins_on_all_four_sides_and_the_spark_reaches_all_four_edges() {
    // the picture's box is the full side (58 of a 104 button) only when the pins (or the rays) reach out to it
    for icon in [Icon::Local, Icon::Claude] {
        let (buf, _) = canvas_n(icon, 128);
        let px = inked_n(&buf, 128);
        let (min_x, max_x) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap());
        let (min_y, max_y) = (px.iter().map(|p| p.1).min().unwrap(), px.iter().map(|p| p.1).max().unwrap());
        assert!(max_x - min_x + 1 >= 56 && max_y - min_y + 1 >= 56, "{icon:?} reaches out: x {min_x}..{max_x}, y {min_y}..{max_y}");
    }
}

#[test]
fn the_three_programs_a_terminal_can_name_have_their_pictures_and_no_other_word_has_one() {
    assert_eq!([Icon::of_agent("claude"), Icon::of_agent("codex"), Icon::of_agent("agy")], [Some(Icon::Claude), Some(Icon::Codex), Some(Icon::Agy)]);
    for other in ["", "vim", "Claude", "local", "terminal"] {
        assert_eq!(Icon::of_agent(other), None, "{other}");
    }
}

#[test]
fn the_agy_picture_is_an_upward_chevron_over_a_dot_that_fills_the_box() {
    let (buf, _) = canvas_n(Icon::Agy, 128);
    let px = inked_n(&buf, 128);
    let (min_x, max_x) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap());
    let (min_y, max_y) = (px.iter().map(|p| p.1).min().unwrap(), px.iter().map(|p| p.1).max().unwrap());
    assert!(max_x - min_x + 1 >= 56 && max_y - min_y + 1 >= 56, "it reaches out like the others: x {min_x}..{max_x}, y {min_y}..{max_y}");
    let row = |y: usize| (0..128).filter(|&x| buf[y * 128 + x] == INK).collect::<Vec<usize>>();
    // the apex is one narrow place at the top and in the middle; the feet are far apart, lower; the dot is the last rows, in the middle
    let top = row(min_y);
    assert!(!top.is_empty() && top.iter().all(|&x| (50..78).contains(&x)), "the apex is in the middle: {top:?}");
    let feet = row(min_y + (max_y - min_y) * 55 / 100);
    assert!(feet.iter().min().copied().unwrap() < 50 && feet.iter().max().copied().unwrap() > 78, "the two arms are apart lower down: {feet:?}");
    let last = row(max_y);
    assert!(!last.is_empty() && last.iter().all(|&x| (50..78).contains(&x)), "the dot is in the middle: {last:?}");
    // a clear row between the chevron and the dot (two pieces)
    assert!((min_y..=max_y).any(|y| row(y).is_empty()), "a gap between the chevron and the dot");
}

#[test]
fn back_and_forward_point_opposite_ways_and_reload_leaves_its_gap_on_the_right() {
    let tip_rows = |icon: Icon, left: bool| {
        let (buf, _) = canvas_n(icon, 128);
        let px = inked_n(&buf, 128);
        let edge = if left { px.iter().map(|p| p.0).min().unwrap() } else { px.iter().map(|p| p.0).max().unwrap() };
        let ys: Vec<usize> = px.iter().filter(|p| p.0 <= edge + 1 && left || p.0 + 1 >= edge && !left).map(|p| p.1).collect();
        (ys.iter().sum::<usize>() as f32 / ys.len() as f32, ys.iter().min().copied().unwrap(), ys.iter().max().copied().unwrap())
    };
    let (mid_back, lo_b, hi_b) = tip_rows(Icon::Back, true);
    let (mid_fwd, lo_f, hi_f) = tip_rows(Icon::Forward, false);
    assert!((mid_back - 63.5).abs() <= 3.0 && (mid_fwd - 63.5).abs() <= 3.0, "the tip is on the middle row: {mid_back} {mid_fwd}");
    assert!(hi_b - lo_b <= 12 && hi_f - lo_f <= 12, "the tip is a point, not the whole height: {lo_b}..{hi_b} {lo_f}..{hi_f}");
    // the chevron `<` has its open side to the right: ink at the left of the middle row, none at the right end of it
    let (back, _) = canvas_n(Icon::Back, 128);
    let row = |buf: &[u32], y: usize| (0..128).filter(|&x| buf[y * 128 + x] == INK).collect::<Vec<usize>>();
    let mid = row(&back, 63);
    assert!(!mid.is_empty() && mid.iter().all(|&x| x < 64), "the tip of `<` is left of the middle: {mid:?}");
    let (fwd, _) = canvas_n(Icon::Forward, 128);
    assert!(row(&fwd, 63).iter().all(|&x| x >= 64), "the tip of `>` is right of the middle");
    // the reload arc: ink on the left, the top and the bottom of the circle, a gap on the right above the arrowhead (the circle there, 30 degrees up, is not drawn)
    let (reload, _) = canvas_n(Icon::Reload, 128);
    let high = row(&reload, 52);
    assert!(!high.is_empty() && high.iter().all(|&x| x < 64), "the gap is on the right: {high:?}");
    assert!(row(&reload, 41).iter().any(|&x| (56..72).contains(&x)), "the arc passes over the top");
    assert!(pieces(&reload, 128) == 1, "the arc and its arrowhead are one piece");
}

#[test]
fn the_moon_is_a_crescent_the_sun_a_disc_with_eight_rays_and_the_auto_picture_a_half_solid_disc() {
    let row = |buf: &[u32], y: usize| (0..128).filter(|&x| buf[y * 128 + x] == INK).collect::<Vec<usize>>();
    let col = |buf: &[u32], x: usize| (0..128).filter(|&y| buf[y * 128 + x] == INK).collect::<Vec<usize>>();
    // the moon: its tips are at the top and the bottom, its belly is on the left, and the middle row is a bar at the left only (the right is cut away)
    let (moon, _) = canvas_n(Icon::Moon, 128);
    let mid = row(&moon, 64);
    assert!(!mid.is_empty() && mid.iter().all(|&x| x < 64), "the crescent's belly is at the left of the middle row: {mid:?}");
    let px = inked_n(&moon, 128);
    let (min_y, max_y) = (px.iter().map(|p| p.1).min().unwrap(), px.iter().map(|p| p.1).max().unwrap());
    assert!(max_y - min_y + 1 >= 52, "the tips reach the top and the bottom of the box: {min_y}..{max_y}");
    assert!(row(&moon, min_y + 1).iter().all(|&x| x > 64 - 16) && !row(&moon, min_y + 1).is_empty(), "the upper tip is near the middle");
    let (min_x, max_x) = (px.iter().map(|p| p.0).min().unwrap(), px.iter().map(|p| p.0).max().unwrap());
    assert!((min_x + max_x).abs_diff(128) <= 4, "the crescent as a whole is in the middle of the box, not hung on the left: {min_x}..{max_x}");
    // the sun: a disc in the middle, a ray up, down, left and right and one in each corner, and clear ground between the disc and the rays
    let (sun, _) = canvas_n(Icon::Sun, 128);
    assert!(sun[64 * 128 + 64] == INK, "the disc");
    for (x, y) in [(64usize, 36usize), (64, 92), (36, 64), (92, 64), (44, 44), (84, 44), (44, 84), (84, 84)] {
        assert!(sun[y * 128 + x] == INK, "a ray passes {x},{y}");
    }
    assert!(sun[64 * 128 + 78] == BTN && sun[49 * 128 + 64] == BTN, "the gap between the disc and a ray is the colour of the button");
    let rays = inked_n(&sun, 128);
    let (lo, hi) = (rays.iter().map(|p| p.0.min(p.1)).min().unwrap(), rays.iter().map(|p| p.0.max(p.1)).max().unwrap());
    assert!(lo >= 12 && hi < 128 - 12, "no ray leaves the box of the icon: {lo}..{hi}");
    assert!((33..=37).contains(&lo) && (91..=95).contains(&hi), "the rays end where they are drawn to end, short of the box's edge: {lo}..{hi}");
    // the auto picture: a disc that is solid on the left of its middle line and hollow (a ring) on the right
    let (auto, _) = canvas_n(Icon::Auto, 128);
    assert!(auto[64 * 128 + 50] == INK && auto[64 * 128 + 62] == INK, "the left half is solid");
    assert!(auto[64 * 128 + 80] == BTN, "the right half is hollow");
    let right = row(&auto, 64).into_iter().filter(|&x| x >= 64).collect::<Vec<_>>();
    assert!(!right.is_empty() && right.len() < 14, "the ring on the right is thin: {right:?}");
    assert!(col(&auto, 80).len() >= 2 && col(&auto, 80).iter().any(|&y| y < 50) && col(&auto, 80).iter().any(|&y| y > 78), "the ring closes at the top and the bottom");
}

#[test]
fn fold_has_top_and_bottom_bars_while_unfold_has_center_bar() {
    let (fold, _) = canvas_n(Icon::Fold, 128);
    let (unfold, _) = canvas_n(Icon::Unfold, 128);
    let row = |buf: &[u32], y: usize| (0..128).filter(|&x| buf[y * 128 + x] == INK).count();
    let mid = 64;
    assert_ne!(fold, unfold);
    assert!(row(&fold, mid) < row(&unfold, mid), "unfold draws a horizontal center bar across the middle");
    let fold_px = inked_n(&fold, 128);
    let (top, bot) = (fold_px.iter().map(|p| p.1).min().unwrap(), fold_px.iter().map(|p| p.1).max().unwrap());
    assert!(row(&fold, top) > 30 && row(&fold, bot) > 30, "fold draws top and bottom horizontal bars");
}

#[test]
fn a_rectangle_too_small_to_hold_an_icon_gets_none() {
    for icon in Icon::ALL {
        let mut buf = vec![BG; 64 * 64];
        draw(&mut buf, 64, 64, icon, [0.0, 0.0, 6.0, 6.0], INK, BTN);
        assert!(buf.iter().all(|&c| c == BG), "{icon:?}");
    }
}

#[test]
fn ncue_and_relay_icons_are_distinct_and_show_pulse_and_bidirectional_arrows() {
    assert_eq!([Icon::Ncue.name(), Icon::Relay.name()], ["ncue", "relay"]);
    let (ncue, _) = canvas_n(Icon::Ncue, 128);
    let (dash, _) = canvas_n(Icon::Dashboard, 128);
    let (term, _) = canvas_n(Icon::Terminal, 128);
    assert_ne!(ncue, dash);
    assert_ne!(ncue, term);
    assert_eq!(pieces(&ncue, 128), 1, "frame and pulse line connect inside monitor");
    let has_peak = (38..56).any(|y| (52..76).any(|x| ncue[y * 128 + x] == INK));
    let has_ground = (42..86).any(|y| (42..86).any(|x| ncue[y * 128 + x] == BTN));
    assert!(has_peak && has_ground, "ncue has hollow interior with high pulse peak");

    let (relay, _) = canvas_n(Icon::Relay, 128);
    let (phone, _) = canvas_n(Icon::Phone, 128);
    assert_ne!(relay, phone);
    assert_ne!(relay, canvas_n(Icon::Folder, 128).0);
    // Raised tab ear on top-left shoulder: top rows have ink on left half only.
    let min_y = inked_n(&relay, 128).iter().map(|p| p.1).min().unwrap();
    let tab_row: Vec<usize> = (0..128).filter(|&x| relay[(min_y + 1) * 128 + x] == INK).collect();
    assert!(!tab_row.is_empty() && tab_row.iter().all(|&x| x < 68), "relay has left tab ear: {tab_row:?}");
    // Two separate horizontal arrow pieces inside the hollow tab body (plus outer frame = 3 pieces).
    assert_eq!(pieces(&relay, 128), 3, "relay has outer tab frame and two horizontal arrows");

    assert_eq!(Icon::Dcue.name(), "dcue");
    let (dcue, _) = canvas_n(Icon::Dcue, 128);
    assert_ne!(dcue, ncue);
    assert_ne!(dcue, dash);
    assert_ne!(dcue, canvas_n(Icon::Box, 128).0);
    assert_eq!(pieces(&dcue, 128), 3, "dcue draws three separate stacked storage tier layers");
}

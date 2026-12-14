//! The pixel work that `ui_pixels.rs` holds (M28-P07g), pinned one function at a time: the mix of one pixel, the rectangle at the edges of the frame and the scroll step's move of rows.
//! The scripted oracle of `scroll_oracle.rs` compares two windows with each other; these say what one window's pixels must be.

use super::*;
use crate::gui::theme::tone;
use lico_gui_primitives::pixels::{blend, keep_rows, line_extent, Lines, Mode};

#[test]
fn a_glyph_pixel_with_no_coverage_leaves_the_pixel_as_it_was_and_a_full_one_replaces_it() {
    let mut px = 0x0012_3456; // not opaque on purpose: an untouched pixel keeps even its alpha byte
    blend(&mut px, 0xAA, 0xBB, 0xCC, 0);
    assert_eq!(px, 0x0012_3456);
    blend(&mut px, 0xAA, 0xBB, 0xCC, 255);
    assert_eq!(px, 0xFFAA_BBCC);
}

#[test]
fn a_partly_covered_pixel_is_mixed_per_channel_and_ends_opaque() {
    let mut px = 0xFF00_00FF;
    blend(&mut px, 0xFF, 0x80, 0x00, 128);
    // red 0 -> 128, green 0 -> 64, blue 255 -> 127 (the mix truncates towards the old value)
    assert_eq!(px, 0xFF80_407F);
}

#[test]
fn a_rectangle_is_cut_at_every_edge_of_the_frame_and_never_written_beyond_it() {
    let (width, height) = (6usize, 4usize);
    let mut buf = vec![7u32; width * height + 2 * width]; // two more rows than the frame: a write past the bottom would land in them
    rect(&mut buf, width, height, -2, -1, 5, 10, 0x0011_2233);
    let on = tone(0x0011_2233);
    for row in 0..height + 2 {
        for col in 0..width {
            let inside = row < height && col < 3;
            assert_eq!(buf[row * width + col], if inside { on } else { 7 }, "pixel ({col}, {row})");
        }
    }
    let mut right = vec![7u32; width * height];
    rect(&mut right, width, height, 4, 1, 9, 1, 0x0011_2233);
    assert_eq!(right.iter().filter(|&&p| p == on).count(), 2, "only the two columns inside the frame, on one row");
}

fn shift(lo: i32, hi: i32, dy: i32) -> scroll::Shift {
    scroll::Shift { lo, hi, dy, kept: 0..0, old_first: 0 }
}

#[test]
fn the_scroll_step_moves_the_kept_rows_clears_the_rows_asked_and_the_list_column_of_the_moved_block() {
    let (width, list_w) = (4usize, 2usize);
    let bg = tone(BACKGROUND);
    // rows 0..6, each filled with its own number + 10
    let mut buf: Vec<u32> = (0..6u32).flat_map(|r| std::iter::repeat_n(10 + r, width)).collect();
    // rows 2..4 go up by one (to 1..3); row 5 is cleared on request
    keep_rows(&mut buf, width, list_w, &shift(2, 4, -1), &[(5, 6)]);
    let row = |buf: &[u32], r: usize| buf[r * width..(r + 1) * width].to_vec();
    assert_eq!(row(&buf, 0), vec![10; 4], "above the block nothing moves");
    assert_eq!(row(&buf, 1), vec![bg, bg, 12, 12], "the first moved row: its list column is the background again, the rest is the row that came");
    assert_eq!(row(&buf, 2), vec![bg, bg, 13, 13]);
    assert_eq!(row(&buf, 3), vec![13; 4], "a row the move left behind is not cleared by it");
    assert_eq!(row(&buf, 4), vec![14; 4]);
    assert_eq!(row(&buf, 5), vec![bg; 4], "a row asked to be cleared is the background");
}

#[test]
fn a_step_of_no_distance_still_clears_the_list_column_of_its_block_and_moves_nothing() {
    let (width, list_w) = (6usize, 3usize);
    let bg = tone(BACKGROUND);
    let mut buf = vec![7u32; width * 6];
    keep_rows(&mut buf, width, list_w, &shift(2, 4, 0), &[]);
    for row in 0..6 {
        for col in 0..width {
            let cleared = (2..4).contains(&row) && col < list_w;
            assert_eq!(buf[row * width + col], if cleared { bg } else { 7 }, "pixel ({col}, {row})");
        }
    }
}

#[test]
fn the_rows_a_line_reaches_are_the_rows_its_blit_draws_on() {
    let mut fs = crate::gui::fonts::system(false);
    let mut faces = crate::gui::fonts::Faces::new(false);
    let mut buffer = Buffer::new(&mut fs, Metrics::new(15.0, 18.0));
    buffer.set_size(Some(300.0), Some(100.0));
    let texts = ["Hello, gjpqy", "second line"];
    buffer.lines = texts.iter().map(|t| BufferLine::new(*t, LineEnding::None, faces.line(&mut fs, t), Shaping::Advanced)).collect();
    buffer.shape_until_scroll(&mut fs, true);
    let mut swash = SwashCache::new();
    let (width, height) = (320usize, 120usize);
    let mut buf = vec![BACKGROUND; width * height];
    let mut extents = [Extent::EMPTY; 2];
    let modes = [Mode::All, Mode::All];
    blit_with(&mut buffer, &mut fs, &mut swash, &mut buf, width, height, 4, 6, i32::MAX, Color::rgb(0xE0, 0xE0, 0xE0), Some(Lines { modes: &modes, extents: &mut extents }));
    for (line, drawn) in extents.iter().enumerate() {
        assert!(!drawn.is_empty(), "line {line} draws something");
        assert_eq!(line_extent(&mut buffer, &mut fs, &mut swash, line, 4, 6), *drawn, "line {line}");
    }
    assert!(extents[1].top > extents[0].top, "the second line is lower");
}

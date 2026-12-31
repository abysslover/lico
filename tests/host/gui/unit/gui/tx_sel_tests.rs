//! Unit tests for precision character-range transcript selection (`tx_sel`).

use super::tx_sel::{build_rows, clamp_char_boundary, extract_text, format_copy_flash, highlight_rects, hit_pos, piece_bases, SelPos, TextRange, TxLayoutGeom};
use super::{App, View};
use crate::gui::block_fold::Entry;
use crate::gui::transcript::{ROLE_BLOCK_FOLDED, ROLE_TOOL_FOLDED, ROLE_TOOL_HEAD};
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache};
use std::collections::VecDeque;

fn make_buffer(lines: &[&str], width: f32) -> (FontSystem, Buffer) {
    let mut fs = FontSystem::new();
    let mut buf = Buffer::new(&mut fs, Metrics::new(14.0, 20.0));
    buf.set_size(Some(width), Some(400.0));
    buf.set_text(&lines.join("\n"), &Attrs::new().family(Family::Monospace), Shaping::Advanced, None);
    buf.shape_until_scroll(&mut fs, true);
    for i in 0..buf.lines.len() {
        buf.line_layout(&mut fs, i);
    }
    (fs, buf)
}

fn make_entries(lines: &[(&str, usize, u16)]) -> Vec<Entry> {
    lines.iter().enumerate().map(|(seq, (t, raw, role))| (*raw, seq as i64, (*t).to_string(), *role)).collect()
}

fn test_app(raw_lines: &[&str]) -> App {
    let (a, b) = lico_os::unix::net::UnixStream::pair().unwrap();
    drop(b);
    let (fs, buf) = make_buffer(raw_lines, 240.0);
    let view_lines: VecDeque<(i64, String)> = raw_lines.iter().enumerate().map(|(i, s)| (i as i64, (*s).to_string())).collect();
    let entries: Vec<Entry> = raw_lines.iter().enumerate().map(|(i, s)| (i, i as i64, (*s).to_string(), 0)).collect();
    let bases = piece_bases(&entries, 0..entries.len(), |raw, _, _| raw_lines.get(raw).copied());
    let rows = build_rows(&buf, &entries, TxLayoutGeom { first: 0, end: entries.len(), base: 0, ox: 100.0, oy: 40.0, text_w: 240.0 }, &bases);
    let hit_lines: Vec<(f32, f32, usize, u16)> = rows.iter().map(|r| (r.y0, r.y1, r.raw, r.role)).collect();
    // Keep fs alive via app.font_system
    let _ = fs.db();
    let mut app = App {
        stale_pending: false,
        stale_empty: false,
        pending_inputs: Default::default(),
        view_id: String::new(),
        generation: 1,
        sent_count: 0,
        ed: Default::default(),
        preedit: String::new(),
        dirty: false,
        quit: false,
        meta: Vec::new(),
        pending_show: None,
        print_status: false,
        window: None,
        context: None,
        view: Some(View { lines: view_lines, surface: None, buffer: buf, swash: SwashCache::new(), session_rgb: 0, seq_rgb: 0 }),
        font_system: Some(fs),
        sock: a,
        socket: String::new(),
        serial: 0,
        follow: false,
        updating: false,
        ended_meanwhile: false,
        session: "s1".into(),
        cursor: -1,
        dups: 0,
        gaps: 0,
        resyncs: 0,
        subscribed: false,
        ui: Default::default(),
        pace: Default::default(),
    };
    app.ui.enabled = true;
    app.ui.scale = 1.0;
    app.ui.tx_rows = rows;
    app.ui.hit_lines = hit_lines;
    app.ui.tx_bounds = (40.0, 400.0);
    app.ui.tx_text_x = (100.0, 340.0);
    app
}

fn glyph_mid_x(buf: &Buffer, line_i: usize, byte_idx: usize, ox: f32) -> f32 {
    for run in buf.layout_runs() {
        if run.line_i == line_i {
            for g in run.glyphs {
                if g.start == byte_idx {
                    return ox + g.x + g.w * 0.1;
                }
            }
        }
    }
    ox
}

#[test]
fn single_line_partial_drag_ascii_korean_and_emoji_exact() {
    let text = "hello 한글 😀 world";
    let (_, buf) = make_buffer(&[text], 500.0);
    let entries = make_entries(&[(text, 0, 0)]);
    let bases = piece_bases(&entries, 0..1, |_, _, _| Some(text));
    let rows = build_rows(&buf, &entries, TxLayoutGeom { first: 0, end: 1, base: 0, ox: 50.0, oy: 20.0, text_w: 500.0 }, &bases);
    assert_eq!(rows.len(), 1);
    let y = (rows[0].y0 + rows[0].y1) * 0.5;

    let start_b = text.find("한글").unwrap();
    let end_b = text.find(" world").unwrap();
    let x0 = glyph_mid_x(&buf, 0, start_b, 50.0);
    let x1 = glyph_mid_x(&buf, 0, end_b, 50.0);

    let p0 = hit_pos(&buf, &rows, x0, y).unwrap();
    let p1 = hit_pos(&buf, &rows, x1, y).unwrap();
    let fwd = TextRange { anchor: p0, head: p1 };
    let bwd = TextRange { anchor: p1, head: p0 };
    assert_eq!(fwd.ordered(), bwd.ordered());
    assert_eq!(fwd.raw_span(), (0, 0));

    let (got_fwd, exp_fwd) = extract_text(&entries, fwd, |_, t, _| t.to_string(), |_| vec![]).unwrap();
    let (got_bwd, exp_bwd) = extract_text(&entries, bwd, |_, t, _| t.to_string(), |_| vec![]).unwrap();
    assert_eq!(got_fwd, "한글 😀");
    assert_eq!(got_bwd, "한글 😀");
    assert!(!exp_fwd && !exp_bwd);

    // Highlight width must be strictly narrower than full text width and exclude gutter.
    let rects = highlight_rects(&buf, &rows, fwd, 1.0);
    assert_eq!(rects.len(), 1);
    let (rx, _ry, rw, rh) = rects[0];
    assert!(rx >= 50.0 && rx + rw <= 550.0 && rw > 0.0 && rw < 500.0 && rh > 0.0, "{rects:?}");
}

#[test]
fn clamping_gutter_and_above_below_rows() {
    let l0 = "first line here";
    let l1 = "second line here";
    let (_, buf) = make_buffer(&[l0, l1], 300.0);
    let entries = make_entries(&[(l0, 0, 0), (l1, 1, 0)]);
    let bases = piece_bases(&entries, 0..2, |r, _, _| [l0, l1].get(r).copied());
    let rows = build_rows(&buf, &entries, TxLayoutGeom { first: 0, end: 2, base: 0, ox: 80.0, oy: 40.0, text_w: 200.0 }, &bases);
    assert_eq!(rows.len(), 2);

    // Above first row -> start of row 0.
    assert_eq!(hit_pos(&buf, &rows, 150.0, 10.0), Some(SelPos { raw: 0, byte: 0 }));
    // Below last row -> end of row 1.
    assert_eq!(hit_pos(&buf, &rows, 100.0, 200.0), Some(SelPos { raw: 1, byte: l1.len() }));
    // Right into timestamp gutter (x > ox + text_w = 280) -> end of that row.
    let y0 = (rows[0].y0 + rows[0].y1) * 0.5;
    assert_eq!(hit_pos(&buf, &rows, 350.0, y0), Some(SelPos { raw: 0, byte: l0.len() }));
    // Left of ox -> start of that row.
    assert_eq!(hit_pos(&buf, &rows, 10.0, y0), Some(SelPos { raw: 0, byte: 0 }));

    // Highlight must never enter the right gutter (ox + text_w = 280).
    let range = TextRange { anchor: SelPos { raw: 0, byte: 0 }, head: SelPos { raw: 1, byte: l1.len() } };
    for (rx, _ry, rw, _rh) in highlight_rects(&buf, &rows, range, 1.0) {
        assert!(rx >= 80.0 && rx + rw <= 280.0, "rect leaked into gutter: x={rx}, w={rw}");
    }
}

#[test]
fn wrapped_long_line_split_selects_only_dragged_chars() {
    let whole = "alpha beta gamma delta epsilon";
    let p0 = "alpha beta";
    let p1 = "gamma delta";
    let p2 = "epsilon";
    let (_, buf) = make_buffer(&[p0, p1, p2], 400.0);
    let entries = make_entries(&[(p0, 5, 0), (p1, 5, 0), (p2, 5, 0)]);
    let bases = piece_bases(&entries, 0..3, |raw, _, _| (raw == 5).then_some(whole));
    assert_eq!(bases, vec![(0, p0.len()), (p0.len() + 1, p1.len()), (p0.len() + 1 + p1.len() + 1, p2.len())]);

    let rows = build_rows(&buf, &entries, TxLayoutGeom { first: 0, end: 3, base: 0, ox: 20.0, oy: 10.0, text_w: 400.0 }, &bases);
    assert_eq!(rows.len(), 3);
    let start_x = glyph_mid_x(&buf, 0, "alpha ".len(), 20.0);
    let end_x = glyph_mid_x(&buf, 1, "gamma".len(), 20.0);
    let a = hit_pos(&buf, &rows, start_x, (rows[0].y0 + rows[0].y1) * 0.5).unwrap();
    let b = hit_pos(&buf, &rows, end_x, (rows[1].y0 + rows[1].y1) * 0.5).unwrap();
    let range = TextRange { anchor: a, head: b };

    let whole_entries = make_entries(&[(whole, 5, 0)]);
    let (got, _) = extract_text(&whole_entries, range, |_, t, _| t.to_string(), |_| vec![]).unwrap();
    assert_eq!(got, "beta gamma");

    let rects = highlight_rects(&buf, &rows, range, 1.0);
    assert_eq!(rects.len(), 2, "only the first two wrapped pieces should highlight");
}

#[test]
fn press_small_move_clicks_block_while_drag_never_folds() {
    let lines = [">> First line of question", "echo: First line of reply", "second line of reply"];
    let mut app = test_app(&lines);
    let y1 = (app.ui.tx_rows[1].y0 + app.ui.tx_rows[1].y1) * 0.5;
    let x_start = glyph_mid_x(&app.view.as_ref().unwrap().buffer, 1, 6, 100.0);
    let x_end = glyph_mid_x(&app.view.as_ref().unwrap().buffer, 1, 16, 100.0);

    // Stationary press + tiny jitter (< 3px) -> triggers whole-block click selection.
    app.main_mouse_press(x_start, y1);
    assert!(app.ui.sel.is_none() && app.ui.tx_sel.is_none(), "press must not flash full-line selection before drag");
    app.main_mouse_drag(x_start + 1.0, y1 + 1.0);
    app.main_mouse_release();
    assert_eq!(app.ui.sel, Some((1, 2)));
    assert!(app.ui.tx_sel.is_none());

    // Now deliberately drag across reply text (>= 3px): must switch to tx_sel and never fold block.
    app.main_mouse_press(x_start, y1);
    app.main_mouse_drag(x_end, y1);
    assert!(app.ui.sel.is_none(), "drag must clear whole-block selection");
    assert!(app.ui.block_fold.before.is_none(), "drag must disarm block fold");
    assert!(app.ui.tx_sel.is_some_and(|r| !r.is_empty()));
    let got = app.selection_text().unwrap();
    assert_eq!(got, "First line");
    app.main_mouse_release();
    assert_eq!(app.ui.block_fold.folded.len(), 0, "drag release must never fold a block");
    assert!(app.ui.tx_sel.is_some(), "drag release keeps selection highlighted");
    assert!(app.ui.flash.as_deref().is_some_and(|f| f.starts_with("Copied 10 chars: \"First line\"")));
}

#[test]
fn folded_block_and_tool_head_extraction_and_flash_format() {
    let entries = vec![
        (10, 10, "\u{25be} $ cargo test".into(), ROLE_TOOL_HEAD),
        (11, 11, "hidden".into(), ROLE_TOOL_FOLDED),
        (12, 12, "\u{25b8} first words / 3 lines".into(), ROLE_BLOCK_FOLDED),
    ];
    let range = TextRange { anchor: SelPos { raw: 10, byte: 0 }, head: SelPos { raw: 12, byte: 5 } };
    let (got, expanded) = extract_text(&entries, range, |_, t, _| t.to_string(), |raw| {
        assert_eq!(raw, 12);
        vec!["line A".into(), "line B".into()]
    })
    .unwrap();
    assert_eq!(got, "$ cargo test\nline A\nline B");
    assert!(expanded);

    // Char boundary safety on multibyte UTF-8.
    assert_eq!(clamp_char_boundary("한글", 1), 0);
    assert_eq!(clamp_char_boundary("한글", 3), 3);

    // Flash formatting invariants (always starts with "Copied ", zero U+00B7).
    let f1 = format_copy_flash("a", false);
    assert_eq!(f1, "Copied 1 char: \"a\"");
    let f2 = format_copy_flash("one\n\ttwo   three four five six seven eight", true);
    assert!(f2.starts_with("Copied ") && f2.contains("(2 lines): \"") && f2.ends_with("...\" (expanded block)"), "{f2}");
    assert!(!f1.chars().any(|c| c as u32 == 0xB7) && !f2.chars().any(|c| c as u32 == 0xB7));
}

use cosmic_text::{Attrs, AttrsList, Buffer, FontSystem, Metrics, Shaping};

use super::*;
use crate::Move;

const T1: &str = "[image_00000001]";
const T2: &str = "[image_00000002]";

fn layout_editor(ed: &mut Editor, cols: usize, ox: f32, oy: f32) -> (FontSystem, Buffer) {
    let mut fs = FontSystem::new();
    let mut buf = Buffer::new(&mut fs, Metrics::new(14.0, 20.0));
    buf.set_size(Some(2000.0), Some(400.0));
    let prompt = ed.prompt(cols, 8, "");
    let joined = prompt.rows.join("\n");
    buf.set_text(&joined, &Attrs::new(), Shaping::Advanced, None);
    buf.shape_until_scroll(&mut fs, true);
    for i in 0..buf.lines.len() {
        buf.line_layout(&mut fs, i);
    }
    ed.place(&buf, (0, prompt.rows.len(), prompt.caret), [ox, oy, 2000.0, 1.0]);
    (fs, buf)
}

#[test]
fn detects_exact_16_byte_tokens_and_ignores_partial_or_malformed() {
    let text = format!("a {T1} [image_123] [image_123456789] [image_1234567a] [image_00000001 {T2}");
    let found = find_tokens(&text);
    assert_eq!(found.len(), 2);
    assert_eq!(&text[found[0].clone()], T1);
    assert_eq!(&text[found[1].clone()], T2);
    assert_eq!(token_containing(&text, found[0].start), None);
    assert_eq!(token_containing(&text, found[0].start + 1), Some(found[0].clone()));
    assert_eq!(token_containing(&text, found[0].end - 1), Some(found[0].clone()));
    assert_eq!(token_containing(&text, found[0].end), None);
    assert_eq!(token_before(&text, found[0].end), Some(found[0].clone()));
    assert_eq!(token_before(&text, found[0].start), None);
    assert_eq!(token_after(&text, found[0].start), Some(found[0].clone()));
    assert_eq!(token_after(&text, found[0].end), None);
    assert_eq!(snap_cursor(&text, found[0].start + 4, false), found[0].start);
    assert_eq!(snap_cursor(&text, found[0].start + 4, true), found[0].end);
    assert_eq!(snap_cursor(&text, 1, false), 1);
    assert!(find_tokens("plain text with [image_99] only").is_empty());
}

#[test]
fn atomic_backspace_deletes_only_one_token_leaving_neighbors_intact_and_undo_restores_it() {
    let mut ed: Editor = Editor::default();
    assert!(ed.put(&format!("Compare {T1} with {T2}")));
    let full = ed.text().to_string();

    // Backspace at end deletes only T2.
    assert!(ed.backspace());
    assert_eq!(ed.text(), format!("Compare {T1} with "));
    assert_eq!(ed.cursor(), ed.text().len());

    // Undo restores T2 and cursor.
    assert!(ed.undo());
    assert_eq!(ed.text(), full);
    assert_eq!(ed.cursor(), full.len());
    assert!(ed.redo());
    assert_eq!(ed.text(), format!("Compare {T1} with "));
    assert!(ed.undo());

    // Adjacent tokens: Backspace between them deletes only T1, leaving T2 intact.
    ed.set(format!("{T1}{T2}"));
    ed.left(); // snaps from 32 -> 16 (between T1 and T2)
    assert_eq!(ed.cursor(), 16);
    assert!(ed.backspace());
    assert_eq!(ed.text(), T2);
    assert_eq!(ed.cursor(), 0);
    assert!(ed.undo());
    assert_eq!(ed.text(), format!("{T1}{T2}"));
    assert_eq!(ed.cursor(), 16);
}

#[test]
fn atomic_delete_removes_following_token_in_one_press_and_undo_restores_it() {
    let mut ed: Editor = Editor::default();
    ed.set(format!("See {T1} and {T2}"));
    ed.home();
    for _ in 0..4 {
        ed.right();
    }
    assert_eq!(ed.cursor(), 4);
    assert!(ed.delete());
    assert_eq!(ed.text(), format!("See  and {T2}"));
    assert_eq!(ed.cursor(), 4);
    assert!(ed.undo());
    assert_eq!(ed.text(), format!("See {T1} and {T2}"));
    assert_eq!(ed.cursor(), 4);
}

#[test]
fn partial_token_text_stays_ordinary_editable_text() {
    let mut ed: Editor = Editor::default();
    assert!(ed.put("[image_123]"));
    assert!(ed.backspace());
    assert_eq!(ed.text(), "[image_123");
    ed.left();
    assert_eq!(ed.cursor(), 9);
    assert!(ed.delete());
    assert_eq!(ed.text(), "[image_12");
}

#[test]
fn arrow_and_word_navigation_and_selection_never_land_inside_token() {
    let mut ed: Editor = Editor::default();
    ed.set(format!("hi {T1} ok"));
    // Walk left from end -> never lands strictly inside 3..19
    let mut seen_left = vec![ed.cursor()];
    while ed.cursor() > 0 {
        ed.left();
        assert_eq!(token_containing(ed.text(), ed.cursor()), None, "cursor landed inside token at {}", ed.cursor());
        seen_left.push(ed.cursor());
    }
    assert!(seen_left.contains(&19) && seen_left.contains(&3));
    assert!(!seen_left.iter().any(|&c| c > 3 && c < 19));

    // Walk right from start -> jumps directly from 3 to 19
    let mut seen_right = vec![ed.cursor()];
    while ed.cursor() < ed.text().len() {
        ed.right();
        assert_eq!(token_containing(ed.text(), ed.cursor()), None, "cursor landed inside token at {}", ed.cursor());
        seen_right.push(ed.cursor());
    }
    assert!(seen_right.contains(&3) && seen_right.contains(&19));
    assert!(!seen_right.iter().any(|&c| c > 3 && c < 19));

    // Shift+Right from 3 selects the entire token atomically
    ed.set(format!("hi {T1} ok"));
    ed.home();
    for _ in 0..3 {
        ed.right();
    }
    ed.move_cursor(true, Move::Right);
    assert_eq!(ed.selected_text().as_deref(), Some(T1));
    assert_eq!(ed.cut_selection().as_deref(), Some(T1));
    assert_eq!(ed.text(), "hi  ok");
    assert!(ed.undo());
    assert_eq!(ed.text(), format!("hi {T1} ok"));

    // WordLeft / WordRight and delete_word_back treat the token atomically
    ed.set(format!("hi {T1}"));
    ed.word_left();
    assert_eq!(ed.cursor(), 3);
    ed.word_right();
    assert_eq!(ed.cursor(), 19);
    assert!(ed.delete_word_back());
    assert_eq!(ed.text(), "hi ");
}

#[test]
fn copy_paste_and_put_work_seamlessly_with_tokens_and_undo() {
    let mut ed: Editor = Editor::default();
    assert!(ed.put("before "));
    assert!(ed.put(T1));
    assert!(ed.put(" after"));
    assert_eq!(ed.text(), format!("before {T1} after"));
    // Undo removes " after", then T1 cleanly
    assert!(ed.undo());
    assert_eq!(ed.text(), format!("before {T1}"));
    assert!(ed.undo());
    assert_eq!(ed.text(), "before ");
    assert!(ed.redo());
    assert_eq!(ed.text(), format!("before {T1}"));
    // Paste a token at cursor
    ed.paste(&format!(" {T2}"));
    assert_eq!(ed.text(), format!("before {T1} {T2}"));
    assert_eq!(find_tokens(ed.text()).len(), 2);
}

#[test]
fn mouse_click_and_drag_snap_across_token_boundaries() {
    let mut ed: Editor = Editor::default();
    ed.set(format!("a {T1} z"));
    let _layout = layout_editor(&mut ed, 80, 10.0, 20.0);
    assert_eq!(ed.token_rects.len(), 1);
    let r = ed.token_rects[0];
    let mid_y = (r[1] + r[3]) * 0.5;
    // Click in left quarter of token -> snaps to start (byte 2)
    let left_x = r[0] + (r[2] - r[0]) * 0.2;
    assert!(ed.mouse_press(left_x, mid_y, false));
    ed.finish_drag();
    assert_eq!(ed.cursor(), 2);
    // Click in right quarter of token -> snaps to end (byte 18)
    let right_x = r[0] + (r[2] - r[0]) * 0.8;
    assert!(ed.mouse_press(right_x, mid_y, false));
    ed.finish_drag();
    assert_eq!(ed.cursor(), 18);
    // Drag from right before token (`r[0]`) into left quarter of token -> selects entire token
    assert!(ed.mouse_press(r[0], mid_y, false));
    assert!(ed.mouse_drag(left_x, mid_y));
    ed.finish_drag();
    assert_eq!(ed.selection_range(), Some((2, 18)));
    assert_eq!(ed.selected_text().as_deref(), Some(T1));
    // Drag leftwards from right edge (`r[2]`) into right quarter of token -> selects entire token
    assert!(ed.mouse_press(r[2] + 0.5, mid_y, false));
    assert!(ed.mouse_drag(right_x, mid_y));
    ed.finish_drag();
    assert_eq!(ed.selection_range(), Some((2, 18)));
    assert_eq!(ed.selected_text().as_deref(), Some(T1));
}

#[test]
fn token_at_point_hits_tokens_on_single_and_wrapped_lines_and_ignores_outside() {
    // 1) Two tokens with Korean + tab prefix on a wide line
    let mut ed: Editor = Editor::default();
    ed.set(format!("안녕\t{T1} {T2}"));
    let _layout = layout_editor(&mut ed, 80, 12.0, 30.0);
    assert_eq!(ed.token_rects.len(), 2);
    for (idx, expected) in [(0, T1), (1, T2)] {
        let r = ed.token_rects[idx];
        let cx = ((r[0] + r[2]) * 0.5) as i32;
        let cy = ((r[1] + r[3]) * 0.5) as i32;
        assert_eq!(ed.token_at_point(cx, cy).as_deref(), Some(expected));
        let (tok, hit_rect) = ed.token_hit_at_point(cx, cy).unwrap();
        assert_eq!(tok, expected);
        assert!(hit_rect[2] > hit_rect[0]);
    }
    // Outside vertically or horizontally -> None
    let r0 = ed.token_rects[0];
    assert_eq!(ed.token_at_point(0, (r0[1] + 5.0) as i32), None);
    assert_eq!(ed.token_at_point((r0[0] + 5.0) as i32, 0), None);
    assert_eq!(ed.token_at_point((ed.token_rects[1][2] + 40.0) as i32, (r0[1] + 5.0) as i32), None);

    // 2) Wrapped token across two rows (cols = 14 => inner cols = 12, so 16-byte T1 splits across row 0 and row 1)
    let mut wrapped: Editor = Editor::default();
    wrapped.set(format!("abc {T1} end"));
    let _layout = layout_editor(&mut wrapped, 14, 10.0, 40.0);
    assert!(wrapped.rows.len() >= 2, "expected token to wrap across rows: {:?}", wrapped.rows);
    assert!(wrapped.token_rects.len() >= 2, "expected two token rect segments across wrapped rows: {:?}", wrapped.token_rects);
    for r in &wrapped.token_rects {
        let cx = ((r[0] + r[2]) * 0.5) as i32;
        let cy = ((r[1] + r[3]) * 0.5) as i32;
        assert_eq!(wrapped.token_at_point(cx, cy).as_deref(), Some(T1));
    }
    // prompt_token_spans covers both wrapped rows cleanly
    let s0 = wrapped.prompt_token_spans(0, "");
    let s1 = wrapped.prompt_token_spans(1, "");
    assert_eq!(s0.len(), 1);
    assert_eq!(s1.len(), 1);
    let p = wrapped.prompt(14, 8, "");
    let combined = format!("{}{}", &p.rows[0][s0[0].clone()], &p.rows[1][s1[0].clone()]);
    assert_eq!(combined, T1);
}

#[test]
fn tint_applies_token_ink_only_to_valid_tokens() {
    let text = format!("> look {T1} and [image_12]");
    let attrs = tint(AttrsList::new(&Attrs::new()), &text);
    let tok_start = text.find(T1).unwrap();
    assert_eq!(attrs.get_span(0).color_opt, None);
    assert_eq!(attrs.get_span(tok_start).color_opt, Some(TOKEN_INK));
    assert_eq!(attrs.get_span(tok_start + TOKEN_LEN - 1).color_opt, Some(TOKEN_INK));
    assert_eq!(attrs.get_span(tok_start + TOKEN_LEN).color_opt, None);
    assert_eq!(attrs.get_span(text.len() - 2).color_opt, None);
}

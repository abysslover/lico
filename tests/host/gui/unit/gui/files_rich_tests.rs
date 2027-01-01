//! Unit tests for the in-place rich Markdown live-preview editor, Edit slide switch,
//! and formatting toolbar (`M33-P103`).

use super::*;
use crate::gui::panel::files_render::calc_page_size;
use crate::gui::panel::files_ui::Explorer;
use crate::gui::panel::Step;
use crate::gui::scroll_oracle::app;
use serde_json::json;

const W: usize = 1200;
const H: usize = 800;

fn draw(app: &mut App) {
    let mut buf = vec![0u32; W * H];
    assert!(app.compose(&mut buf, W, H, 0).is_some());
}

fn open_md(path: &str, text: &str) -> App {
    let mut a = app(1.0, false);
    a.panel_open(Step::Files);
    a.ui.panel.as_mut().unwrap().files = Some(Explorer::new(None, Vec::new(), "/srv/work".into()));
    draw(&mut a);
    let reply = json!({
        "ok": 1,
        "path": path,
        "cwd": "/srv/work",
        "name": path.rsplit('/').next(),
        "size": text.len(),
        "mtime": 100,
        "binary": false,
        "truncated": false,
        "text": text,
    });
    let (cols, page) = (a.files_row_cols(), calc_page_size(a.ui.panel_rows));
    a.files_mut().unwrap().take_preview(&reply, path, cols, page);
    draw(&mut a);
    a
}

fn pv(a: &App) -> &FilePreview {
    a.files_ref().unwrap().preview.as_ref().unwrap()
}

fn pv_mut(a: &mut App) -> &mut FilePreview {
    a.files_mut().unwrap().preview.as_mut().unwrap()
}

fn ed_text(a: &App) -> &str {
    pv(a).edit_buf.as_ref().unwrap().text()
}

fn spots(a: &App) -> Vec<(FileSpot, Rect)> {
    a.ui.toolbar_geom.files.clone()
}

fn set_sel(a: &mut App, text: &str, lo: usize, hi: usize) {
    let ed = pv_mut(a).edit_buf.as_mut().unwrap();
    ed.set(text.to_string());
    let _ = ed.replace_and_select(lo, hi, &text[lo..hi], lo, hi);
}

#[test]
fn compute_md_fmt_handles_all_actions_collapsed_and_selection() {
    // H1 / H2 / H3 toggle & level switch
    let e = compute_md_fmt("Title", 0, None, MdFmt::H1).unwrap();
    assert_eq!(e.insert, "# Title");
    let e2 = compute_md_fmt("# Title", 2, None, MdFmt::H2).unwrap();
    assert_eq!(e2.insert, "## Title");
    let e3 = compute_md_fmt("### Title", 0, None, MdFmt::H3).unwrap();
    assert_eq!(e3.insert, "Title");

    // Bold collapsed & wrap/unwrap
    let b0 = compute_md_fmt("ab", 1, None, MdFmt::Bold).unwrap();
    assert_eq!((b0.insert.as_str(), b0.sel_start, b0.sel_end), ("****", 3, 3));
    let b1 = compute_md_fmt("hello world", 0, Some((6, 11)), MdFmt::Bold).unwrap();
    assert_eq!(b1.insert, "**world**");
    let b2 = compute_md_fmt("hello **world**", 0, Some((8, 13)), MdFmt::Bold).unwrap();
    assert_eq!((b2.start, b2.end, b2.insert.as_str()), (6, 15, "world"));

    // Italic avoids colliding with ** bold markers and unwraps *** correctly
    let i0 = compute_md_fmt("ab", 1, None, MdFmt::Italic).unwrap();
    assert_eq!((i0.insert.as_str(), i0.sel_start, i0.sel_end), ("**", 2, 2));
    let i1 = compute_md_fmt("**bold**", 0, Some((2, 6)), MdFmt::Italic).unwrap();
    assert_eq!(i1.insert, "*bold*", "must wrap inside bold instead of unwrapping **");
    let i2 = compute_md_fmt("***both***", 0, Some((3, 7)), MdFmt::Italic).unwrap();
    assert_eq!((i2.start, i2.end, i2.insert.as_str()), (2, 8, "both"));

    // Strike
    let s0 = compute_md_fmt("xy", 1, None, MdFmt::Strike).unwrap();
    assert_eq!((s0.insert.as_str(), s0.sel_start, s0.sel_end), ("~~~~", 3, 3));
    let s1 = compute_md_fmt("del", 0, Some((0, 3)), MdFmt::Strike).unwrap();
    assert_eq!(s1.insert, "~~del~~");
    let s2 = compute_md_fmt("~~del~~", 0, Some((2, 5)), MdFmt::Strike).unwrap();
    assert_eq!((s2.start, s2.end, s2.insert.as_str()), (0, 7, "del"));

    // Code inline & multi-line fenced
    let c0 = compute_md_fmt("", 0, None, MdFmt::Code).unwrap();
    assert_eq!((c0.insert.as_str(), c0.sel_start, c0.sel_end), ("``", 1, 1));
    let c1 = compute_md_fmt("let x = 1", 0, Some((4, 5)), MdFmt::Code).unwrap();
    assert_eq!(c1.insert, "`x`");
    let c2 = compute_md_fmt("a\nb", 0, Some((0, 3)), MdFmt::Code).unwrap();
    assert_eq!(c2.insert, "```\na\nb\n```");
    let c3 = compute_md_fmt("```\na\nb\n```", 0, Some((0, 11)), MdFmt::Code).unwrap();
    assert_eq!(c3.insert, "a\nb");

    // Quote / Bullet / Ordered / Check
    let q1 = compute_md_fmt("one\ntwo", 0, Some((0, 7)), MdFmt::Quote).unwrap();
    assert_eq!(q1.insert, "> one\n> two");
    let q2 = compute_md_fmt("> one\n> two", 0, Some((0, 11)), MdFmt::Quote).unwrap();
    assert_eq!(q2.insert, "one\ntwo");
    let ul = compute_md_fmt("one\ntwo", 0, Some((0, 7)), MdFmt::Bullet).unwrap();
    assert_eq!(ul.insert, "- one\n- two");
    let ol = compute_md_fmt("- one\n- two", 0, Some((0, 11)), MdFmt::Ordered).unwrap();
    assert_eq!(ol.insert, "1. one\n2. two");
    let ck0 = compute_md_fmt("task", 0, None, MdFmt::Check).unwrap();
    assert_eq!(ck0.insert, "- [ ] task");
    let ck1 = compute_md_fmt("- [ ] task", 0, None, MdFmt::Check).unwrap();
    assert_eq!(ck1.insert, "- [x] task");
    let ck2 = compute_md_fmt("- [x] task", 0, None, MdFmt::Check).unwrap();
    assert_eq!(ck2.insert, "task");

    // Link collapsed & selected
    let l0 = compute_md_fmt("go ", 3, None, MdFmt::Link).unwrap();
    assert_eq!((l0.insert.as_str(), l0.sel_start, l0.sel_end), ("[text](url)", 4, 8));
    let l1 = compute_md_fmt("docs", 0, Some((0, 4)), MdFmt::Link).unwrap();
    assert_eq!((l1.insert.as_str(), l1.sel_start, l1.sel_end), ("[docs](url)", 7, 10));

    // Rule
    let r0 = compute_md_fmt("above", 5, None, MdFmt::Rule).unwrap();
    assert_eq!(r0.insert, "\n\n---\n");
}

#[test]
fn edit_slide_gates_toolbar_spots_and_visual_row0_order() {
    let mut a = open_md("/srv/work/doc.md", "# Title\n\nBody text.\n");
    let off_spots = spots(&a);
    assert!(!off_spots.iter().any(|(s, _)| matches!(s, FileSpot::Fmt(_))), "Fmt buttons must not be hit targets when Edit slide is OFF");
    let rect_of = |list: &[(FileSpot, Rect)], want: FileSpot| list.iter().find(|(s, _)| *s == want).map(|(_, r)| *r).unwrap();
    let back_r = rect_of(&off_spots, FileSpot::Back);
    let edit_r = rect_of(&off_spots, FileSpot::Edit);
    let shape_r = rect_of(&off_spots, FileSpot::Shape);
    assert!(back_r[2] <= edit_r[0], "Edit slide must appear right of Back");
    assert!(edit_r[2] <= shape_r[0], "Shape toggle must appear right of Edit slide");
    assert_eq!(a.files_json()["preview"]["rich_live"], json!(false));

    // Flip Edit slide ON
    a.files_spot(FileSpot::Edit);
    draw(&mut a);
    let on_spots = spots(&a);
    assert_eq!(a.files_json()["preview"]["rich_live"], json!(true));
    for fmt in MdFmt::ALL {
        assert!(on_spots.iter().any(|(s, _)| *s == FileSpot::Fmt(fmt)), "missing active spot for {fmt:?}");
    }
    let save_r = rect_of(&on_spots, FileSpot::Save);
    let shape_on_r = rect_of(&on_spots, FileSpot::Shape);
    assert!(edit_r[2] <= save_r[0] && save_r[2] <= shape_on_r[0], "Row 0 order must be Back | Edit | Save | Shape");
}

#[test]
fn active_block_swap_and_click_on_inactive_rendered_row() {
    let doc = "# Heading\n\nFirst paragraph.\n\nSecond paragraph.\n";
    let mut a = open_md("/srv/work/live.md", doc);
    a.files_spot(FileSpot::Edit);
    draw(&mut a);

    // Caret starts at line 0 ("# Heading"): only heading block is Active; paragraphs stay Rendered.
    let rows = &pv(&a).rich_geom.rows;
    assert!(rows.iter().any(|r| matches!(r, RichRow::Active { edit, large: 130, bold: true, .. } if edit.line_no == 1)));
    assert!(rows.iter().any(|r| matches!(r, RichRow::Rendered { line: 2, .. })));
    assert!(rows.iter().any(|r| matches!(r, RichRow::Rendered { line: 4, .. })));

    // Find pixel center of rendered line 4 ("Second paragraph.") and click it.
    let geom = pv(&a).rich_geom.clone();
    let target_slot = geom.rows.iter().position(|r| matches!(r, RichRow::Rendered { line: 4, .. })).unwrap();
    let rect = geom.rect.unwrap();
    let click_y = rect[1] + (target_slot as f32 + 0.5) * geom.row_h;
    let click_x = geom.text_x + 20.0;
    assert!(a.files_edit_mouse_press(click_x, click_y));
    draw(&mut a);

    // Now line 4 (1-based line 5) is Active and line 0 ("# Heading") reverted to Rendered!
    let rows_after = &pv(&a).rich_geom.rows;
    assert!(rows_after.iter().any(|r| matches!(r, RichRow::Rendered { line: 0, .. })));
    assert!(rows_after.iter().any(|r| matches!(r, RichRow::Active { edit, .. } if edit.line_no == 5)));
}

#[test]
fn live_reparse_undo_redo_and_show_as_written_toggle() {
    let mut a = open_md("/srv/work/edit.md", "plain text\n");
    a.files_spot(FileSpot::Edit);
    set_sel(&mut a, "plain text\n", 0, 5);

    a.files_rich_apply(MdFmt::H1);
    assert_eq!(ed_text(&a), "# plain text\n");
    assert!(pv(&a).dirty);
    assert_eq!(pv(&a).lines[0], "plain text");
    assert!(pv(&a).shape.as_ref().unwrap().rows[0].large > 100, "H1 must reparse into large heading row");

    a.files_rich_apply(MdFmt::Undo);
    assert_eq!(ed_text(&a), "plain text\n");
    a.files_rich_apply(MdFmt::Redo);
    assert_eq!(ed_text(&a), "# plain text\n");

    // Bold selection -> single undo step
    set_sel(&mut a, "hello world", 6, 11);
    a.files_rich_apply(MdFmt::Bold);
    assert_eq!(ed_text(&a), "hello **world**");
    a.files_rich_apply(MdFmt::Undo);
    assert_eq!(ed_text(&a), "hello world");

    // Show as written while editing switches cleanly to monospace raw edit and back.
    a.files_spot(FileSpot::Shape);
    assert!(pv(&a).written);
    assert!(pv(&a).editing);
    assert_eq!(a.files_json()["preview"]["rich_live"], json!(false));
    draw(&mut a);
    assert!(!spots(&a).iter().any(|(s, _)| matches!(s, FileSpot::Fmt(_))));

    a.files_spot(FileSpot::Shape);
    assert!(!pv(&a).written);
    assert!(pv(&a).editing);
    assert_eq!(a.files_json()["preview"]["rich_live"], json!(true));
    draw(&mut a);
    assert!(spots(&a).iter().any(|(s, _)| matches!(s, FileSpot::Fmt(MdFmt::Bold))));
}

#[test]
fn rich_korean_click_caret_preedit_and_heading_wrap_navigation() {
    let doc = "# 제목 테스트입니다 긴 헤딩 문장이 줄바꿈됩니다\n한글과 English 혼합 문장입니다\t탭 뒤 텍스트\n";
    let mut a = open_md("/srv/work/rich_ko.md", doc);
    a.files_spot(FileSpot::Edit);
    draw(&mut a);

    // Move caret to line 1 (Korean mixed body) and repaint so it becomes RichRow::Active.
    let body_start = doc.find('\n').unwrap() + 1;
    let ed = pv_mut(&mut a).edit_buf.as_mut().unwrap();
    step_to_byte(ed, body_start, false);
    a.files_rich_sync();
    draw(&mut a);

    let geom = pv(&a).rich_geom.clone();
    let [_, y0, _, _] = geom.rect.unwrap();
    let row_idx = geom.rows.iter().position(|r| matches!(r, RichRow::Active { edit, .. } if edit.start == body_start)).expect("active Korean row");
    let rs = geom.row_spans.iter().find(|r| r.row_idx == row_idx).expect("cached rich RowSpans").clone();
    let raw = &doc[rs.start..rs.end];
    let click_y = y0 + (row_idx as f32 + 0.5) * geom.row_h;

    for (rel, ch) in raw.char_indices() {
        let exp = super::super::files_edit::expanded_byte_of_raw(raw, rel);
        let Some(&(_, _, gx0, gx1)) = rs.spans.iter().find(|g| g.0 == exp) else { continue };
        let line_w = rs.spans.last().map_or(0.0, |s| s.3);
        let cx = geom.text_x + x_of_raw_byte(raw, rel, &rs.spans, line_w);
        assert!((cx - (geom.text_x + gx0)).abs() < 0.5, "rich caret drift at {ch:?}");
        assert!(a.files_edit_mouse_press(geom.text_x + gx0 + (gx1 - gx0) * 0.2, click_y));
        assert_eq!(pv(&a).edit_buf.as_ref().unwrap().cursor(), rs.start + rel, "rich click before {ch:?}");
        a.files_edit_mouse_release();
    }

    // Preedit split renders cleanly in rich mode without changing cursor.
    let cur = pv(&a).edit_buf.as_ref().unwrap().cursor();
    a.preedit = "가나".into();
    draw(&mut a);
    assert_eq!(pv(&a).edit_buf.as_ref().unwrap().cursor(), cur);
    a.preedit.clear();

    // Wrapped rendered paragraph sub-row click maps proportionally into distinct sub-ranges.
    let para = "one two three four five six seven eight nine ten eleven twelve";
    let b0 = byte_for_rendered_click(para, 0, 10.0, 100.0, 0, 2);
    let b1 = byte_for_rendered_click(para, 0, 10.0, 100.0, 1, 2);
    assert!(b0 < para.len() / 2 && b1 >= para.len() / 2, "sub-row mapping failed: b0={b0}, b1={b1}");

    // Heading-aware wrap uses eff_limit (large=130 -> fewer cols per row than plain wrap).
    let long_h1 = "# Heading words repeated again and again to force wrapping cleanly across rows";
    let plain_rows = super::super::files_edit::wrap_edit_rows(long_h1, 40);
    let rich_rows = wrap_rich_edit_rows(long_h1, 40);
    assert!(rich_rows.len() > plain_rows.len(), "rich H1 wrap ({}) must wrap tighter than plain ({})", rich_rows.len(), plain_rows.len());
    assert!(rich_rows[0].end < plain_rows[0].end);
}

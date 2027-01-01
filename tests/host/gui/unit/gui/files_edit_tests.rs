//! Unit tests for cached Markdown AST relayout and in-place `.md`/text editing (`M33-P101`).

use super::*;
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

fn open_preview(host: Option<&str>, reply: Value, path: &str) -> App {
    let mut a = app(1.0, false);
    a.panel_open(Step::Files);
    a.ui.panel.as_mut().unwrap().files = Some(Explorer::new(host.map(str::to_string), Vec::new(), "/srv/work".into()));
    draw(&mut a);
    let (cols, page) = (a.files_row_cols(), calc_page_size(a.ui.panel_rows));
    a.files_mut().unwrap().take_preview(&reply, path, cols, page);
    draw(&mut a);
    a
}

fn md_reply(path: &str, text: &str, mtime: u64) -> Value {
    json!({
        "ok": 1,
        "path": path,
        "cwd": "/srv/work",
        "name": path.rsplit('/').next(),
        "size": text.len(),
        "mtime": mtime,
        "binary": false,
        "truncated": false,
        "text": text,
    })
}

fn pv(a: &App) -> &FilePreview {
    a.files_ref().unwrap().preview.as_ref().unwrap()
}

fn spots(a: &App) -> Vec<FileSpot> {
    a.ui.toolbar_geom.files.iter().map(|(s, _)| *s).collect()
}

fn notice(a: &App) -> &str {
    &a.ui.panel.as_ref().unwrap().notice
}

#[test]
fn cached_parsed_ast_relayouts_on_resize_without_reparsing() {
    let text = "# Title\n\nA paragraph with **bold**, `code`, and enough words to wrap across narrow columns.\n";
    let mut a = open_preview(None, md_reply("/srv/work/doc.md", text, 100), "/srv/work/doc.md");
    assert!(pv(&a).parsed.is_some());
    assert!(pv(&a).edit_buf.is_none(), "edit buffer must be lazy until edit starts");
    let ast_ptr_before = pv(&a).parsed.as_ref().unwrap() as *const lico_markdown::Parsed;
    let wide_rows = pv(&a).lines.len();

    a.ui.panel_cols = 34;
    a.files_fit();
    let ast_ptr_after = pv(&a).parsed.as_ref().unwrap() as *const lico_markdown::Parsed;
    assert_eq!(ast_ptr_before, ast_ptr_after, "resize must reuse cached Parsed AST");
    assert!(pv(&a).lines.len() > wide_rows, "narrow relayout must wrap into more rows");
    assert_eq!(a.files_json()["preview"]["editing"], json!(false));
    assert_eq!(a.files_json()["preview"]["dirty"], json!(false));
}

#[test]
fn edit_toggle_typing_preview_and_save_reply_lifecycle() {
    let initial = "# Plan\nHello world.\n";
    let mut a = open_preview(None, md_reply("/srv/work/plan.md", initial, 1700), "/srv/work/plan.md");
    assert_eq!(pv(&a).mtime, Some(1700));
    assert!(pv(&a).editable());
    assert_eq!(spots(&a), [FileSpot::Back, FileSpot::Shape, FileSpot::Edit]);

    // Enter Edit mode via FileSpot::Edit
    a.files_spot(FileSpot::Edit);
    assert!(pv(&a).editing);
    assert!(!pv(&a).dirty);
    assert!(pv(&a).edit_buf.is_some());
    draw(&mut a);
    let active_spots = spots(&a);
    assert!(active_spots.starts_with(&[FileSpot::Back, FileSpot::Shape, FileSpot::Edit, FileSpot::Save]));
    assert!(active_spots.iter().any(|s| matches!(s, FileSpot::Fmt(_))));
    assert_eq!(a.files_json()["preview"]["editing"], json!(true));
    assert_eq!(a.files_json()["preview"]["rich_live"], json!(true));
    assert_eq!(a.files_json()["preview"]["dirty"], json!(false));

    // Type via IME commit path (newline + markdown line) and verify dirty state
    assert!(a.files_edit_commit("## Updated\n"));
    assert!(pv(&a).dirty);
    assert_eq!(a.files_json()["preview"]["dirty"], json!(true));

    // Backspace test on edit buffer
    let ed = a.files_mut().unwrap().preview.as_mut().unwrap().edit_buf.as_mut().unwrap();
    ed.put("x");
    assert!(ed.backspace());
    let edited_text = ed.text().to_string();
    assert!(edited_text.starts_with("## Updated\n# Plan\n"));

    // Toggle Edit -> Preview: unsaved edits re-parse & render immediately with dirty preserved
    a.files_spot(FileSpot::Edit);
    assert!(!pv(&a).editing);
    assert!(pv(&a).dirty);
    assert_eq!(pv(&a).text, edited_text);
    assert_eq!(pv(&a).lines[0], "Updated");
    assert!(notice(&a).contains("Unsaved edits kept in preview"));
    assert!(a.files_view(a.ui.panel.as_ref().unwrap()).0.contains(" *"));

    // First Esc in dirty preview warns instead of discarding
    assert!(a.files_edit_escape());
    assert!(pv(&a).dirty);
    assert!(notice(&a).contains("Unsaved changes"));
    // Second Esc allows leaving preview
    assert!(!a.files_edit_escape());

    // Simulate successful folder.write reply clearing dirty & updating mtime/size
    let saved_copy = edited_text.clone();
    a.on_folder_write_done(
        1,
        "/srv/work/plan.md",
        &saved_copy,
        json!({"ok": 1, "path": "/srv/work/plan.md", "size": saved_copy.len(), "mtime": 1705}),
    );
    assert!(!pv(&a).dirty);
    assert!(!pv(&a).saving);
    assert_eq!(pv(&a).mtime, Some(1705));
    assert_eq!(pv(&a).size, saved_copy.len() as u64);
    assert!(notice(&a).contains("Saved plan.md"));
}

#[test]
fn modified_externally_preserves_unsaved_text_and_dirty_flag() {
    let mut a = open_preview(None, md_reply("/srv/work/note.md", "orig\n", 10), "/srv/work/note.md");
    a.files_edit_toggle();
    assert!(a.files_edit_commit("new "));
    let draft = pv(&a).edit_buf.as_ref().unwrap().text().to_string();
    assert!(pv(&a).dirty);

    a.on_folder_write_done(1, "/srv/work/note.md", &draft, json!({"ok": 0, "error": "modified_externally"}));
    assert!(pv(&a).dirty, "conflict must keep dirty true");
    assert!(!pv(&a).saving);
    assert_eq!(pv(&a).edit_buf.as_ref().unwrap().text(), draft.as_str());
    assert!(notice(&a).contains("changed on disk"));
}

#[test]
fn truncated_binary_and_ssh_files_refuse_editing() {
    // Truncated (>64 KiB)
    let mut trunc = md_reply("/srv/work/big.md", "partial", 1);
    trunc["truncated"] = json!(true);
    let mut a = open_preview(None, trunc, "/srv/work/big.md");
    assert!(!pv(&a).editable());
    assert!(!spots(&a).contains(&FileSpot::Edit));
    a.files_edit_toggle();
    assert!(!pv(&a).editing);
    assert!(notice(&a).contains("truncated"));

    // Binary
    let bin = json!({"ok": 1, "path": "/srv/work/a.bin", "cwd": "/srv/work", "name": "a.bin", "size": 4, "binary": true, "truncated": false, "text": ""});
    let mut b = open_preview(None, bin, "/srv/work/a.bin");
    assert!(!pv(&b).editable());
    b.files_edit_toggle();
    assert!(!pv(&b).editing);
    assert!(notice(&b).contains("Binary"));

    // SSH remote
    let mut c = open_preview(Some("devbox"), md_reply("/srv/work/r.md", "remote\n", 1), "/srv/work/r.md");
    assert!(!pv(&c).editable());
    assert!(!spots(&c).contains(&FileSpot::Edit));
    c.files_edit_toggle();
    assert!(!pv(&c).editing);
    assert!(notice(&c).contains("Remote SSH"));
}

#[test]
fn monospace_korean_mixed_click_caret_and_backspace_are_pixel_exact() {
    let doc = "# 제목 테스트\n한글과 English 혼합 문장입니다\t탭 뒤 텍스트";
    let mut a = open_preview(None, md_reply("/srv/work/ko.md", doc, 100), "/srv/work/ko.md");
    a.files_spot(FileSpot::Shape); // raw monospace editor mode
    a.files_spot(FileSpot::Edit);
    draw(&mut a);

    let geom = pv(&a).edit_geom.clone();
    let [_, y0, _, _] = geom.rect.unwrap();
    let row_idx = 1usize; // second line: Korean + English + tab
    let rs = geom.row_spans.iter().find(|r| r.row_idx == row_idx).expect("row spans cached").clone();
    let raw = &doc[rs.start..rs.end];
    assert!(raw.starts_with("한글과 English"));
    let click_y = y0 + (row_idx as f32 + 0.5) * geom.row_h;

    let mut checked = 0usize;
    for (rel, ch) in raw.char_indices() {
        let exp = expanded_byte_of_raw(raw, rel);
        let Some(&(gs, _ge, gx0, gx1)) = rs.spans.iter().find(|g| g.0 == exp) else { continue };
        assert_eq!(gs, exp);
        let line_w = rs.spans.last().map_or(0.0, |s| s.3);
        let cx = geom.text_x + x_of_raw_byte(raw, rel, &rs.spans, line_w);
        assert!((cx - (geom.text_x + gx0)).abs() < 0.5, "caret drift at char {ch:?} (rel {rel}): cx={cx}, gx={}", geom.text_x + gx0);

        // Clicking left half of glyph places cursor right BEFORE `ch`.
        let click_x = geom.text_x + gx0 + (gx1 - gx0) * 0.2;
        assert!(a.files_edit_mouse_press(click_x, click_y));
        assert_eq!(pv(&a).edit_buf.as_ref().unwrap().cursor(), rs.start + rel, "click before {ch:?}");
        a.files_edit_mouse_release();
        checked += 1;
    }
    assert!(checked >= 20, "expected to verify >= 20 characters on Korean+mixed line, got {checked}");

    // Clicking the last character's right half and pressing Backspace removes that exact character.
    let (last_rel, last_ch) = raw.char_indices().last().unwrap();
    let last_exp = expanded_byte_of_raw(raw, last_rel);
    let last_span = rs.spans.iter().find(|g| g.0 == last_exp).copied().unwrap();
    let after_x = geom.text_x + last_span.2 + (last_span.3 - last_span.2) * 0.8;
    assert!(a.files_edit_mouse_press(after_x, click_y));
    assert_eq!(pv(&a).edit_buf.as_ref().unwrap().cursor(), rs.end);
    a.files_edit_mouse_release();
    assert!(a.files_mut().unwrap().preview.as_mut().unwrap().edit_buf.as_mut().unwrap().backspace());
    let mut expected = doc.to_string();
    expected.pop();
    assert_eq!(last_ch, '트');
    assert_eq!(pv(&a).edit_buf.as_ref().unwrap().text(), expected.as_str());

    // Caret/click round-trip on tab midpoint snaps to exact start/end.
    assert_eq!(raw_byte_of_expanded("a\tb", 0), 0);
    assert_eq!(raw_byte_of_expanded("a\tb", 1), 1);
    assert_eq!(raw_byte_of_expanded("a\tb", 2), 1);
    assert_eq!(raw_byte_of_expanded("a\tb", 3), 2);
    assert_eq!(raw_byte_of_expanded("a\tb", 4), 2);
}

#[test]
fn files_edit_paint_never_translates_file_contents_and_handles_preedit() {
    use lico_gui_primitives::lang::{scoped, Lang};

    let doc = "Save\nEdit\nClose\n";
    let mut a_en = open_preview(None, md_reply("/srv/work/ui_words.txt", doc, 10), "/srv/work/ui_words.txt");
    a_en.files_edit_toggle();
    let mut buf_en = vec![0u32; W * H];
    {
        let _g = scoped(Lang::English);
        let body = a_en.files_edit_body_bounds(300, W).unwrap();
        a_en.files_edit_paint(&mut buf_en, (W, H, 300), body, 1.0, &mut Vec::new());
    }

    let mut a_ko = open_preview(None, md_reply("/srv/work/ui_words.txt", doc, 10), "/srv/work/ui_words.txt");
    a_ko.files_edit_toggle();
    let mut buf_ko = vec![0u32; W * H];
    {
        let _g = scoped(Lang::Korean);
        let body = a_ko.files_edit_body_bounds(300, W).unwrap();
        a_ko.files_edit_paint(&mut buf_ko, (W, H, 300), body, 1.0, &mut Vec::new());
    }
    assert_eq!(buf_en, buf_ko, "editor canvas must never translate file contents via lang::say()");

    // Preedit split renders cleanly without altering edit_buf cursor.
    let ed = a_ko.files_mut().unwrap().preview.as_mut().unwrap().edit_buf.as_mut().unwrap();
    step_to_byte(ed, 2, false);
    let cursor_before = ed.cursor();
    a_ko.preedit = "한글".into();
    let body = a_ko.files_edit_body_bounds(300, W).unwrap();
    a_ko.files_edit_paint(&mut buf_ko, (W, H, 300), body, 1.0, &mut Vec::new());
    assert_eq!(pv(&a_ko).edit_buf.as_ref().unwrap().cursor(), cursor_before);
}

#[test]
fn persistent_file_tab_survives_session_switches_and_warns_before_discard() {
    let mut a = open_preview(None, md_reply("/srv/work/long_notes_document_name.md", "# Draft\nhello", 10), "/srv/work/long_notes_document_name.md");
    a.files_edit_toggle();
    assert!(a.files_edit_commit(" world"));
    let ed_cursor = pv(&a).edit_buf.as_ref().unwrap().cursor();
    let ed_text = pv(&a).edit_buf.as_ref().unwrap().text().to_string();
    assert!(a.files_tab_open() && a.files_tab_active());
    let (cap, dirty, editing) = a.files_tab_caption().unwrap();
    assert!(cap.ends_with("...") || cap.ends_with("... *"));
    assert!(cap.ends_with(" *") && dirty && editing);

    // Switching sessions calls panel_close() -> parks open editor into files_tab!
    a.panel_close();
    assert!(a.ui.panel.is_none());
    assert!(a.files_tab_open() && !a.files_tab_active());
    assert_eq!(a.files_tab_caption(), Some((cap.clone(), true, true)));

    // Re-opening same path while parked preserves unsaved edits & cursor instead of reloading from disk.
    a.files_open_preview_from(None, "/srv/work", "/srv/work/long_notes_document_name.md", false);
    assert!(a.files_tab_active());
    assert!(pv(&a).editing && pv(&a).dirty);
    assert_eq!(pv(&a).edit_buf.as_ref().unwrap().text(), ed_text.as_str());
    assert_eq!(pv(&a).edit_buf.as_ref().unwrap().cursor(), ed_cursor);

    // Park again and click close on File tab while dirty: first click activates & warns!
    a.panel_close();
    assert!(!a.files_tab_active());
    a.files_tab_close();
    assert!(a.files_tab_open() && a.files_tab_active());
    assert!(pv(&a).edit_warn_esc);
    assert!(notice(&a).contains("Unsaved changes"));
    assert_eq!(pv(&a).edit_buf.as_ref().unwrap().text(), ed_text.as_str());

    // Second close discards cleanly.
    a.files_tab_close();
    assert!(!a.files_tab_open() && !a.files_tab_active());
    assert!(a.ui.panel.is_none());

    // Clean preview left explicitly via Back/files_leave_preview leaves NO stale tab.
    let mut b = open_preview(None, md_reply("/srv/work/clean.md", "# Clean\n", 10), "/srv/work/clean.md");
    b.files_mut().unwrap().preview_from_sidebar = true;
    assert!(b.files_tab_open());
    b.files_leave_preview();
    assert!(!b.files_tab_open(), "explicit Back/Esc on clean preview must not leave a stale tab");
}

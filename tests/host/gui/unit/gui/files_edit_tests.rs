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

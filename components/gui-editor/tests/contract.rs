//! Public contract tests for `lico-gui-editor` using only public items.

use lico_gui_editor::{hidden, normalise, wide, Editor, Move, Parked, PictureStore, MAX_ROWS, MAX_TEXT, PASTE_FETCH};

#[derive(Default)]
struct SpyPictures {
    forgotten: Vec<String>,
}

impl PictureStore for SpyPictures {
    fn forget(&mut self, session: &str) {
        self.forgotten.push(session.to_string());
    }
}

#[test]
fn contract_constants_and_text_helpers() {
    assert_eq!(MAX_TEXT, lico_core::wire::MAX_INPUT_TEXT);
    assert_eq!(MAX_ROWS, 8);
    assert_eq!(PASTE_FETCH, 4 * MAX_TEXT);
    assert!(wide('한') && !wide('a'));
    assert!(hidden('\u{202E}') && !hidden('a'));
    assert_eq!(normalise("hi\r\n\u{202E}there"), ("hi\nthere".to_string(), 1));
    assert_eq!(Parked::typed("abc").text(), "abc");
}

#[test]
fn contract_editing_selection_undo_and_recall() {
    let mut ed: Editor = Editor::default();
    assert!(ed.is_empty());
    assert!(ed.put("hello world"));
    assert_eq!(ed.text(), "hello world");
    assert_eq!(ed.cursor(), 11);

    ed.move_cursor(true, Move::WordLeft);
    assert_eq!(ed.selected_text().as_deref(), Some("world"));
    assert!(ed.replace_span(6, 11, "rust"));
    assert_eq!(ed.text(), "hello rust");
    assert!(ed.undo());
    assert_eq!(ed.text(), "hello world");
    assert!(ed.redo());
    assert_eq!(ed.text(), "hello rust");

    let sent = ed.prepare_send("s1");
    assert_eq!(sent.as_deref(), Some("hello rust"));
    assert!(ed.is_empty());
    ed.up_or_recall(false, "s1");
    assert_eq!(ed.text(), "hello rust");
    ed.down_or_recall(false, "s1");
    assert!(ed.is_empty());
}

#[test]
fn contract_forget_notifies_picture_store_and_clears_session_state() {
    let mut ed = Editor::<SpyPictures>::default();
    ed.put("sent-1");
    assert_eq!(ed.prepare_send("s1").as_deref(), Some("sent-1"));
    ed.put("draft-1");
    ed.park("s1", "");
    ed.put("draft-2");
    ed.park("s2", "");

    ed.forget("s1");
    assert_eq!(ed.pictures.forgotten, vec!["s1"]);
    assert_eq!(ed.sent_count("s1"), 0);
    ed.resume("s1");
    assert!(ed.is_empty());
    ed.resume("s2");
    assert_eq!(ed.text(), "draft-2");
    let dump = ed.dump("s2");
    assert_eq!(dump["text"], "draft-2");
}

#[test]
fn contract_atomic_image_tokens_and_tinting() {
    use lico_gui_editor::tokens::{find_tokens, snap_cursor, tint, token_after, token_before, token_containing, TOKEN_ARGB, TOKEN_INK, TOKEN_LEN};
    assert_eq!((TOKEN_LEN, TOKEN_ARGB), (16, 0xFF82_CAFF));
    let mut ed: Editor = Editor::default();
    assert!(ed.put("Compare [image_00000001] with [image_00000002]"));
    let spans = find_tokens(ed.text());
    assert_eq!(spans.len(), 2);
    assert_eq!(token_containing(ed.text(), spans[0].start + 3), Some(spans[0].clone()));
    assert_eq!(token_before(ed.text(), spans[0].end), Some(spans[0].clone()));
    assert_eq!(token_after(ed.text(), spans[1].start), Some(spans[1].clone()));
    assert_eq!(snap_cursor(ed.text(), spans[0].start + 2, false), spans[0].start);
    assert_eq!(snap_cursor(ed.text(), spans[0].start + 2, true), spans[0].end);

    assert!(ed.backspace());
    assert_eq!(ed.text(), "Compare [image_00000001] with ");
    assert!(ed.undo());
    assert_eq!(ed.text(), "Compare [image_00000001] with [image_00000002]");
    assert_eq!(ed.token_at_point(0, 0), None);
    let attrs = tint(cosmic_text::AttrsList::new(&cosmic_text::Attrs::new()), ed.text());
    assert_eq!(attrs.get_span(spans[0].start).color_opt, Some(TOKEN_INK));
}

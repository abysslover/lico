//! What a drop does to the chat that is open. The protocol is tested in `lico_screen::clipboard::drag`, the real window in `tests/stage/tests/all/window/input/picture_paste.rs`.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;

use super::super::scroll_oracle::app;
use super::super::ui::Row;
use super::*;
use lico_screen::fit::Image;

fn window(provider: &str) -> App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row { session: "s".into(), name: "s".into(), provider: provider.into(), state: "running".into(), generation: 1, ..Default::default() }];
    a.session = "s".into();
    a
}

fn image(bytes: usize) -> Image {
    Image { bytes: vec![7; bytes], width: 64, height: 48, smaller: false }
}

fn let_go(a: &mut App, dropped: Dropped) {
    a.on_drag(Signal::Over);
    a.on_drag(Signal::Let(Ok(dropped)));
    assert!(!a.ui.drag.over, "the frame goes with the drop");
}

fn files(names: &[&str], picture: Option<Image>) -> Dropped {
    Dropped::Files { paths: names.iter().map(PathBuf::from).collect(), shows: picture.map_or(Shows::Nothing, Shows::Picture) }
}

fn note(a: &App) -> Option<String> {
    a.ed.dump(&a.session)["note"].as_str().map(String::from)
}

#[test]
fn a_picture_becomes_the_chip_of_the_chat_of_every_program_and_the_text_in_the_box_stays() {
    for provider in ["claude", "codex", "agy", "local"] {
        for dropped in [Dropped::Picture(image(900)), files(&["/tmp/cat.jpg"], Some(image(900)))] {
            let mut a = window(provider);
            a.ed.set("what is this".into());
            let_go(&mut a, dropped);
            assert_eq!(a.ed.pictures.chip_line("s").as_deref(), Some("[picture 1 KiB, 64x48] - Esc removes it"), "{provider}");
            assert_eq!((a.ed.text(), note(&a)), ("what is this", None));
            let_go(&mut a, Dropped::Picture(image(5000)));
            assert_eq!((a.ed.pictures.chip_line("s").as_deref(), note(&a)), (Some("[2 pictures: 1 KiB, 64x48 | 5 KiB, 64x48] - Esc removes the last"), None), "a second one stands beside the first");
        }
    }
}

#[test]
fn a_chat_that_takes_no_picture_gets_the_path_of_a_file_and_a_sentence_for_a_picture_of_a_page() {
    for provider in ["", "terminal"] {
        let mut a = window(provider);
        let_go(&mut a, files(&["/tmp/cat.jpg"], Some(image(900))));
        assert_eq!((a.ed.text(), a.ed.pictures.has("s")), ("/tmp/cat.jpg ", false), "{provider}");
        let_go(&mut a, Dropped::Picture(image(900)));
        assert_eq!((note(&a).as_deref(), a.ed.pictures.has("s")), (Some("This chat does not take pictures."), false));
        assert_eq!(a.ed.text(), "/tmp/cat.jpg ");
    }
}

#[test]
fn paths_go_in_at_the_cursor_quoted_and_apart_from_the_words_around_them_and_nothing_is_sent() {
    let mut a = window("claude");
    a.ed.set("look at".into());
    let_go(&mut a, files(&["/tmp/a.txt", "/tmp/my file's.pdf", "/tmp/\u{ac00}\u{b098}.md", "/tmp/$(id).txt"], None));
    assert_eq!(a.ed.text(), "look at /tmp/a.txt '/tmp/my file'\\''s.pdf' /tmp/\u{ac00}\u{b098}.md '/tmp/$(id).txt' ");
    let_go(&mut a, Dropped::Text("and\nthis".into()));
    assert!(a.ed.text().ends_with(".txt' and\nthis"), "{:?}: a text goes in as it is", a.ed.text());
    assert!(a.pending_inputs.is_empty(), "a drop never sends");
}

#[test]
fn a_name_that_cannot_be_typed_gets_a_sentence_and_no_path() {
    for name in [b"/tmp/a\nb".to_vec(), b"/tmp/\x1b[201~x".to_vec(), b"/tmp/\xff".to_vec()] {
        let mut a = window("claude");
        let_go(&mut a, Dropped::Files { paths: vec!["/tmp/fine".into(), OsString::from_vec(name).into()], shows: Shows::Nothing });
        assert_eq!((a.ed.text(), note(&a).as_deref()), ("", Some(ODD_NAME)));
    }
}

fn row(session: &str, ssh_host: &str) -> Row {
    Row { session: session.into(), name: session.into(), provider: "local".into(), state: "running".into(), generation: 1, ssh_host: ssh_host.into(), ..Default::default() }
}

fn copying(session: &str, after: Option<&'static str>) -> Copying {
    Copying { number: 1, session: session.into(), host: "far".into(), after }
}

#[test]
fn files_for_a_chat_on_another_computer_go_in_as_the_paths_of_their_copies_and_only_into_that_chat() {
    let mut a = window("local");
    a.ui.rows = vec![row("s", "far"), row("t", "")];
    let_go(&mut a, files(&["/tmp/a.png"], Some(image(900))));
    assert!(a.ed.pictures.has("s"), "the picture itself travels, so it is taken there too");
    // under way: the line under the box says so, also while the person types on
    a.ui.drag.copying.push(copying("s", None));
    a.ed.set("look at".into());
    assert_eq!(a.chip_prompt(40, 3).note.as_deref(), Some("Copying to far ..."));
    // the person went to another chat: nothing is put there, and the paths are in the first one when it is open again
    a.session = "t".into();
    a.ed.set("other".into());
    assert_ne!(a.chip_prompt(40, 3).note.as_deref(), Some("Copying to far ..."));
    a.on_placed(copying("s", Some(AS_PATH)), &json!({"ok": 1, "paths": ["/tmp/lico-files-x/a b.txt", "/tmp/lico-files-x/c.txt"], "ssh_host": "far"}));
    assert!(a.ui.drag.copying.is_empty() && a.ed.text() == "other");
    a.session = "s".into();
    a.ed.set("look at".into());
    a.put_arrived();
    assert_eq!((a.ed.text(), note(&a).as_deref()), ("look at '/tmp/lico-files-x/a b.txt' /tmp/lico-files-x/c.txt ", Some(AS_PATH)));
    a.put_arrived();
    assert!(a.ui.drag.arrived.is_empty() && a.ed.text().matches("c.txt").count() == 1, "once");
    // a chat that is gone takes its paths with it
    a.on_placed(copying("gone", None), &json!({"ok": 1, "paths": ["/tmp/z"]}));
    assert!(a.ui.drag.arrived.is_empty() && !a.ed.text().contains("/tmp/z"));
}

#[test]
fn a_copy_that_failed_says_why_and_puts_nothing_in_the_box() {
    let mut a = window("claude");
    a.ui.rows[0].ssh_host = "far".into();
    let_go(&mut a, files(&["/tmp/a.txt"], None)); // no host answers in this window
    assert_eq!((a.ed.text(), note(&a).as_deref(), a.ui.drag.copying.len()), ("", Some("Not copied: far did not take it."), 0));
    for (code, part) in [("ssh_unreachable", "far did not answer"), ("too_large", "256 MiB"), ("file_not_regular", "folder"), ("file_missing", "cannot be read"), ("remote_full", "no room"), ("remote_timeout", "too long"), ("remote_unsupported", "Linux on Intel, AMD or ARM")] {
        a.on_placed(copying("s", None), &json!({"ok": 0, "error": code}));
        assert!(note(&a).is_some_and(|n| n.contains(part)) && a.ed.is_empty(), "{code}: {:?}", note(&a));
    }
}

#[test]
fn a_picture_that_was_over_the_limit_says_what_became_of_it() {
    let mut a = window("local");
    let_go(&mut a, files(&["/tmp/big.png"], Some(Image { smaller: true, ..image(900) })));
    assert_eq!((note(&a), a.ed.text()), (None, ""));
    assert!(a.ed.pictures.chip_line("s").is_some_and(|line| line.contains(", made smaller] - Esc removes it")), "{:?}", a.ed.pictures.chip_line("s"));
    let_go(&mut a, Dropped::Files { paths: vec!["/tmp/big.webp".into()], shows: Shows::TooLarge });
    assert_eq!((note(&a).as_deref(), a.ed.text()), (Some(AS_PATH), "/tmp/big.webp "));
    let mut other = window("");
    let_go(&mut other, Dropped::Files { paths: vec!["/tmp/big.webp".into()], shows: Shows::TooLarge });
    assert_eq!((note(&other), other.ed.text()), (None, "/tmp/big.webp "), "a chat that takes no picture gets a path as ever");
}

#[test]
fn what_the_source_could_not_give_is_said_in_one_sentence() {
    for (reason, said) in [("too_large", TOO_LARGE), ("timeout", TIMEOUT), ("bad_image", UNKNOWN), ("empty", UNKNOWN)] {
        let mut a = window("claude");
        a.on_drag(Signal::Let(Err(ClipError::new(reason, ""))));
        assert_eq!(note(&a).as_deref(), Some(said));
    }
}

#[test]
fn only_an_open_chat_takes_a_drop_and_the_frame_is_there_only_while_one_is_held_over_it() {
    let (w, h) = (200, 100);
    let drawn = |a: &mut App| {
        let mut buf = vec![0u32; w * h];
        let framed = a.draw_drop_frame(&mut buf, w, h, [50.0, 10.0, 200.0, 90.0], 1.0);
        let blue = buf.iter().filter(|p| **p == FRAME).count();
        assert_eq!(framed, blue > 0);
        (a.ui.drag.takes.load(Ordering::Relaxed), blue)
    };
    let ring = 150 * 80 - 142 * 72;
    let mut a = window("claude");
    assert_eq!(drawn(&mut a), (true, 0));
    a.dirty = false;
    a.on_drag(Signal::Over);
    assert!(a.dirty && drawn(&mut a) == (true, ring));
    a.dirty = false;
    a.on_drag(Signal::Left);
    assert!(a.dirty && drawn(&mut a) == (true, 0));
    let mut none = window("claude");
    none.session.clear();
    let mut held = window("claude");
    held.ui.rows[0].held_by = "codex".into();
    let mut composing = window("claude");
    composing.preedit = "\u{314e}".into();
    for (why, mut a) in [("no chat", none), ("another program drives it", held), ("a letter is being composed", composing)] {
        a.on_drag(Signal::Over);
        assert_eq!(drawn(&mut a), (false, 0), "{why}");
        a.on_drag(Signal::Let(Ok(Dropped::Picture(image(900)))));
        a.on_drag(Signal::Let(Ok(files(&["/tmp/a"], None))));
        assert_eq!((a.ed.text(), a.ed.pictures.has("s")), ("", false), "{why}");
    }
}

/// A GTK 4 program leaves our receiver after its first movement and goes on with winit: the late `Left` of the one must not take away the frame of the other.
#[test]
fn files_that_winit_names_keep_the_frame_and_are_all_there_when_the_round_is_over() {
    let mut a = window("claude");
    a.on_drag(Signal::Over);
    assert!(a.ui_window_event(&WindowEvent::HoveredFile("/tmp/a".into())));
    a.on_drag(Signal::Left);
    assert!(a.ui.drag.held());
    a.dirty = false;
    assert!(a.ui_window_event(&WindowEvent::HoveredFileCancelled));
    assert!(a.dirty && !a.ui.drag.held());
    a.ui_window_event(&WindowEvent::HoveredFile("/tmp/a".into()));
    for n in 0..FILES_MAX + 3 {
        a.ui_window_event(&WindowEvent::DroppedFile(format!("/tmp/{n}").into()));
    }
    assert!(!a.ui.drag.held() && a.ed.text().is_empty(), "nothing is done before the round is over");
    assert_eq!((a.ui.drag.let_go.len(), a.ui.drag.let_go[1].to_str()), (FILES_MAX, Some("/tmp/1")));
    a.take_dropped_files();
    assert!(a.ui.drag.let_go.is_empty());
}

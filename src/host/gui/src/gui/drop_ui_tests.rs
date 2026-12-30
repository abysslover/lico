//! Slice 5 unit tests for drag-and-drop: 1..N image files copied verbatim into `.lico/images/` (zero downscale,
//! ordered `[image_NNNNNNNN]` tokens), mixed image + non-image drops, SSH image mirror & `files.place`,
//! drop frame gating, and winit round batching.

use std::ffi::OsString;

use lico_host::handoff::Scratch;
use lico_os::unix::ffi::OsStringExt as _;
use lico_screen::clipboard::x_support::fake_png;
use lico_screen::fit::Image;

use super::super::scroll_oracle::app;
use super::super::ui::Row;
use super::*;

fn window(provider: &str, cwd: &Path) -> App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row {
        session: "s".into(),
        name: "s".into(),
        provider: provider.into(),
        state: "running".into(),
        generation: 1,
        cwd: cwd.to_string_lossy().into(),
        ..Default::default()
    }];
    a.session = "s".into();
    a
}

fn web_image(bytes: Vec<u8>) -> Image {
    Image { bytes, width: 64, height: 48, smaller: false }
}

fn let_go(a: &mut App, dropped: Dropped) {
    a.on_drag(Signal::Over);
    a.on_drag(Signal::Let(Ok(dropped)));
    assert!(!a.ui.drag.over, "the frame goes with the drop");
}

fn files(paths: Vec<PathBuf>) -> Dropped {
    Dropped::Files { paths, shows: Shows::Nothing }
}

fn note(a: &App) -> Option<String> {
    a.ed.dump(&a.session)["note"].as_str().map(String::from)
}

fn sample_jpeg() -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0xFF, 0xD9]
}

fn sample_webp() -> Vec<u8> {
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&12u32.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(b"VP8 ");
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

#[test]
fn dropping_multiple_image_files_copies_verbatim_and_inserts_ordered_tokens() {
    let src = Scratch::new("drop_src");
    let p1 = src.0.join("one.png");
    let p2 = src.0.join("two.jpg");
    let p3 = src.0.join("three.webp");
    let p4 = src.0.join("four.png");
    let p5 = src.0.join("five.png");
    let bytes1 = fake_png(120, 80, 1024);
    let bytes2 = sample_jpeg();
    let bytes3 = sample_webp();
    let bytes4 = fake_png(9000, 9000, 2048); // > 8000 px: zero downscale!
    let bytes5 = fake_png(64, 64, 512);
    std::fs::write(&p1, &bytes1).unwrap();
    std::fs::write(&p2, &bytes2).unwrap();
    std::fs::write(&p3, &bytes3).unwrap();
    std::fs::write(&p4, &bytes4).unwrap();
    std::fs::write(&p5, &bytes5).unwrap();

    for provider in ["claude", "codex", "agy", "local"] {
        let proj = Scratch::new(&format!("drop_proj_{provider}"));
        let mut a = window(provider, &proj.0);
        a.ed.set("compare".into());
        let_go(&mut a, files(vec![p1.clone(), p2.clone(), p3.clone(), p4.clone(), p5.clone()]));
        assert_eq!(
            a.ed.text(),
            "compare [image_00000001] [image_00000002] [image_00000003] [image_00000004] [image_00000005]",
            "{provider}"
        );
        assert_eq!(note(&a), None);
        let img_dir = proj.0.join(".lico/images");
        assert_eq!(std::fs::read(img_dir.join("image_00000001.png")).unwrap(), bytes1);
        assert_eq!(std::fs::read(img_dir.join("image_00000002.jpg")).unwrap(), bytes2);
        assert_eq!(std::fs::read(img_dir.join("image_00000003.webp")).unwrap(), bytes3);
        assert_eq!(std::fs::read(img_dir.join("image_00000004.png")).unwrap(), bytes4);
        assert_eq!(std::fs::read(img_dir.join("image_00000005.png")).unwrap(), bytes5);
    }
}

#[test]
fn mixed_drop_turns_images_into_tokens_and_other_files_into_quoted_paths() {
    let proj = Scratch::new("drop_mixed");
    let img = proj.0.join("shot.png");
    let doc = proj.0.join("my note.txt");
    std::fs::write(&img, fake_png(32, 32, 256)).unwrap();
    std::fs::write(&doc, b"hello").unwrap();

    let mut a = window("claude", &proj.0);
    let_go(&mut a, files(vec![img, doc.clone()]));
    assert!(a.ed.text().contains("[image_00000001]"), "{}", a.ed.text());
    assert!(a.ed.text().contains(&format!("'{}'", doc.display())), "{}", a.ed.text());
}

#[test]
fn web_dragged_picture_saves_as_token_and_non_picture_chat_keeps_paths() {
    let proj = Scratch::new("drop_web");
    let png = fake_png(48, 48, 512);
    let img_path = proj.0.join("cat.png");
    std::fs::write(&img_path, &png).unwrap();

    let mut a = window("claude", &proj.0);
    let_go(&mut a, Dropped::Picture(web_image(png.clone())));
    assert_eq!(a.ed.text(), "[image_00000001]");
    assert_eq!(std::fs::read(proj.0.join(".lico/images/image_00000001.png")).unwrap(), png);

    for provider in ["", "terminal"] {
        let mut b = window(provider, &proj.0);
        let_go(&mut b, files(vec![img_path.clone()]));
        assert_eq!(b.ed.text(), format!("{} ", img_path.display()), "{provider}");
        let_go(&mut b, Dropped::Picture(web_image(png.clone())));
        assert_eq!(note(&b).as_deref(), Some("This chat does not take pictures."));
    }
}

#[test]
fn paths_go_in_at_the_cursor_quoted_and_control_names_are_refused() {
    let proj = Scratch::new("drop_paths");
    let mut a = window("claude", &proj.0);
    a.ed.set("look at".into());
    let_go(&mut a, files(vec!["/tmp/a.txt".into(), "/tmp/my file's.pdf".into(), "/tmp/\u{ac00}\u{b098}.md".into(), "/tmp/$(id).txt".into()]));
    assert_eq!(a.ed.text(), "look at /tmp/a.txt '/tmp/my file'\\''s.pdf' /tmp/\u{ac00}\u{b098}.md '/tmp/$(id).txt' ");
    let_go(&mut a, Dropped::Text("and\nthis".into()));
    assert!(a.ed.text().ends_with(".txt' and\nthis"));

    for name in [b"/tmp/a\nb".to_vec(), b"/tmp/\x1b[201~x".to_vec(), b"/tmp/\xff".to_vec()] {
        let mut b = window("claude", &proj.0);
        let_go(&mut b, files(vec!["/tmp/fine".into(), OsString::from_vec(name).into()]));
        assert_eq!((b.ed.text(), note(&b).as_deref()), ("", Some(ODD_NAME)));
    }
}

fn copying(session: &str, after: Option<&'static str>) -> Copying {
    Copying { number: 1, session: session.into(), host: "far".into(), after }
}

#[test]
fn ssh_non_image_files_use_files_place_and_copy_errors_are_explained() {
    let proj = Scratch::new("drop_ssh");
    let mut a = window("local", &proj.0);
    a.ui.rows = vec![
        Row { session: "s".into(), name: "s".into(), provider: "local".into(), state: "running".into(), generation: 1, ssh_host: "far".into(), ..Default::default() },
        Row { session: "t".into(), name: "t".into(), provider: "local".into(), state: "running".into(), generation: 1, ..Default::default() },
    ];
    a.ui.drag.copying.push(copying("s", None));
    a.ed.set("look at".into());
    assert_eq!(a.chip_prompt(40, 3).note.as_deref(), Some("Copying to far ..."));
    a.session = "t".into();
    a.ed.set("other".into());
    assert_ne!(a.chip_prompt(40, 3).note.as_deref(), Some("Copying to far ..."));
    a.on_placed(copying("s", None), &json!({"ok": 1, "paths": ["/tmp/lico-files-x/a b.txt", "/tmp/lico-files-x/c.txt"], "ssh_host": "far"}));
    assert!(a.ui.drag.copying.is_empty() && a.ed.text() == "other");
    a.session = "s".into();
    a.ed.set("look at".into());
    a.put_arrived();
    assert_eq!(a.ed.text(), "look at '/tmp/lico-files-x/a b.txt' /tmp/lico-files-x/c.txt ");

    a.ed.set(String::new());
    for (code, part) in [
        ("ssh_unreachable", "far did not answer"),
        ("too_large", "256 MiB"),
        ("file_not_regular", "folder"),
        ("file_missing", "cannot be read"),
        ("remote_full", "no room"),
        ("remote_timeout", "too long"),
        ("remote_unsupported", "Linux on Intel, AMD or ARM"),
    ] {
        a.on_placed(copying("s", None), &json!({"ok": 0, "error": code}));
        assert!(note(&a).is_some_and(|n| n.contains(part)) && a.ed.is_empty(), "{code}: {:?}", note(&a));
    }
}

#[test]
fn refusal_sentences_drop_frame_and_winit_round_batching() {
    let proj = Scratch::new("drop_frame");
    for (reason, said) in [("too_large", TOO_LARGE), ("timeout", TIMEOUT), ("bad_image", UNKNOWN), ("empty", UNKNOWN)] {
        let mut a = window("claude", &proj.0);
        a.on_drag(Signal::Let(Err(ClipError::new(reason, ""))));
        assert_eq!(note(&a).as_deref(), Some(said));
    }

    let (w, h) = (200, 100);
    let drawn = |a: &mut App| {
        let mut buf = vec![0u32; w * h];
        let framed = a.draw_drop_frame(&mut buf, w, h, [50.0, 10.0, 200.0, 90.0], 1.0);
        let blue = buf.iter().filter(|p| **p == FRAME).count();
        assert_eq!(framed, blue > 0);
        (a.ui.drag.takes.load(Ordering::Relaxed), blue)
    };
    let ring = 150 * 80 - 142 * 72;
    let mut a = window("claude", &proj.0);
    assert_eq!(drawn(&mut a), (true, 0));
    a.on_drag(Signal::Over);
    assert_eq!(drawn(&mut a), (true, ring));
    a.on_drag(Signal::Left);
    assert_eq!(drawn(&mut a), (true, 0));

    // Winit HoveredFile / DroppedFile round batching caps at FILES_MAX.
    a.on_drag(Signal::Over);
    assert!(a.ui_window_event(&WindowEvent::HoveredFile("/tmp/a".into())));
    a.on_drag(Signal::Left);
    assert!(a.ui.drag.held());
    assert!(a.ui_window_event(&WindowEvent::HoveredFileCancelled));
    assert!(!a.ui.drag.held());
    a.ui_window_event(&WindowEvent::HoveredFile("/tmp/a".into()));
    for n in 0..FILES_MAX + 3 {
        a.ui_window_event(&WindowEvent::DroppedFile(format!("/tmp/{n}").into()));
    }
    assert_eq!((a.ui.drag.let_go.len(), a.ui.drag.let_go[1].to_str()), (FILES_MAX, Some("/tmp/1")));
    a.take_dropped_files();
    assert!(a.ui.drag.let_go.is_empty());
}

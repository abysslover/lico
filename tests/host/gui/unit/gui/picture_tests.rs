//! Slice 5 unit tests for streaming clipboard image paste, inline `[image_NNNNNNNN]` token insertion,
//! zero-downscale multi-image storage (no 4-image cap, zero GUI RAM chip tray), atomic single-token deletion,
//! and `ENOSPC` handling.

use std::io::Read as _;
use std::path::PathBuf;

use lico_host::handoff::Scratch;
use lico_os::unix::net::UnixStream;
use lico_screen::clipboard::x_support::{fake_png, serve, Owner, Xvfb};
use serde_json::Value;

use super::super::scroll_oracle::app;
use super::super::ui::Row;
use super::*;

fn row(id: &str, provider: &str, cwd: &Path) -> Row {
    Row {
        session: id.into(),
        name: id.into(),
        provider: provider.into(),
        state: "running".into(),
        generation: 5,
        cwd: cwd.to_string_lossy().into(),
        ..Default::default()
    }
}

fn window(cwd: &Path) -> (App, UnixStream) {
    let mut app = app(1.0, false);
    app.ui.rows = vec![
        row("s-claude", "claude", cwd),
        row("s-codex", "codex", cwd),
        row("s-agy", "agy", cwd),
        row("s-local", "local", cwd),
        row("s-other", "", cwd),
    ];
    app.session = "s-claude".into();
    app.generation = 5;
    let (ours, host) = UnixStream::pair().unwrap();
    host.set_nonblocking(true).unwrap();
    app.sock = ours;
    (app, host)
}

fn asked(host: &mut UnixStream) -> Vec<Value> {
    let (mut text, mut buffer) = (String::new(), [0u8; 65536]);
    while let Ok(n @ 1..) = host.read(&mut buffer) {
        text.push_str(std::str::from_utf8(&buffer[..n]).unwrap());
    }
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn note(app: &App) -> Option<String> {
    app.ed.dump(&app.session)["note"].as_str().map(String::from)
}

fn sample_webp() -> Vec<u8> {
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&12u32.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(b"VP8 ");
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

fn sample_jpeg() -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0xFF, 0xD9]
}

// ------------------------------------------------------------------------------------------------------------------------ streaming clipboard paste (Xvfb)
#[test]
fn fetch_pasted_prefers_text_and_streams_png_jpeg_webp_verbatim_without_caps() {
    let x = Xvfb::start();
    let d = x.name.as_str();
    let scratch = Scratch::new("paste_stream");
    let store_dir = scratch.0.join(".lico/images");
    let png = fake_png(64, 48, 3000);
    let huge_header_png = fake_png(10_000, 10_000, 4096); // exceeds old 8000 px limit -> must save verbatim!
    let jpeg = sample_jpeg();
    let webp = sample_webp();

    let ask = |target: Option<(String, PathBuf)>| {
        let mut answer = fetch_pasted(Some(d), b"CLIPBOARD", 8192, target.clone());
        for _ in 0..10 {
            if !matches!(&answer, Pasted::ImageFile { result: Err(NOTHING), .. }) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
            answer = fetch_pasted(Some(d), b"CLIPBOARD", 8192, target.clone());
        }
        answer
    };

    // 1. Both text and image -> text wins.
    {
        let _owner = Owner::start(d, "CLIPBOARD", serve(vec![("UTF8_STRING", b"hello".to_vec()), ("image/png", png.clone())]));
        match ask(Some(("s".into(), store_dir.clone()))) {
            Pasted::Text(Ok(t)) => assert_eq!(t, "hello"),
            _ => panic!("expected text to win over image"),
        }
    }

    // 2. PNG only -> streamed verbatim to image_00000001.png; image_target=None does not read image.
    {
        let _owner = Owner::start(d, "CLIPBOARD", serve(vec![("image/png", png.clone())]));
        match ask(Some(("s".into(), store_dir.clone()))) {
            Pasted::ImageFile { session, result: Ok(saved) } => {
                assert_eq!(session, "s");
                assert_eq!(saved.token, "[image_00000001]");
                assert_eq!(std::fs::read(&saved.path).unwrap(), png, "PNG saved byte-for-byte");
            }
            _ => panic!("expected streamed PNG file"),
        }
        match fetch_pasted(Some(d), b"CLIPBOARD", 8192, None) {
            Pasted::Text(Err("empty")) => {}
            _ => panic!("no image read when image_target is None"),
        }
    }

    // 3. JPEG only -> streamed verbatim to image_00000002.jpg.
    {
        let _owner = Owner::start(d, "CLIPBOARD", serve(vec![("image/jpeg", jpeg.clone())]));
        match ask(Some(("s".into(), store_dir.clone()))) {
            Pasted::ImageFile { result: Ok(saved), .. } => {
                assert_eq!(saved.token, "[image_00000002]");
                assert!(saved.path.ends_with("image_00000002.jpg"));
                assert_eq!(std::fs::read(&saved.path).unwrap(), jpeg);
            }
            _ => panic!("expected streamed JPEG file"),
        }
    }

    // 4. WebP only -> streamed verbatim to image_00000003.webp.
    {
        let _owner = Owner::start(d, "CLIPBOARD", serve(vec![("image/webp", webp.clone())]));
        match ask(Some(("s".into(), store_dir.clone()))) {
            Pasted::ImageFile { result: Ok(saved), .. } => {
                assert_eq!(saved.token, "[image_00000003]");
                assert!(saved.path.ends_with("image_00000003.webp"));
                assert_eq!(std::fs::read(&saved.path).unwrap(), webp);
            }
            _ => panic!("expected streamed WebP file"),
        }
    }

    // 5. 10000x10000 header PNG -> zero downscale / zero dimension cap.
    {
        let _owner = Owner::start(d, "CLIPBOARD", serve(vec![("image/png", huge_header_png.clone())]));
        match ask(Some(("s".into(), store_dir.clone()))) {
            Pasted::ImageFile { result: Ok(saved), .. } => {
                assert_eq!(saved.token, "[image_00000004]");
                assert_eq!(std::fs::read(&saved.path).unwrap(), huge_header_png);
            }
            _ => panic!("expected 10000x10000 PNG saved verbatim"),
        }
    }

    // 6. Invalid bytes under image/png -> BAD_IMAGE.
    {
        let _owner = Owner::start(d, "CLIPBOARD", serve(vec![("image/png", b"not an image at all".to_vec())]));
        match ask(Some(("s".into(), store_dir.clone()))) {
            Pasted::ImageFile { result: Err(why), .. } => assert_eq!(why, BAD_IMAGE),
            _ => panic!("expected BAD_IMAGE refusal"),
        }
    }
}

// ------------------------------------------------------------------------------------------------------------------------ multi-image tokens & atomic deletion
#[test]
fn pasting_more_than_four_images_inserts_ordered_inline_tokens_with_no_cap_and_atomic_backspace() {
    let dir = Scratch::new("multi_paste");
    let (mut app, mut host) = window(&dir.0);
    let png = fake_png(32, 32, 256);

    // Paste 6 images (exceeds old 4-image limit): all succeed and insert ordered tokens.
    for i in 1..=6 {
        assert_eq!(app.save_bytes_as_token(&png), None, "image {i} saved");
    }
    assert_eq!(
        app.ed.text(),
        "[image_00000001] [image_00000002] [image_00000003] [image_00000004] [image_00000005] [image_00000006]"
    );
    assert_eq!(app.editor_json()["picture"], Value::Null, "no RAM chip tray");
    assert_eq!(app.editor_json()["chip"], Value::Null);

    // Atomic Backspace removes ONLY the last token, leaving the first 5 intact; undo restores it!
    assert!(app.ed.backspace());
    assert_eq!(
        app.ed.text(),
        "[image_00000001] [image_00000002] [image_00000003] [image_00000004] [image_00000005] "
    );
    assert!(app.ed.undo());
    assert!(app.ed.text().ends_with("[image_00000006]"));

    // Sending sends plain `op: "input"` directly (no `picture.slot` round-trip).
    app.send_draft();
    let lines = asked(&mut host);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["op"], "input");
    assert!(lines[0]["text"].as_str().unwrap().contains("[image_00000006]"));
    assert!(lines[0].get("attachment").is_none());
}

#[test]
fn providers_and_session_switch_and_disk_full_error_handling() {
    let dir = Scratch::new("providers");
    let (mut app, _host) = window(&dir.0);
    let png = fake_png(16, 16, 128);

    // All 4 providers accept pictures; empty provider refuses.
    for session in ["s-claude", "s-codex", "s-agy", "s-local"] {
        app.session = session.into();
        assert!(app.chat_takes_pictures(), "{session}");
        assert_eq!(app.capture_input_reason(), None, "{session}");
    }
    app.session = "s-other".into();
    assert!(!app.chat_takes_pictures());
    assert_eq!(app.capture_input_reason(), Some("this chat does not take pictures"));
    assert_eq!(app.save_bytes_as_token(&png), Some(NO_PICTURES));

    // Late paste answer for another session is silently ignored.
    app.session = "s-claude".into();
    app.ui.paste_pending = true;
    app.on_paste_answer(Pasted::ImageFile {
        session: "s-codex".into(),
        result: Ok(SavedImage { id: 9, token: "[image_00000009]".into(), path: dir.0.join("x.png"), ext: "png", size: 64 }),
    });
    assert!(!app.ui.paste_pending && app.ed.is_empty());

    // ENOSPC error maps to DISK_FULL (both io::Error and ClipError reason "disk_full") and sets flash AND editor note.
    let enospc = std::io::Error::from_raw_os_error(28);
    assert_eq!(save_error_message(&enospc), DISK_FULL);
    assert_eq!(clip_error_message(&ClipError::new("disk_full", "No space left on device")), DISK_FULL);
    assert_eq!(clip_error_message(&ClipError::new("write_failed", "io error")), SAVE_FAILED);
    app.ui.paste_pending = true;
    app.on_paste_answer(Pasted::ImageFile { session: "s-claude".into(), result: Err(DISK_FULL) });
    assert_eq!(app.ui.flash.as_deref(), Some(DISK_FULL));
    assert_eq!(note(&app).as_deref(), Some(DISK_FULL));

    // Invalid bytes rejected with BAD_IMAGE.
    assert_eq!(app.save_bytes_as_token(b"plain text"), Some(BAD_IMAGE));
}

#[test]
fn image_batch_inserts_tokens_cleanly_between_existing_words() {
    let dir = Scratch::new("batch");
    let (mut app, _host) = window(&dir.0);
    app.ed.set("beforeafter".into());
    for _ in 0..5 {
        app.ed.move_cursor(false, lico_gui_editor::Move::Left);
    }
    app.on_paste_answer(Pasted::ImageBatch {
        session: "s-claude".into(),
        result: Ok(vec![
            SavedImage { id: 1, token: "[image_00000001]".into(), path: dir.0.join("1.png"), ext: "png", size: 64 },
            SavedImage { id: 2, token: "[image_00000002]".into(), path: dir.0.join("2.jpg"), ext: "jpg", size: 64 },
        ]),
    });
    assert_eq!(app.ed.text(), "before [image_00000001] [image_00000002] after");
    assert!(!app.drop_chip());
}

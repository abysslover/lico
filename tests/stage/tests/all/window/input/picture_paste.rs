//! Pasted and dragged pictures in the window (Slice 5 / M37):
//! - Ctrl+V streams PNG/JPEG/WebP verbatim into `.lico/images/` (zero downscale, no 4-image / 12 MiB cap),
//!   inserts atomic `[image_NNNNNNNN]` inline tokens at cursor, and expands to `[image_NNNNNNNN: /abs/path]` on send while transcript records clean tokens.
//! - Drag-and-drop handles 1..N images, mixed image + non-image drops, direct winit fallback, and Codex chats.
//! - Unified hover previews work in both the input editor (above box) and transcript.

use lico_stage::pictures::{forged_head, make_png};
use lico_stage::{drag_onto, lines, new_session, sent, wait_for, wait_until, Desk, Folder, Owners, Programs, Window};
use serde_json::{json, Value};
use std::path::PathBuf;
use x11rb::protocol::xproto::ConnectionExt as _;

const FRAME: u32 = 0x56B4FF;

fn fill_noise(len: usize, seed: u64) -> Vec<u8> {
    let mut s = seed | 1;
    (0..len)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 24) as u8
        })
        .collect()
}

fn both_programs(folder: &Folder) -> Vec<std::ffi::OsString> {
    Programs::new().with(folder, "claude", &[]).with(folder, "codex", &[]).args(folder)
}

fn editor(w: &Window) -> Value {
    w.ui()["editor"].take()
}

fn shown(w: &Window, note: &str) {
    w.until(|u| u["editor"]["note"] == note);
}

fn sent_user_texts(folder: &Folder) -> Vec<String> {
    sent(folder, "claude")
        .into_iter()
        .filter(|m| m["type"] == "user")
        .map(|m| m["message"]["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect::<String>())
        .collect()
}

fn fast_type(w: &Window, text: &str) {
    w.type_text(text);
    w.until(|u| u["editor"]["text"] == text);
}

fn start_sessions(desk: &Desk, with_codex: bool) -> (Window, PathBuf, PathBuf, Option<String>, String, String) {
    let log = desk.folder.join("log");
    let proj = desk.folder.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    let mut args = both_programs(&desk.folder);
    args.extend(["--log-dir".into(), log.clone().into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let codex = with_codex.then(|| new_session(&mut conn, "codex", json!({"cwd": proj})).0);
    let (a, _) = new_session(&mut conn, "claude", json!({"name": "alpha", "cwd": proj}));
    let (b, _) = new_session(&mut conn, "claude", json!({"name": "beta", "cwd": proj}));
    let w = desk.open();
    let expected = if with_codex { 3 } else { 2 };
    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == expected));
    (w, log, proj, codex, a, b)
}

#[test]
fn ctrl_v_streams_png_jpeg_webp_as_inline_tokens_without_cap_and_expands_on_send() {
    let png = make_png(40, 30, false).0;
    let desk = Desk::new();
    let (w, log, proj, _, sid, sid_b) = start_sessions(&desk, false);
    let mut owners = Owners::new(&w.display);

    w.click(w.tab_body(&sid));
    assert_eq!(w.ui()["selected"], sid);

    // plain text pastes as text
    owners.own(b"plain words", "clipboard", None);
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"] == "plain words");
    assert!(editor(&w)["picture"].is_null() && editor(&w)["chip"].is_null());
    w.key("ctrl+u");

    // Ctrl+V of PNG: streams verbatim to .lico/images/image_00000001.png and inserts inline token
    owners.png(&png);
    fast_type(&w, "what is this?");
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"] == "what is this? [image_00000001]");
    let img1 = proj.join(".lico/images/image_00000001.png");
    assert_eq!(std::fs::read(&img1).unwrap(), png, "original saved byte-for-byte");

    // Atomic BackSpace removes only the token, leaving surrounding text; Ctrl+Z restores it
    w.key("BackSpace");
    w.until(|u| u["editor"]["text"] == "what is this? ");
    w.key("ctrl+z");
    w.until(|u| u["editor"]["text"] == "what is this? [image_00000001]");

    // Shift+Insert reads PRIMARY (never carries PNG)
    owners.png(&png);
    w.key("shift+Insert");
    shown(&w, "Nothing to paste.");

    // Empty clipboard: Nothing to paste
    owners.nothing();
    w.key("ctrl+v");
    shown(&w, "Nothing to paste.");

    // Draft with token stays with its session across tab switches
    w.click(w.tab_body(&sid_b));
    w.until(|u| u["selected"] == sid_b && u["editor"]["text"] == "");
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid && u["editor"]["text"] == "what is this? [image_00000001]");

    // Enter sends expanded `[image_00000001: <abs_path>]` to Claude while transcript keeps clean `[image_00000001]`
    w.key("Return");
    let expected_wire = format!("what is this? [image_00000001: {}]", img1.display());
    let msgs = wait_for(|| {
        let m = sent_user_texts(&desk.folder);
        m.iter().any(|t| t == &expected_wire).then_some(m)
    });
    assert!(msgs.iter().any(|t| t == &expected_wire), "{msgs:?}");
    wait_until(|| lines(&log, &sid).iter().any(|l| l.contains("what is this? [image_00000001]")));
    assert_eq!(editor(&w)["text"], "");

    // Transcript hover resolves `[image_00000001]` to the saved file
    let tok_rect = wait_for(|| {
        w.ui()["links"]["names"]
            .as_array()?
            .iter()
            .find(|n| n["name"] == "[image_00000001]")
            .and_then(|n| n["rect"].as_array().cloned())
    });
    let tx = (tok_rect[0].as_f64().unwrap() + tok_rect[2].as_f64().unwrap()) / 2.0;
    let ty = (tok_rect[1].as_f64().unwrap() + tok_rect[3].as_f64().unwrap()) / 2.0;
    w.point((tx, ty));
    w.until(|u| u["links"]["hover"]["name"] == "[image_00000001]" && u["links"]["hover"]["path"] == img1.to_string_lossy().as_ref());
    w.until(|u| u["links"]["peek"]["rect"].is_array());

    // Paste 5 more images (PNG, JPEG, WebP, >8000px PNG, PNG): exceeds old 4-image cap, zero downscale!
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01];
    jpeg.extend(fill_noise(200, 17));
    let mut webp = b"RIFF".to_vec();
    webp.extend_from_slice(&12u32.to_le_bytes());
    webp.extend_from_slice(b"WEBP");
    webp.extend_from_slice(b"VP8 ");
    webp.extend_from_slice(&0u32.to_le_bytes());
    let wide = make_png(9000, 12, false).0;

    owners.own(&jpeg, "clipboard", Some("image/jpeg"));
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"].as_str().is_some_and(|t| t.contains("[image_00000002]")));
    owners.own(&webp, "clipboard", Some("image/webp"));
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"].as_str().is_some_and(|t| t.contains("[image_00000003]")));
    owners.png(&wide);
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"].as_str().is_some_and(|t| t.contains("[image_00000004]")));
    owners.png(&png);
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"].as_str().is_some_and(|t| t.contains("[image_00000005]")));
    w.key("ctrl+v");
    w.until(|u| u["editor"]["text"].as_str().is_some_and(|t| t.contains("[image_00000006]")));

    assert_eq!(std::fs::read(proj.join(".lico/images/image_00000002.jpg")).unwrap(), jpeg);
    assert_eq!(std::fs::read(proj.join(".lico/images/image_00000003.webp")).unwrap(), webp);
    assert_eq!(std::fs::read(proj.join(".lico/images/image_00000004.png")).unwrap(), wide, "9000px PNG kept verbatim");
}

#[test]
fn drag_and_drop_copies_images_verbatim_supports_multi_and_mixed_files_and_codex() {
    let desk = Desk::new();
    let (w, _, proj, codex, sid_a, _) = start_sessions(&desk, true);
    let codex = codex.unwrap();

    let photo = desk.folder.join("my photo.jpg");
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x11, 0x08];
    jpeg.extend_from_slice(&90u16.to_be_bytes());
    jpeg.extend_from_slice(&160u16.to_be_bytes());
    jpeg.extend(fill_noise(150_000, 23));
    std::fs::write(&photo, &jpeg).unwrap();
    let uri = format!("file://{}/my%20photo.jpg\r\n", desk.folder.path().display()).into_bytes();

    // no chat open -> refused
    assert!(!drag_onto(&w, vec![("text/uri-list", uri.clone())], false, None));

    // open Claude chat, drag JPEG -> blue frame while held, verbatim copy to .lico/images/image_00000001.jpg
    w.click(w.tab_body(&sid_a));
    fast_type(&w, "what is this?");
    let check_frame = || wait_until(|| w.display.pixel(1198, 400) == FRAME);
    assert!(drag_onto(&w, vec![("text/uri-list", uri.clone())], true, Some(&check_frame)));
    w.until(|u| u["editor"]["text"] == "what is this? [image_00000001]" && u["drag"]["over"] == false);
    let saved1 = proj.join(".lico/images/image_00000001.jpg");
    assert_eq!(std::fs::read(&saved1).unwrap(), jpeg);
    w.key("Return");
    let expected_wire = format!("what is this? [image_00000001: {}]", saved1.display());
    wait_until(|| sent_user_texts(&desk.folder).iter().any(|t| t == &expected_wire));

    // Chrome web-page drag (XdndTypeList + 2 MB INCR transfer) -> verbatim token
    let mut png = forged_head(40, 30);
    png.extend(fill_noise(2_000_000, 29));
    let web = vec![
        ("text/x-moz-url", b"x".to_vec()),
        ("text/plain", b"http://x.test/a.png".to_vec()),
        ("text/html", b"<img>".to_vec()),
        ("application/octet-stream", png.clone()),
    ];
    assert!(drag_onto(&w, web, true, None));
    w.until(|u| u["editor"]["text"] == "[image_00000002]");
    assert_eq!(std::fs::read(proj.join(".lico/images/image_00000002.png")).unwrap(), png);
    w.key("ctrl+u");

    // mixed drop: image + non-image -> image becomes token, non-image becomes quoted path, nothing sent
    let sent_n = sent_user_texts(&desk.folder).len();
    let mut mixed_uris = uri.clone();
    mixed_uris.extend_from_slice(b"file:///etc/hostname\r\n");
    assert!(drag_onto(&w, vec![("text/uri-list", mixed_uris)], true, None));
    w.until(|u| {
        u["editor"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("[image_00000003]") && t.contains("/etc/hostname"))
    });
    assert_eq!(sent_user_texts(&desk.folder).len(), sent_n);
    w.key("ctrl+u");

    // remove XdndProxy (GTK 4 / direct winit drop path) -> still copies verbatim as token
    {
        let (conn, _) = x11rb::connect(Some(&w.display.name)).unwrap();
        let proxy_a = conn.intern_atom(false, b"XdndProxy").unwrap().reply().unwrap().atom;
        conn.delete_property(w.id(), proxy_a).unwrap().check().unwrap();
    }
    assert!(drag_onto(&w, vec![("text/uri-list", uri.clone())], true, Some(&check_frame)));
    w.until(|u| u["editor"]["text"] == "[image_00000004]");
    w.key("ctrl+u");

    // Codex chat also accepts picture drop as `[image_NNNNNNNN]`
    w.click(w.tab_body(&codex));
    assert!(drag_onto(&w, vec![("text/uri-list", uri)], true, None));
    w.until(|u| u["editor"]["text"] == "[image_00000005]");
}

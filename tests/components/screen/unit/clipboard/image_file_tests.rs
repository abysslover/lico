//! Unit and Xvfb streaming tests for `clipboard::image_file`.

use super::*;
use crate::clipboard::x_support::{serve, Owner, Xvfb};
use crate::test_support::{mode_of, Scratch};

const IMG_ATOMS: ImageAtoms = ImageAtoms { png: 301, jpeg: 302, webp: 303 };

#[test]
fn target_preference_prefers_png_then_jpeg_then_webp() {
    assert_eq!(pick_image_target(&[303, 302, 301], &IMG_ATOMS), Ok(301));
    assert_eq!(pick_image_target(&[303, 302], &IMG_ATOMS), Ok(302));
    assert_eq!(pick_image_target(&[303], &IMG_ATOMS), Ok(303));
    assert_eq!(pick_image_target(&[100, 200], &IMG_ATOMS).unwrap_err().reason, "unsupported_format");
}

#[test]
fn streamed_writer_captures_header_and_detects_formats() {
    let mut png_bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    png_bytes.extend_from_slice(&[0u8; 40]);
    let mut sink = StreamedWriter::new(Vec::<u8>::new());
    sink.push(&png_bytes[..3]).unwrap();
    sink.push(&png_bytes[3..10]).unwrap();
    sink.push(&png_bytes[10..]).unwrap();
    let (head, len, size) = sink.finish().unwrap();
    assert_eq!(size, png_bytes.len() as u64);
    assert_eq!(detect_magic(&head[..len]), Some(("png", "image/png")));

    assert_eq!(detect_magic(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, 0, 0]), Some(("jpg", "image/jpeg")));
    assert_eq!(detect_magic(b"RIFF\x00\x00\x00\x00WEBPVP8 "), Some(("webp", "image/webp")));
    assert_eq!(detect_magic(b"GIF89a\x01\x00"), Some(("gif", "image/gif")));
    assert_eq!(detect_magic(b"plain text data"), None);
}

#[test]
fn read_image_to_file_streams_jpeg_webp_and_large_incr_png_verbatim() {
    let x = Xvfb::start();
    let d = x.name.as_str();
    let s = Scratch::new("clip-img-stream");
    let deadline = Duration::from_secs(5);

    // 1. Direct JPEG target (previously rejected by image/png-only read_picture).
    let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0xFF, 0xD9];
    {
        let _o = Owner::start(d, "CLIPBOARD", serve(vec![("image/jpeg", jpeg.clone())]));
        let got = read_image_to_file(Some(d), &s.0, deadline).unwrap();
        assert_eq!((got.ext, got.mime, got.size, got.incr_chunks), ("jpg", "image/jpeg", jpeg.len() as u64, 0));
        assert_eq!(mode_of(&got.temp_path), 0o600);
        assert_eq!(std::fs::read(&got.temp_path).unwrap(), jpeg);
    }

    // 2. WebP target.
    let webp = b"RIFF\x10\x00\x00\x00WEBPVP8 \x00\x00\x00\x00".to_vec();
    {
        let _o = Owner::start(d, "CLIPBOARD", serve(vec![("image/webp", webp.clone())]));
        let got = read_image_to_file(Some(d), &s.0, deadline).unwrap();
        assert_eq!((got.ext, got.mime, got.size), ("webp", "image/webp", webp.len() as u64));
        assert_eq!(std::fs::read(&got.temp_path).unwrap(), webp);
    }

    // 3. Streaming INCR PNG with header claiming 12000x12000 (over old MAX_SIDE=8000!) saved verbatim without fit()!
    let mut huge_hdr_png = b"\x89PNG\r\n\x1a\n".to_vec();
    huge_hdr_png.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R']);
    huge_hdr_png.extend_from_slice(&12000u32.to_be_bytes());
    huge_hdr_png.extend_from_slice(&12000u32.to_be_bytes());
    huge_hdr_png.resize(256 * 1024, 0xAB);
    {
        let mut srv = serve(vec![("image/png", huge_hdr_png.clone())]);
        srv.chunk = Some(64 * 1024);
        let _o = Owner::start(d, "CLIPBOARD", srv);
        let got = read_image_to_file(Some(d), &s.0, deadline).unwrap();
        assert_eq!((got.ext, got.mime, got.size), ("png", "image/png", huge_hdr_png.len() as u64));
        assert!(got.incr_chunks >= 4, "expected INCR streaming chunks, got {}", got.incr_chunks);
        assert_eq!(std::fs::read(&got.temp_path).unwrap(), huge_hdr_png, "must save original bytes verbatim");
    }

    // 4. Invalid bytes clean up temp file on error.
    let before: usize = std::fs::read_dir(&s.0).unwrap().count();
    {
        let _o = Owner::start(d, "CLIPBOARD", serve(vec![("image/png", b"not actually a png".to_vec())]));
        assert_eq!(read_image_to_file(Some(d), &s.0, deadline).unwrap_err().reason, "bad_image");
    }
    let after: usize = std::fs::read_dir(&s.0).unwrap().count();
    assert_eq!(before, after, "failed clipboard read must clean up its temp file");
}

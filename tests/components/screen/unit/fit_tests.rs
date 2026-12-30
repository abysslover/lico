//! What is over the limits becomes a smaller PNG that shows the same, what is within them is not touched.

use super::*;
use crate::clipboard::x_support::fake_png;
use lico_png::testing::{noise, read_png, slow_crc};

/// A picture of `w` x `h` whose four quarters have each their colour; the first `rows` rows have noise in the lowest bits, which does not compress away.
fn quarters(w: usize, h: usize, rows: usize) -> Vec<u8> {
    let mut rgb = noise(w, h, 9);
    for (n, p) in rgb.chunks_exact_mut(3).enumerate() {
        let colour = COLOURS[usize::from(n % w >= w / 2) + 2 * usize::from(n / w >= h / 2)];
        for (v, c) in p.iter_mut().zip(colour) {
            *v = c + if n / w < rows { *v % 8 } else { 0 };
        }
    }
    rgb
}

const COLOURS: [[u8; 3]; 4] = [[200, 20, 20], [20, 200, 20], [20, 20, 200], [180, 180, 20]];

/// The quarters of a PNG as the index of the nearest colour: upper left, upper right, lower left, lower right.
fn seen(png: &[u8]) -> [usize; 4] {
    let d = read_png(png).unwrap();
    let (w, h) = (d.w as usize, d.h as usize);
    [(w / 4, h / 4), (3 * w / 4, h / 4), (w / 4, 3 * h / 4), (3 * w / 4, 3 * h / 4)].map(|(x, y)| {
        let at = &d.pix[(y * w + x) * 3..][..3];
        let far = |c: &[u8; 3]| c.iter().zip(at).map(|(a, b)| i32::from(*a).abs_diff(i32::from(*b))).sum::<u32>();
        (0..4).min_by_key(|n| far(&COLOURS[*n])).unwrap()
    })
}

#[test]
fn a_picture_within_the_limits_is_passed_on_byte_for_byte() {
    let png = fake_png(40, 30, 2000);
    assert_eq!(fit(png.clone()), Ok(Image { bytes: png, width: 40, height: 30, smaller: false }));
    assert_eq!(fit(b"GIF89a\x2C\x01\x64\x00rest".to_vec()).map(|i| (i.width, i.smaller)), Ok((300, false)));
    assert_eq!(fit(b"no picture at all".to_vec()).unwrap_err().reason, "bad_image");
}

#[test]
fn a_png_over_three_mib_or_8000_pixels_becomes_a_smaller_one_that_shows_the_same() {
    let (w, h) = (1100usize, 2000usize);
    let big = encoded(&quarters(w, h, 1400), w, h).unwrap();
    assert!(big.len() as u64 > MAX_IMAGE_FILE, "{}", big.len());
    let made = fit(big).unwrap();
    assert_eq!((made.width, made.height, made.smaller), (862, 1568, true));
    assert!(made.bytes.len() as u64 <= MAX_IMAGE_FILE && picture_head(&made.bytes).is_ok_and(|h| (h.width, h.height) == (862, 1568)));
    assert_eq!(seen(&made.bytes), [0, 1, 2, 3]);
    let wide = encoded(&vec![90; 9000 * 10 * 3], 9000, 10).unwrap();
    assert_eq!(fit(wide).map(|i| (i.width, i.height, i.smaller)), Ok((1568, 2, true)));
    // pure noise does not compress: the next smaller size is taken
    let made = fit(encoded(&noise(1100, 1100, 3), 1100, 1100).unwrap()).unwrap();
    assert!(made.width < 1100 && made.bytes.len() as u64 <= MAX_IMAGE_FILE, "{} {}", made.width, made.bytes.len());
}

#[test]
fn a_picture_over_the_limit_that_cannot_be_read_here_stays_too_large() {
    let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0A\0\0\0\0\0\0\0\x3F\x0F\0\x67\x01\0".to_vec();
    webp.resize(MAX_IMAGE_FILE as usize + 1, 0);
    assert_eq!(fit(webp).unwrap_err().reason, "too_large");
    // a header that says 27 million pixels: refused before anything is decoded
    let mut huge = encoded(&[0; 3], 1, 1).unwrap();
    huge[16..24].copy_from_slice(&[9000u32.to_be_bytes(), 3000u32.to_be_bytes()].concat());
    let crc = slow_crc(&huge[12..29]);
    huge[29..33].copy_from_slice(&crc.to_be_bytes());
    let refused = fit(huge).unwrap_err();
    assert_eq!((refused.reason, refused.detail.ends_with("over its cap")), ("too_large", true), "{}", refused.detail);
}

#[test]
fn what_is_see_through_becomes_white() {
    let whole = lico_frame::Image { width: 2, height: 1, pixels: vec![0x0000_0000, 0x80FF_0000] };
    assert_eq!(shrunk(&whole, 2, 1), [255, 255, 255, 255, 127, 127]);
}

#[test]
fn a_photo_is_turned_the_way_its_camera_said() {
    // the quarters of the stored picture, seen after each of the eight turns
    let upright: [(u16, [usize; 4]); 8] =
        [(1, [0, 1, 2, 3]), (2, [1, 0, 3, 2]), (3, [3, 2, 1, 0]), (4, [2, 3, 0, 1]), (5, [0, 2, 1, 3]), (6, [2, 0, 3, 1]), (7, [3, 1, 2, 0]), (8, [1, 3, 0, 2])];
    for (turn, want) in upright {
        let (rgb, w, h) = turned(quarters(60, 40, 0), 60, 40, turn);
        assert_eq!((w, h), if turn >= 5 { (40, 60) } else { (60, 40) }, "{turn}");
        assert_eq!(seen(&encoded(&rgb, w, h).unwrap()), want, "{turn}");
    }
    let exif = |little: bool, turn: u16| {
        let (s, l): (fn(u16) -> [u8; 2], fn(u32) -> [u8; 4]) = if little { (u16::to_le_bytes, u32::to_le_bytes) } else { (u16::to_be_bytes, u32::to_be_bytes) };
        let entry = |tag: u16, v: u16| [&s(tag)[..], &s(3), &l(1), &s(v), &[0, 0]].concat();
        let tiff = [if little { &b"II"[..] } else { b"MM" }, &s(42), &l(8), &s(2), &entry(0x0100, 9), &entry(0x0112, turn), &l(0)].concat();
        let body = [&b"Exif\0\0"[..], &tiff].concat();
        [&[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 1, 0xFF, 0xE1][..], &(body.len() as u16 + 2).to_be_bytes(), &body, &[0xFF, 0xDA, 0, 2]].concat()
    };
    assert_eq!((orientation(&exif(true, 6)), orientation(&exif(false, 8))), (Some(6), Some(8)));
    let whole = exif(true, 6);
    for cut in 0..whole.len() {
        orientation(&whole[..cut]); // cut anywhere: nothing is read past the end
    }
    assert_eq!(orientation(&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2]), None);
}

#[test]
fn a_picture_file_is_shown_no_larger_than_the_room_and_a_file_that_cannot_be_says_why() {
    let dir = std::env::temp_dir().join(format!("lico-fit-view-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let png = encoded(&quarters(400, 200, 0), 400, 200).unwrap();
    let path = file("a.png", &png);
    let small = view(&path, (100, 100)).unwrap();
    assert_eq!((small.width, small.height, small.whole, small.bytes), (100, 50, (400, 200), png.len() as u64));
    assert_eq!(seen(&encoded(&small.rgb, 100, 50).unwrap()), [0, 1, 2, 3]);
    let same = view(&path, (1000, 1000)).unwrap();
    assert_eq!((same.width, same.height, same.rgb == quarters(400, 200, 0)), (400, 200, true));
    assert!(view(&file("b.gif", b"GIF89a\x2C\x01\x64\x00rest"), (9, 9)).unwrap_err().starts_with("Lico cannot show"));
    assert_eq!(view(&file("c.png", &png[..png.len() / 2]), (9, 9)), Err("This picture is damaged."));
    assert_eq!(view(&dir.join("none.png"), (9, 9)), Err("This file cannot be read."));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn thumb_to_file_creates_sidecar_and_view_prefers_it_while_keeping_original_metadata() {
    let dir = std::env::temp_dir().join(format!("lico-fit-thumb-{}", std::process::id()));
    let thumbs = dir.join(".thumbs");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&thumbs).unwrap();
    let png = encoded(&quarters(800, 400, 0), 800, 400).unwrap();
    let orig = dir.join("image_00000001.png");
    let sidecar = thumbs.join("image_00000001.png");
    std::fs::write(&orig, &png).unwrap();

    let (tw, th) = thumb_to_file(&orig, &sidecar, THUMB_MAX_SIDE, THUMB_MAX_SIDE).unwrap();
    assert_eq!((tw, th), (512, 256));
    assert!(sidecar.is_file());

    // view() auto-discovers .thumbs/image_00000001.png and still reports original whole=(800, 400) & bytes=png.len()
    let v = view(&orig, (256, 256)).unwrap();
    assert_eq!((v.width, v.height, v.whole, v.bytes), (256, 128, (800, 400), png.len() as u64));
    assert_eq!(seen(&encoded(&v.rgb, 256, 128).unwrap()), [0, 1, 2, 3]);
    std::fs::remove_dir_all(&dir).unwrap();
}

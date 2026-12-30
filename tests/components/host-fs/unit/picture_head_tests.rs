use super::*;

fn jpeg(before: &[u8], marker: u8, w: u16, h: u16) -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8];
    v.extend_from_slice(before);
    v.extend_from_slice(&[0xFF, marker, 0, 17, 8]);
    v.extend_from_slice(&h.to_be_bytes());
    v.extend_from_slice(&w.to_be_bytes());
    v.extend_from_slice(&[3, 1, 0x22, 0]);
    v
}

fn webp(chunk: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = b"RIFF\0\0\0\0WEBP".to_vec();
    v.extend_from_slice(chunk);
    v.extend_from_slice(&(body.len() as u32).to_le_bytes());
    v.extend_from_slice(body);
    v
}

fn said(data: &[u8]) -> Result<(&'static str, u32, u32), &'static str> {
    picture_head(data).map(|h| (h.mime, h.width, h.height)).map_err(|e| e.reason)
}

#[test]
fn each_kind_says_its_size_and_a_png_is_judged_as_before() {
    let app0 = [0xFF, 0xE0, 0, 4, 0xC0, 0xC0]; // a segment whose body looks like a frame header is stepped over
    let huffman = [0xFF, 0xC4, 0, 6, 0, 9, 0, 9]; // C4 is in the range of the frame headers and is none
    assert_eq!(said(&jpeg(&app0, 0xC0, 640, 480)), Ok(("image/jpeg", 640, 480)));
    assert_eq!(said(&jpeg(&[&app0[..], &huffman[..], &[0xFF][..]].concat(), 0xC2, 300, 7)), Ok(("image/jpeg", 300, 7)), "progressive, after a table and a fill byte");
    assert_eq!(said(b"GIF89a\x2C\x01\x64\x00rest"), Ok(("image/gif", 300, 100)));
    assert_eq!(said(b"GIF87a\x01\x00\x02\x00"), Ok(("image/gif", 1, 2)));
    assert_eq!(said(&webp(b"VP8 ", &[0, 0, 0, 0x9D, 0x01, 0x2A, 0x80, 0x42, 0x68, 0x41])), Ok(("image/webp", 640, 360)), "the two high bits are a scale");
    let bits: u32 = 639 | 359 << 14;
    assert_eq!(said(&webp(b"VP8L", &[&[0x2F][..], &bits.to_le_bytes()[..]].concat())), Ok(("image/webp", 640, 360)));
    assert_eq!(said(&webp(b"VP8X", &[0, 0, 0, 0, 0x3F, 0x1F, 0, 0x67, 1, 0])), Ok(("image/webp", 8000, 360)));
    let png = [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13][..], b"IHDR", &4u32.to_be_bytes(), &3u32.to_be_bytes(), &[0; 9]].concat();
    assert_eq!(said(&png), Ok(("image/png", 4, 3)));
}

#[test]
fn a_side_of_nothing_a_side_over_the_limit_and_bytes_that_are_no_picture_are_refused() {
    assert_eq!(said(&jpeg(&[], 0xC0, 0, 5)), Err("bad_image"));
    assert_eq!(said(b"GIF89a\x05\x00\x00\x00"), Err("bad_image"));
    assert_eq!(said(&jpeg(&[], 0xC0, 8001, 5)), Err("too_large"));
    assert_eq!(said(&jpeg(&[], 0xC0, 5, 8001)), Err("too_large"));
    assert_eq!(said(&jpeg(&[], 0xC0, 8000, 8000)), Ok(("image/jpeg", 8000, 8000)));
    assert_eq!(said(b"<svg xmlns='http://www.w3.org/2000/svg'/> and more words than a header has"), Err("bad_image"));
    assert_eq!(said(&webp(b"ANIM", &[0; 16])), Err("bad_image"));
    assert_eq!(said(b""), Err("bad_image"));
}

#[test]
fn a_header_cut_anywhere_is_refused_and_never_read_past_its_end() {
    let wholes = [
        jpeg(&[0xFF, 0xE0, 0, 4, 1, 2], 0xC0, 640, 480)[..17].to_vec(),
        b"GIF89a\x2C\x01\x64\x00".to_vec(),
        webp(b"VP8X", &[0, 0, 0, 0, 9, 0, 0, 9, 0, 0]),
        webp(b"VP8L", &[0x2F, 1, 2, 3, 4]),
        webp(b"VP8 ", &[0, 0, 0, 0x9D, 0x01, 0x2A, 9, 0, 9, 0]),
    ];
    for whole in wholes {
        assert!(said(&whole).is_ok(), "{whole:x?}");
        for end in 0..whole.len() {
            assert_eq!(said(&whole[..end]), Err("bad_image"), "{end} of {whole:x?}");
        }
    }
    assert_eq!(said(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0xFF, 0xC0]), Err("bad_image"), "a segment of no length does not go round for ever");
    assert_eq!(said(&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2]), Err("bad_image"), "the picture began and no size was said");
}

#[test]
fn twelve_bytes_tell_the_four_kinds_from_other_files() {
    for whole in [jpeg(&[], 0xC0, 9, 9), b"GIF87a\x09\0\x09\0".to_vec(), b"GIF89a\x09\0\x09\0".to_vec(), webp(b"VP8X", &[0; 10]), b"\x89PNG\r\n\x1a\n\0\0\0\x0D".to_vec()] {
        assert!(starts_like_a_picture(&whole[..whole.len().min(12)]), "{whole:x?}");
    }
    for other in [&b""[..], b"RIFF\0\0\0\0WAVE", b"RIFF", b"%PDF-1.7 abc", b"\x89PNG"] {
        assert!(!starts_like_a_picture(other), "{other:x?}");
    }
}

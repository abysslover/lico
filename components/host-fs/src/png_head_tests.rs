use super::*;

fn head(w: u32, h: u32) -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&w.to_be_bytes());
    v.extend_from_slice(&h.to_be_bytes());
    v.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
    v
}

fn size(data: &[u8]) -> Result<(u32, u32), &'static str> {
    png_size(data).map_err(|e| e.reason)
}

#[test]
fn the_size_comes_from_the_header_and_nothing_else_is_a_png() {
    assert_eq!(size(&head(1, 1)), Ok((1, 1)));
    assert_eq!(size(&head(7, 9)), Ok((7, 9)));
    assert_eq!(size(&head(8000, 8000)), Ok((8000, 8000)));
    assert_eq!(size(&head(8000, 1)), Ok((8000, 1)));
    // over 8000 pixels on a side: refused as too large (never cut), whichever side
    assert_eq!(size(&head(8001, 5)), Err("too_large"));
    assert_eq!(size(&head(5, 8001)), Err("too_large"));
    assert_eq!(size(&head(9000, 20)), Err("too_large"));
    assert_eq!(size(&head(u32::MAX, u32::MAX)), Err("too_large"));
    // a side of 0, a wrong signature, a wrong chunk, a short head: not a PNG
    assert_eq!(size(&head(0, 5)), Err("bad_image"));
    assert_eq!(size(&head(5, 0)), Err("bad_image"));
    assert_eq!(size(&head(0, 0)), Err("bad_image"));
    for bad in 0..16 {
        let mut v = head(5, 5);
        v[bad] ^= 0x01; // one flipped bit in the signature, the length or the type of the first chunk
        assert_eq!(size(&v), Err("bad_image"), "byte {bad}");
    }
    assert_eq!(size(&head(5, 5)[..32]), Err("bad_image"));
    assert_eq!(size(&[]), Err("bad_image"));
    assert_eq!(size(b"\xFF\xD8\xFF\xE0 this is a JPEG, not a PNG, whatever the owner says it is"), Err("bad_image"));
    assert_eq!(size(&vec![b'x'; 5000]), Err("bad_image"));
    // a real picture written by our own encoder
    let mut enc = lico_png::PngEncoder::new(Vec::new(), 13, 4).unwrap();
    for _ in 0..4 {
        enc.push_row(&[7u8; 39]).unwrap();
    }
    assert_eq!(size(&enc.finish().unwrap()), Ok((13, 4)));
}

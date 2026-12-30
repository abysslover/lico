//! Tests for streaming inflate (`ZlibStream`), streaming PNG/JPEG thumbnailing (`thumbnail_from_reader`),
//! decompression-bomb guards, and header-only `probe_dimensions`.

use super::*;
use crate::inflate_stream::ZlibStream;
use std::io::{self, Cursor, Read};

/// Wraps a reader to deliver at most `step` bytes per `read()` call, exercising streaming boundaries.
struct Trickle<R> {
    inner: R,
    step: usize,
}

impl<R: Read> Read for Trickle<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let cap = buf.len().min(self.step);
        self.inner.read(&mut buf[..cap])
    }
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = !png::crc32_update(png::crc32_update(!0u32, kind), data);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

fn stored_zlib(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = if raw.is_empty() { vec![&[][..]] } else { raw.chunks(65_535).collect() };
    for (i, ch) in chunks.iter().enumerate() {
        let last = u8::from(i + 1 == chunks.len());
        out.push(last); // BFINAL=last, BTYPE=00
        let len = ch.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(ch);
    }
    out.extend_from_slice(&inflate::adler32(raw).to_be_bytes());
    out
}

fn make_png(w: u32, h: u32, depth: u8, colour: u8, interlace: u8, palette: Option<&[u8]>, raw: &[u8], idat_split: usize) -> Vec<u8> {
    let mut out = png::SIGNATURE.to_vec();
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = depth;
    ihdr[9] = colour;
    ihdr[12] = interlace;
    out.extend(png_chunk(b"IHDR", &ihdr));
    out.extend(png_chunk(b"tEXt", b"Comment\0streaming-test"));
    if let Some(p) = palette {
        out.extend(png_chunk(b"PLTE", p));
    }
    let z = stored_zlib(raw);
    if idat_split == 0 {
        out.extend(png_chunk(b"IDAT", &z));
    } else {
        out.extend(png_chunk(b"IDAT", &[])); // empty leading IDAT
        for piece in z.chunks(idat_split) {
            out.extend(png_chunk(b"IDAT", piece));
        }
    }
    out.extend(png_chunk(b"tEXt", b"End\0ok"));
    out.extend(png_chunk(b"IEND", &[]));
    out
}

fn make_filtered_raw(rows: &[Vec<u8>], bpp: usize, filter: u8) -> Vec<u8> {
    let mut raw = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        raw.push(filter);
        let prev = (y > 0).then(|| &rows[y - 1][..]);
        for i in 0..row.len() {
            let a = if i >= bpp { row[i - bpp] } else { 0 };
            let b = prev.map_or(0, |p| p[i]);
            let c = if i >= bpp { prev.map_or(0, |p| p[i - bpp]) } else { 0 };
            let pred = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                _ => {
                    let (a32, b32, c32) = (a as i32, b as i32, c as i32);
                    let p = a32 + b32 - c32;
                    let (pa, pb, pc) = ((p - a32).abs(), (p - b32).abs(), (p - c32).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
            };
            raw.push(row[i].wrapping_sub(pred));
        }
    }
    raw
}

fn inject_exif_orientation(jpeg: &[u8], orientation: u16, little_endian: bool) -> Vec<u8> {
    assert!(jpeg.starts_with(&[0xFF, 0xD8]));
    let mut tiff = Vec::new();
    if little_endian {
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&0x002Au16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes()); // 1 IFD entry
        tiff.extend_from_slice(&0x0112u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes()); // SHORT
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&0u16.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
    } else {
        tiff.extend_from_slice(b"MM");
        tiff.extend_from_slice(&0x002Au16.to_be_bytes());
        tiff.extend_from_slice(&8u32.to_be_bytes());
        tiff.extend_from_slice(&1u16.to_be_bytes());
        tiff.extend_from_slice(&0x0112u16.to_be_bytes());
        tiff.extend_from_slice(&3u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&orientation.to_be_bytes());
        tiff.extend_from_slice(&0u16.to_be_bytes());
        tiff.extend_from_slice(&0u32.to_be_bytes());
    }
    let mut body = b"Exif\0\0".to_vec();
    body.extend_from_slice(&tiff);
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
    out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(&jpeg[2..]);
    out
}

#[test]
fn streaming_zlib_matches_slice_inflate_across_block_types_and_ring_wrap() {
    // Fixed Huffman overlapping distance-1 copy
    let a100 = [0x78, 0xda, 0x4b, 0x4c, 0xa4, 0x3d, 0x00, 0x00, 0x7a, 0x47, 0x25, 0xe5];
    let mut z = ZlibStream::new(Trickle { inner: Cursor::new(&a100[..]), step: 1 }, 100, 1024).unwrap();
    let mut got = vec![0u8; 100];
    for chunk in got.chunks_mut(7) {
        z.read_exact_out(chunk).unwrap();
    }
    z.finish().unwrap();
    assert_eq!(got, vec![b'a'; 100]);

    // Dynamic Huffman + far distance (25,100 bytes)
    let x: Vec<u8> = (0..300u64).map(|j| (((j * j * 31 + j * 7) & 0xFFFF_FFFF) >> 3) as u8).collect();
    let mut want = x.clone();
    want.extend(vec![0u8; 24800]);
    want.extend(&x);
    let far = include_bytes!("../tests/fixtures/far_distance_zlib9.bin");
    let mut z = ZlibStream::new(Trickle { inner: Cursor::new(&far[..]), step: 19 }, want.len() as u64, 1024 * 1024).unwrap();
    let mut out = vec![0u8; want.len()];
    for chunk in out.chunks_mut(131) {
        z.read_exact_out(chunk).unwrap();
    }
    z.finish().unwrap();
    assert_eq!(out, want);

    // Bad Adler-32 rejected
    let mut bad_adler = a100;
    bad_adler[11] ^= 1;
    let mut z = ZlibStream::new(Cursor::new(&bad_adler[..]), 100, 1024).unwrap();
    let mut tmp = vec![0u8; 100];
    z.read_exact_out(&mut tmp).unwrap();
    assert_eq!(z.finish().err(), Some(Error::Adler));
}

#[test]
fn streaming_png_supports_all_color_types_depths_and_filters() {
    let palette = vec![10, 20, 30, 200, 100, 50, 0, 255, 128, 255, 255, 255];
    let cases: &[(u8, u8, usize)] = &[(8, 0, 1), (16, 0, 2), (8, 2, 3), (16, 2, 6), (8, 3, 1), (8, 4, 2), (16, 4, 4), (8, 6, 4), (16, 6, 8)];
    for &(depth, colour, bpp) in cases {
        let (w, h) = (12u32, 8u32);
        let rows: Vec<Vec<u8>> = (0..h as usize)
            .map(|y| {
                (0..w as usize * bpp)
                    .map(|i| if colour == 3 { ((y + i) % 4) as u8 } else { ((y * 31 + i * 17) & 0xFF) as u8 })
                    .collect()
            })
            .collect();
        for filter in 0..=4u8 {
            let raw = make_filtered_raw(&rows, bpp, filter);
            let bytes = make_png(w, h, depth, colour, 0, (colour == 3).then_some(&palette[..]), &raw, 17);
            let expected = decode(&bytes, &Limits::default()).unwrap();
            // Passthrough (no downscale) matches decode() pixel-for-pixel
            let same = thumbnail_from_reader(Trickle { inner: Cursor::new(&bytes), step: 11 }, 64, 64).unwrap();
            assert_eq!((same.width, same.height, same.src_width, same.src_height), (w, h, w, h));
            assert_eq!(same.pixels, expected.pixels, "depth={depth} colour={colour} filter={filter}");
            // Downscaled 2x (6x4) matches box-average of 2x2 blocks
            let half = thumbnail_from_reader(Cursor::new(&bytes), 6, 4).unwrap();
            assert_eq!((half.width, half.height, half.src_width, half.src_height), (6, 4, w, h));
            for dy in 0..4usize {
                for dx in 0..6usize {
                    let mut sum = [0u32; 4];
                    for oy in 0..2 {
                        for ox in 0..2 {
                            let p = expected.pixels[(dy * 2 + oy) * w as usize + dx * 2 + ox];
                            sum[0] += (p >> 16) & 0xFF;
                            sum[1] += (p >> 8) & 0xFF;
                            sum[2] += p & 0xFF;
                            sum[3] += (p >> 24) & 0xFF;
                        }
                    }
                    let want = (((sum[3] + 2) / 4) << 24) | (((sum[0] + 2) / 4) << 16) | (((sum[1] + 2) / 4) << 8) | ((sum[2] + 2) / 4);
                    assert_eq!(half.pixels[dy * 6 + dx], want, "2x2 avg mismatch at ({dx},{dy})");
                }
            }
        }
    }
}

/// Builds a compressed 4-quadrant RGB PNG of size `side x side` using `lico_png::PngEncoder` (only 1 scanline in RAM).
fn make_quadrant_png(side: u32) -> Vec<u8> {
    let mut enc = lico_png::PngEncoder::new(Vec::new(), side, side).unwrap();
    let half = (side / 2) as usize;
    let mut top = Vec::with_capacity(side as usize * 3);
    for _ in 0..half {
        top.extend_from_slice(&[220, 40, 30]); // top-left: red
    }
    for _ in half..side as usize {
        top.extend_from_slice(&[30, 200, 60]); // top-right: green
    }
    let mut bot = Vec::with_capacity(side as usize * 3);
    for _ in 0..half {
        bot.extend_from_slice(&[40, 80, 230]); // bottom-left: blue
    }
    for _ in half..side as usize {
        bot.extend_from_slice(&[240, 210, 20]); // bottom-right: yellow
    }
    for _ in 0..half {
        enc.push_row(&top).unwrap();
    }
    for _ in half..side as usize {
        enc.push_row(&bot).unwrap();
    }
    enc.finish().unwrap()
}

#[test]
fn large_4096_and_8192_pngs_stream_to_accurate_thumbnails_within_budget() {
    for side in [4096u32, 8192u32] {
        let png_bytes = make_quadrant_png(side);
        assert_eq!(probe_dimensions(Cursor::new(&png_bytes)), Some((side, side)));
        let t0 = std::time::Instant::now();
        let thumb = thumbnail_from_reader(Cursor::new(&png_bytes), 256, 256).unwrap();
        assert_eq!((thumb.width, thumb.height, thumb.src_width, thumb.src_height), (256, 256, side, side));
        assert_eq!(thumb.pixels.len(), 256 * 256);
        // Check interior pixels of all 4 quadrants match exact RGB colors
        assert_eq!(thumb.pixels[64 * 256 + 64], 0xFF_DC_28_1E, "top-left red ({side})");
        assert_eq!(thumb.pixels[64 * 256 + 192], 0xFF_1E_C8_3C, "top-right green ({side})");
        assert_eq!(thumb.pixels[192 * 256 + 64], 0xFF_28_50_E6, "bottom-left blue ({side})");
        assert_eq!(thumb.pixels[192 * 256 + 192], 0xFF_F0_D2_14, "bottom-right yellow ({side})");
        assert!(t0.elapsed() < std::time::Duration::from_secs(10), "{side}x{side} took {:?}", t0.elapsed());
    }
}

#[test]
fn streaming_jpeg_matches_slice_decode_and_applies_exif_orientation() {
    let fixtures: &[(&str, &[u8])] = &[
        ("444", include_bytes!("../tests/fixtures/odd_61x37_444.jpg")),
        ("420", include_bytes!("../tests/fixtures/odd_61x37_420.jpg")),
        ("422", include_bytes!("../tests/fixtures/odd_61x37_422.jpg")),
        ("440", include_bytes!("../tests/fixtures/odd_61x37_440.jpg")),
        ("grey", include_bytes!("../tests/fixtures/grey_61x37.jpg")),
        ("1px", include_bytes!("../tests/fixtures/one_pixel.jpg")),
        ("restart_rows", include_bytes!("../tests/fixtures/restart_rows_96x48_420.jpg")),
        ("restart_blocks", include_bytes!("../tests/fixtures/restart_blocks_96x48_444.jpg")),
        ("moli_420", include_bytes!("../tests/fixtures/moli_320x200_q60_420.jpg")),
        ("moli_444", include_bytes!("../tests/fixtures/moli_320x200_q90_444.jpg")),
    ];
    for &(name, bytes) in fixtures {
        let full = decode(bytes, &Limits::default()).unwrap();
        assert_eq!(probe_dimensions(Cursor::new(bytes)), Some((full.width, full.height)), "{name}");
        // Passthrough via trickle reader matches decode() bit-for-bit
        let same = thumbnail_from_reader(Trickle { inner: Cursor::new(bytes), step: 13 }, full.width, full.height).unwrap();
        assert_eq!((same.width, same.height, same.src_width, same.src_height), (full.width, full.height, full.width, full.height), "{name}");
        assert_eq!(same.pixels, full.pixels, "{name}");
        // Downscaled thumbnail fits bounds and preserves aspect ratio
        let small = thumbnail_from_reader(Cursor::new(bytes), 64, 64).unwrap();
        assert!(small.width <= 64 && small.height <= 64 && small.width >= 1 && small.height >= 1, "{name}");
        assert_eq!(small.pixels.len(), (small.width * small.height) as usize, "{name}");
    }

    // Real progressive & arithmetic JPEG fixtures -> Unsupported, while probe_dimensions reads exact W x H
    let prog_real = include_bytes!("../tests/fixtures/progressive_61x37.jpg");
    assert!(matches!(thumbnail_from_reader(Cursor::new(&prog_real[..]), 64, 64), Err(ThumbError::Unsupported(_))));
    assert_eq!(probe_dimensions(Cursor::new(&prog_real[..])), Some((61, 37)));
    let arith_real = include_bytes!("../tests/fixtures/arithmetic_61x37.jpg");
    assert!(matches!(thumbnail_from_reader(Cursor::new(&arith_real[..]), 64, 64), Err(ThumbError::Unsupported(_))));
    assert_eq!(probe_dimensions(Cursor::new(&arith_real[..])), Some((61, 37)));

    // EXIF orientation 6 (90 deg CW): 320x200 becomes 200x320, top-left of source moves to top-right
    let base = include_bytes!("../tests/fixtures/moli_320x200_q60_420.jpg");
    let raw = decode(base, &Limits::default()).unwrap();
    for little in [true, false] {
        let rot6 = inject_exif_orientation(base, 6, little);
        assert_eq!(probe_dimensions(Cursor::new(&rot6)), Some((200, 320)));
        let thumb = thumbnail_from_reader(Cursor::new(&rot6), 500, 500).unwrap();
        assert_eq!((thumb.width, thumb.height, thumb.src_width, thumb.src_height), (200, 320, 200, 320));
        // Orientation 6: dst(x, y) = src(y, h - 1 - x) => src(0, 0) lands at dst(h - 1, 0) = (199, 0)
        assert_eq!(thumb.pixels[199], raw.pixels[0], "exif 6 corner mismatch (le={little})");

        let rot6_small = thumbnail_from_reader(Cursor::new(&rot6), 100, 160).unwrap();
        assert_eq!((rot6_small.width, rot6_small.height, rot6_small.src_width, rot6_small.src_height), (100, 160, 200, 320));

        // Orientation 3 (180 deg): dst(0, 0) = src(w - 1, h - 1)
        let rot3 = inject_exif_orientation(base, 3, little);
        assert_eq!(probe_dimensions(Cursor::new(&rot3)), Some((320, 200)));
        let t3 = thumbnail_from_reader(Cursor::new(&rot3), 500, 500).unwrap();
        assert_eq!(t3.pixels[0], raw.pixels[raw.pixels.len() - 1]);
    }
}

#[test]
fn unsupported_formats_and_bomb_guards_return_typed_errors() {
    // Adam7 interlaced PNG -> Unsupported
    let adam7 = make_png(4, 4, 8, 2, 1, None, &[0; 1], 0);
    assert!(matches!(thumbnail_from_reader(Cursor::new(&adam7), 64, 64), Err(ThumbError::Unsupported(_))));
    assert_eq!(probe_dimensions(Cursor::new(&adam7)), Some((4, 4)), "probe_dimensions still reads Adam7 header");

    // Progressive JPEG (SOF2) -> Unsupported, but probe_dimensions reads W x H
    let prog = [0xFF, 0xD8, 0xFF, 0xC2, 0x00, 0x0B, 0x08, 0x01, 0xE0, 0x02, 0x80, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9];
    assert!(matches!(thumbnail_from_reader(Cursor::new(&prog), 64, 64), Err(ThumbError::Unsupported(_))));
    assert_eq!(probe_dimensions(Cursor::new(&prog)), Some((640, 480)));

    // WebP -> Unsupported for thumbnail, valid for probe_dimensions
    let mut webp_vp8x = Vec::new();
    webp_vp8x.extend_from_slice(b"RIFF\x18\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x00\x00\x00\x00");
    // 4096x2048 stored as (w-1, h-1) in 24-bit LE: 4095 = 0x000FFF, 2047 = 0x0007FF
    webp_vp8x.extend_from_slice(&[0xFF, 0x0F, 0x00, 0xFF, 0x07, 0x00]);
    assert!(matches!(thumbnail_from_reader(Cursor::new(&webp_vp8x), 64, 64), Err(ThumbError::Unsupported(_))));
    assert_eq!(probe_dimensions(Cursor::new(&webp_vp8x)), Some((4096, 2048)));

    // Bomb guard 1: width > 65536 rejected immediately from IHDR
    let huge_w = make_png(70_000, 10, 8, 2, 0, None, &[], 0);
    assert!(matches!(thumbnail_from_reader(Cursor::new(&huge_w), 64, 64), Err(ThumbError::TooLarge(_))));

    // Bomb guard 2: 16384x16384 RGBA (1 GiB uncompressed > 512 MiB cap) rejected immediately from IHDR
    let huge_inflated = make_png(16_384, 16_384, 8, 6, 0, None, &[], 0);
    assert!(matches!(thumbnail_from_reader(Cursor::new(&huge_inflated), 64, 64), Err(ThumbError::TooLarge(_))));
    assert_eq!(probe_dimensions(Cursor::new(&huge_inflated)), Some((16_384, 16_384)));

    // Bomb guard 3: row_bytes > 512 KiB (65536 * 8 bytes/px = 512 KiB? wait: 65536 * 16-bit RGBA = 524,288; 65536 * 4 = 262,144; test 65536 * 16-bit RGBA + 1 not allowed so test 65536 width? 65536*8 == 524288 == 512 KiB; width 65537 > MAX_THUMB_DIM)
    // Bad CRC -> Invalid
    let mut bad_crc = make_png(2, 2, 8, 2, 0, None, &[0, 1, 2, 3, 4, 5, 6, 0, 7, 8, 9, 10, 11, 12], 0);
    let last_idat_crc = bad_crc.len() - 13;
    bad_crc[last_idat_crc] ^= 0xFF;
    assert!(matches!(thumbnail_from_reader(Cursor::new(&bad_crc), 64, 64), Err(ThumbError::Invalid(_))));
}

#[test]
fn probe_dimensions_handles_png_jpeg_webp_variants_gif_and_invalid() {
    // GIF89a & GIF87a
    let gif89 = b"GIF89a\x40\x01\xf0\x00\x00\x00\x00";
    assert_eq!(probe_dimensions(Cursor::new(&gif89[..])), Some((320, 240)));
    let gif87 = b"GIF87a\x00\x04\x00\x03";
    assert_eq!(probe_dimensions(Cursor::new(&gif87[..])), Some((1024, 768)));

    // WebP VP8 (lossy)
    let mut vp8 = b"RIFF\x20\x00\x00\x00WEBPVP8 \x14\x00\x00\x00".to_vec();
    vp8.extend_from_slice(&[0x00, 0x00, 0x00, 0x9D, 0x01, 0x2A]); // keyframe + sync
    vp8.extend_from_slice(&1280u16.to_le_bytes());
    vp8.extend_from_slice(&720u16.to_le_bytes());
    assert_eq!(probe_dimensions(Cursor::new(&vp8)), Some((1280, 720)));

    // WebP VP8L (lossless): (w-1) in bits 0..14, (h-1) in bits 14..28
    let mut vp8l = b"RIFF\x18\x00\x00\x00WEBPVP8L\x0c\x00\x00\x00".to_vec();
    vp8l.push(0x2F);
    let packed: u32 = (800 - 1) | ((600 - 1) << 14);
    vp8l.extend_from_slice(&packed.to_le_bytes());
    assert_eq!(probe_dimensions(Cursor::new(&vp8l)), Some((800, 600)));

    // Invalid / truncated / non-image
    assert_eq!(probe_dimensions(Cursor::new(b"not an image")), None);
    assert_eq!(probe_dimensions(Cursor::new(b"")), None);
    assert_eq!(probe_dimensions(Cursor::new(b"GIF89a\x00\x00\x10\x00")), None);
}

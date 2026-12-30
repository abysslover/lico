//! What a picture says of itself in its first bytes: its kind (PNG, JPEG, WebP, GIF) and its size in pixels. Nothing is decoded.
//! A PNG is judged by `png_head`, in the same words; the other kinds came with the drag onto the window (M29-P14), because most pictures of the web and of a phone are JPEG.

use crate::png_head::{png_size, PngFault, MAX_SIDE};

/// The kind (as the media type the programs are told) and the size of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
}

fn bad(detail: &str) -> PngFault {
    PngFault { reason: "bad_image", detail: detail.to_string() }
}

/// Whether the first bytes of a file (12 are enough) are those of one of the four kinds.
pub fn starts_like_a_picture(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n") || data.starts_with(&[0xFF, 0xD8, 0xFF]) || is_gif(data) || is_webp(data)
}

fn is_gif(data: &[u8]) -> bool {
    data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a")
}

fn is_webp(data: &[u8]) -> bool {
    data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP")
}

/// The kind and size of the picture in `data`. `bad_image`: not one of the four kinds, cut off before its size, or a side of 0; `too_large`: a side over `MAX_SIDE`.
pub fn picture_head(data: &[u8]) -> Result<Head, PngFault> {
    let (mime, size) = if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("image/jpeg", jpeg_size(data))
    } else if is_gif(data) {
        ("image/gif", gif_size(data))
    } else if is_webp(data) {
        ("image/webp", webp_size(data))
    } else {
        let (width, height) = png_size(data)?;
        return Ok(Head { mime: "image/png", width, height });
    };
    let (width, height) = size.ok_or_else(|| bad("the header of the picture does not say its size"))?;
    if width == 0 || height == 0 {
        return Err(bad("the header of the picture says a side of 0"));
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(PngFault { reason: "too_large", detail: format!("the picture is {width} x {height}, over {MAX_SIDE} pixels on a side") });
    }
    Ok(Head { mime, width, height })
}

fn be16(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])))
}

fn le16(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?])))
}

fn le24(data: &[u8], at: usize) -> Option<u32> {
    Some(le16(data, at)? | u32::from(*data.get(at + 2)?) << 16)
}

/// The segments of a JPEG in turn up to the frame header (SOF0 to SOF15 without DHT, JPG and DAC, which share the range).
fn jpeg_size(data: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *data.get(at)? != 0xFF {
            return None;
        }
        let marker = *data.get(at + 1)?;
        match marker {
            0xFF => at += 1, // a fill byte before the marker
            0x01 | 0xD0..=0xD7 => at += 2,
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => return Some((be16(data, at + 7)?, be16(data, at + 5)?)),
            0xD9 | 0xDA => return None, // the picture itself begins or ends and no size was said
            _ => {
                let length = be16(data, at + 2)? as usize;
                if length < 2 {
                    return None;
                }
                at += 2 + length;
            }
        }
    }
}

fn gif_size(data: &[u8]) -> Option<(u32, u32)> {
    Some((le16(data, 6)?, le16(data, 8)?))
}

/// The first chunk of a WebP: lossy (`VP8 `), lossless (`VP8L`) or extended (`VP8X`).
fn webp_size(data: &[u8]) -> Option<(u32, u32)> {
    match data.get(12..16)? {
        b"VP8 " if data.get(23..26)? == [0x9D, 0x01, 0x2A] => Some((le16(data, 26)? & 0x3FFF, le16(data, 28)? & 0x3FFF)),
        b"VP8L" if *data.get(20)? == 0x2F => {
            let bits = le16(data, 21)? | le16(data, 23)? << 16;
            Some(((bits & 0x3FFF) + 1, (bits >> 14 & 0x3FFF) + 1))
        }
        b"VP8X" => Some((le24(data, 24)? + 1, le24(data, 27)? + 1)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../../tests/components/host-fs/unit/picture_head_tests.rs"]
mod tests;

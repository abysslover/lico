//! A picture the person gives to a chat is made to fit what the programs take (M29-P15): at most 3 MiB and 8000 pixels on a side. One that fits is passed on byte for byte;
//! one that does not is decoded, shrunk to the size the programs work at anyway and written as a PNG. The pixels of the whole picture are held while it is shrunk (4 bytes
//! each, at most `PIXELS_MAX` of them), so this is never the work of a window's own thread.
//!
//! What cannot be decoded here (a progressive JPEG, a WebP, a GIF) and is over the limit stays `too_large`.

use crate::capture::shrink::{agent_size, Shrinker};
use crate::capture::AGENT_MAX_SIDE;
use crate::clipboard::ClipError;
use lico_frame::Limits;
use lico_host_fs::picture_head::picture_head;
use lico_host_fs::safe_open::{open_chosen, read_checked, Fault, MAX_IMAGE_FILE};
use lico_png::PngEncoder;
use std::path::Path;

/// The largest file of a picture that is looked at.
pub const SOURCE_MAX: usize = 32 * 1024 * 1024;
/// The most pixels that are decoded: a camera of 24 million.
const PIXELS_MAX: usize = 25_000_000;
/// A writer that begins a new chunk every KiB still passes.
const CHUNKS_MAX: usize = SOURCE_MAX / 1024;
/// The long side of the smaller picture: the first one whose PNG fits. At 768 even noise does (1.8 MB of pixels).
const SIDES: [u32; 4] = [AGENT_MAX_SIDE, 1280, 1024, 768];

/// A picture whose header was looked at and that is within the limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// It is not the picture that came but a smaller one made of it.
    pub smaller: bool,
}

/// `bad_image`: no picture; `too_large`: a picture over the limits that cannot be made smaller here.
pub fn fit(bytes: Vec<u8>) -> Result<Image, ClipError> {
    match picture_head(&bytes) {
        Ok(head) if bytes.len() as u64 <= MAX_IMAGE_FILE => return Ok(Image { bytes, width: head.width, height: head.height, smaller: false }),
        Err(fault) if fault.reason != "too_large" => return Err(fault.into()),
        _ => {}
    }
    let made = smaller(&bytes);
    lico_util::heap::trim_heap(); // the pixels go back at once
    made
}

fn smaller(bytes: &[u8]) -> Result<Image, ClipError> {
    let limits = Limits { max_input: SOURCE_MAX, max_pixels: PIXELS_MAX, max_chunks: CHUNKS_MAX };
    let whole = lico_frame::decode(bytes, &limits).map_err(|e| ClipError::new("too_large", format!("it is over the limit and cannot be made smaller: {e}")))?;
    let turn = orientation(bytes).unwrap_or(1);
    let mut sizes = SIDES.map(|side| agent_size(whole.width, whole.height, side)).to_vec();
    sizes.dedup(); // a small picture has the same size for more than one side
    for (w, h) in sizes {
        let (rgb, w, h) = turned(shrunk(&whole, w as usize, h as usize), w as usize, h as usize, turn);
        let png = encoded(&rgb, w, h).map_err(|e| ClipError::new("too_large", e.to_string()))?;
        if png.len() as u64 <= MAX_IMAGE_FILE {
            return Ok(Image { bytes: png, width: w as u32, height: h as u32, smaller: true });
        }
    }
    Err(ClipError::new("too_large", "the smallest copy is still over the limit"))
}

/// A picture made to be looked at in a window: `width` x `height` pixels of 3 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    /// The size of the picture itself, as it is meant to be seen, and of its file.
    pub whole: (u32, u32),
    pub bytes: u64,
}

/// The picture in the file at `path`, no larger than `room` and never larger than it is; or why there is none, in words for the person. The file is opened as one the
/// person chose (`open_chosen`), and the limits are those of `fit`.
pub fn view(path: &Path, room: (u32, u32)) -> Result<View, &'static str> {
    let made = viewed(path, room);
    lico_util::heap::trim_heap(); // the pixels go back at once
    made
}

fn viewed(path: &Path, room: (u32, u32)) -> Result<View, &'static str> {
    let bytes = open_chosen(path).and_then(|file| read_checked(file, SOURCE_MAX as u64)).map_err(|fault| match fault {
        Fault::TooBig(_) => "This picture is too large to show here.",
        _ => "This file cannot be read.",
    })?;
    let limits = Limits { max_input: SOURCE_MAX, max_pixels: PIXELS_MAX, max_chunks: CHUNKS_MAX };
    let whole = lico_frame::decode(&bytes, &limits).map_err(|e| match e {
        lico_frame::Error::TooBig => "This picture is too large to show here.",
        lico_frame::Error::NotAnImage | lico_frame::Error::Unsupported(_) => "Lico cannot show this kind of picture. Click its name to open it.",
        _ => "This picture is damaged.",
    })?;
    let turn = orientation(&bytes).unwrap_or(1);
    let on_its_side = (5..=8).contains(&turn);
    let (w, h) = (whole.width, whole.height);
    let room = if on_its_side { (room.1, room.0) } else { room };
    let part = (f64::from(room.0) / f64::from(w)).min(f64::from(room.1) / f64::from(h)).min(1.0);
    let (sw, sh) = ((f64::from(w) * part).max(1.0) as usize, (f64::from(h) * part).max(1.0) as usize);
    let (rgb, width, height) = turned(shrunk(&whole, sw, sh), sw, sh, turn);
    Ok(View { width: width as u32, height: height as u32, rgb, whole: if on_its_side { (h, w) } else { (w, h) }, bytes: bytes.len() as u64 })
}

/// The picture at `w` x `h`, 3 bytes a pixel; what is see-through becomes white.
fn shrunk(whole: &lico_frame::Image, w: usize, h: usize) -> Vec<u8> {
    let (sw, sh) = (whole.width as usize, whole.height as usize);
    let mut shrinker = Shrinker::new(sw, sh, w, h);
    let mut out = Vec::with_capacity(w * h * 3);
    let mut row = vec![0u8; sw * 3];
    for line in whole.pixels.chunks_exact(sw) {
        for (to, pixel) in row.chunks_exact_mut(3).zip(line) {
            let [alpha, rgb @ ..] = pixel.to_be_bytes();
            for (c, v) in to.iter_mut().zip(rgb) {
                *c = ((u32::from(v) * u32::from(alpha) + 255 * (255 - u32::from(alpha)) + 127) / 255) as u8;
            }
        }
        let taken = shrinker.push_row(&row, &mut |done| {
            out.extend_from_slice(done);
            Ok(())
        });
        debug_assert!(taken.is_ok(), "the rows go into a vector");
    }
    out
}

fn encoded(rgb: &[u8], w: usize, h: usize) -> std::io::Result<Vec<u8>> {
    let mut png = PngEncoder::new(Vec::new(), w as u32, h as u32)?;
    for row in rgb.chunks_exact(w * 3) {
        png.push_row(row)?;
    }
    png.finish()
}

/// The pixels as the camera meant them to be seen (the Exif orientation, 1 to 8): a PNG has no place for that word, so the pixels themselves are turned.
fn turned(rgb: Vec<u8>, w: usize, h: usize, turn: u16) -> (Vec<u8>, usize, usize) {
    if !(2..=8).contains(&turn) {
        return (rgb, w, h);
    }
    let (dw, dh) = if turn >= 5 { (h, w) } else { (w, h) };
    let mut out = Vec::with_capacity(rgb.len());
    for y in 0..dh {
        for x in 0..dw {
            let (sx, sy) = match turn {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let at = (sy * w + sx) * 3;
            out.extend_from_slice(&rgb[at..at + 3]);
        }
    }
    (out, dw, dh)
}

/// The Exif orientation of a JPEG: the tag 0x0112 of the first directory of its `Exif` segment.
fn orientation(jpeg: &[u8]) -> Option<u16> {
    if !jpeg.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut at = 2;
    loop {
        let (marker, length) = (*jpeg.get(at + 1)?, usize::from(u16::from_be_bytes([*jpeg.get(at + 2)?, *jpeg.get(at + 3)?])));
        if jpeg[at] != 0xFF || marker == 0xDA || length < 2 {
            return None;
        }
        let body = jpeg.get(at + 4..at + 2 + length)?;
        if let Some(tiff) = body.strip_prefix(b"Exif\0\0").filter(|_| marker == 0xE1) {
            return tiff_orientation(tiff);
        }
        at += 2 + length;
    }
}

fn tiff_orientation(tiff: &[u8]) -> Option<u16> {
    let little = tiff.starts_with(b"II");
    let u16_at = |at: usize| {
        let pair = [*tiff.get(at)?, *tiff.get(at + 1)?];
        Some(if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) })
    };
    let (a, b) = (u32::from(u16_at(4)?), u32::from(u16_at(6)?));
    let dir = if little { b << 16 | a } else { a << 16 | b } as usize;
    let entry = (0..usize::from(u16_at(dir)?)).map(|n| dir + 2 + n * 12).find(|at| u16_at(*at) == Some(0x0112))?;
    u16_at(entry + 8)
}

#[cfg(test)]
#[path = "fit_tests.rs"]
mod tests;

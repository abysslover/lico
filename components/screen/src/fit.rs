//! A picture the person gives to a chat is made to fit what the programs take (M29-P15): at most 3 MiB and 8000 pixels on a side. One that fits is passed on byte for byte;
//! one that does not is decoded, shrunk to the size the programs work at anyway and written as a PNG. The pixels of the whole picture are held while it is shrunk (4 bytes
//! each, at most `PIXELS_MAX` of them), so this is never the work of a window's own thread.
//!
//! Hover previews (`view`) and sidecar thumbnails (`thumb_to_file`) use bounded-memory streaming decode (`lico_frame::thumbnail_from_reader`), preferring a fresh
//! `.thumbs/image_NNNNNNNN.png` sidecar when present so hovering even an 8192×8192 original uses < 1 MiB decode RAM and < 3 ms on repeat hover.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::capture::shrink::{agent_size, Shrinker};
use crate::capture::AGENT_MAX_SIDE;
use crate::clipboard::ClipError;
use lico_frame::{probe_dimensions, thumbnail_from_reader, Frame, Limits, ThumbError};
use lico_host_fs::picture_head::picture_head;
use lico_host_fs::safe_open::{open_chosen, MAX_IMAGE_FILE};
use lico_os::unix::fs::{OpenOptionsExt, PermissionsExt};
use lico_png::PngEncoder;
use lico_util::flags::O_NOFOLLOW;

/// The largest file of a picture that `fit()` decodes in RAM for legacy/local-vision downscaling.
pub const SOURCE_MAX: usize = 32 * 1024 * 1024;
/// Maximum long-side dimension for `.thumbs/` sidecar thumbnails.
pub const THUMB_MAX_SIDE: u32 = 512;
/// The most pixels that `fit()` decodes in RAM: a camera of 24 million.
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

/// Composites `0xAARRGGBB` thumbnail pixels onto white as packed RGB bytes.
fn frame_to_rgb(frame: &Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity(frame.pixels.len() * 3);
    for &pixel in &frame.pixels {
        let [alpha, r, g, b] = pixel.to_be_bytes();
        let a = u32::from(alpha);
        let inv = 255 - a;
        out.push(((u32::from(r) * a + 255 * inv + 127) / 255) as u8);
        out.push(((u32::from(g) * a + 255 * inv + 127) / 255) as u8);
        out.push(((u32::from(b) * a + 255 * inv + 127) / 255) as u8);
    }
    out
}

/// Stream-decodes `src` into a bounded thumbnail (`<= max_w x max_h`) and writes it atomically as an owner-only (`0600`) PNG at `dst`.
pub fn thumb_to_file(src: &Path, dst: &Path, max_w: u32, max_h: u32) -> Result<(u32, u32), ThumbError> {
    let opened = open_chosen(src).map_err(|_| ThumbError::Invalid("source image cannot be read"))?;
    let frame = thumbnail_from_reader(opened.file, max_w.max(1), max_h.max(1))?;
    let rgb = frame_to_rgb(&frame);
    let (w, h) = (frame.width, frame.height);
    let png = encoded(&rgb, w as usize, h as usize).map_err(|_| ThumbError::Invalid("could not encode thumbnail PNG"))?;
    let parent = dst.parent().ok_or(ThumbError::Invalid("thumbnail path has no parent"))?;
    let tmp = parent.join(format!(".tmp-thumb-{}.png", lico_util::random::random_hex(8)));
    let write_res = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(&tmp)
        .and_then(|mut f| {
            let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
            f.write_all(&png)?;
            f.flush()
        });
    if write_res.is_err() || std::fs::rename(&tmp, dst).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(ThumbError::Invalid("could not write thumbnail file"));
    }
    lico_util::heap::trim_heap();
    Ok((w, h))
}

/// Auto-discovers `<dir>/.thumbs/image_NNNNNNNN.png` when `path` is a stored `image_NNNNNNNN.<ext>` file.
fn auto_thumb_path(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_str()?;
    let digits = stem.strip_prefix("image_")?;
    if digits.len() != 8 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(path.parent()?.join(".thumbs").join(format!("{stem}.png")))
}

/// True when `thumb` is a regular non-symlink file at least as recent as `src_meta` (if mtimes are available).
fn fresh_thumb(thumb: &Path, src_mtime: Option<std::time::SystemTime>) -> Option<File> {
    let meta = std::fs::symlink_metadata(thumb).ok()?;
    if !meta.file_type().is_file() || meta.len() < 8 {
        return None;
    }
    if let (Some(tm), Some(sm)) = (meta.modified().ok(), src_mtime) {
        if tm < sm {
            return None;
        }
    }
    OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(thumb).ok()
}

/// The picture in the file at `path`, no larger than `room` and never larger than it is; or why there is none, in words for the person.
/// Automatically prefers a fresh `.thumbs/image_NNNNNNNN.png` sidecar when present and streams originals via `lico_frame::thumbnail_from_reader`.
pub fn view(path: &Path, room: (u32, u32)) -> Result<View, &'static str> {
    let auto = auto_thumb_path(path);
    view_with_thumb(path, auto.as_deref(), room)
}

/// Like [`view`], with an explicit optional sidecar thumbnail path.
pub fn view_with_thumb(path: &Path, thumb: Option<&Path>, room: (u32, u32)) -> Result<View, &'static str> {
    let made = viewed(path, thumb, room);
    lico_util::heap::trim_heap();
    made
}

fn viewed(path: &Path, thumb: Option<&Path>, room: (u32, u32)) -> Result<View, &'static str> {
    let orig = open_chosen(path).map_err(|_| "This file cannot be read.")?;
    let meta = orig.file.metadata().map_err(|_| "This file cannot be read.")?;
    let bytes = meta.len();
    let src_mtime = meta.modified().ok();
    let (rw, rh) = (room.0.max(1), room.1.max(1));

    if let Some(thumb_file) = thumb.and_then(|t| fresh_thumb(t, src_mtime)) {
        if let Ok(frame) = thumbnail_from_reader(thumb_file, rw, rh) {
            let whole = probe_dimensions(orig.file).unwrap_or((frame.src_width, frame.src_height));
            return Ok(View { width: frame.width, height: frame.height, rgb: frame_to_rgb(&frame), whole, bytes });
        }
    }

    let frame = thumbnail_from_reader(orig.file, rw, rh).map_err(|e| match e {
        ThumbError::TooLarge(_) => "This picture is too large to show here.",
        ThumbError::Unsupported(_) => "Lico cannot show this kind of picture. Click its name to open it.",
        ThumbError::Invalid(_) => "This picture is damaged.",
    })?;
    Ok(View {
        width: frame.width,
        height: frame.height,
        rgb: frame_to_rgb(&frame),
        whole: (frame.src_width, frame.src_height),
        bytes,
    })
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
#[path = "../../../tests/components/screen/unit/fit_tests.rs"]
mod tests;

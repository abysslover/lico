//! The size of a PNG read from its first 33 bytes; nothing is decoded. A leaf of the host since M28-P10-S3 (it was `clipboard::png_size`): the pasted
//! pictures, the screen tools and the window judge a picture by it and need not name the clipboard for it.

/// The largest width or height of a picture that is accepted (read from the PNG header; nothing is decoded).
pub const MAX_SIDE: u32 = 8000;
/// The smallest PNG this reader can look at: the signature (8 bytes) and the IHDR chunk (4 + 4 + 13 + 4 bytes).
const HEAD_BYTES: usize = 33;

/// Why bytes were refused as a picture: `bad_image` or `too_large`, and the sentence for a person.
#[derive(Debug, PartialEq, Eq)]
pub struct PngFault {
    pub reason: &'static str,
    pub detail: String,
}

impl PngFault {
    fn new(reason: &'static str, detail: impl Into<String>) -> PngFault {
        PngFault { reason, detail: detail.into() }
    }
}

/// The size of a PNG from its header (signature, then an IHDR chunk of 13 bytes); nothing is decoded. A side of 0 or bytes that are not a PNG header
/// are `bad_image`; a side over `MAX_SIDE` is `too_large`.
pub fn png_size(data: &[u8]) -> Result<(u32, u32), PngFault> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if data.len() < HEAD_BYTES || data[..8] != SIGNATURE || data[8..12] != [0, 0, 0, 13] || &data[12..16] != b"IHDR" {
        return Err(PngFault::new("bad_image", "the bytes are not a PNG (no signature and IHDR chunk)"));
    }
    let side = |at: usize| u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    let (w, h) = (side(16), side(20));
    if w == 0 || h == 0 {
        return Err(PngFault::new("bad_image", format!("the PNG header says {w} x {h}")));
    }
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(PngFault::new("too_large", format!("the picture is {w} x {h}, over {MAX_SIDE} pixels on a side")));
    }
    Ok((w, h))
}

#[cfg(test)]
#[path = "../../../tests/components/host-fs/unit/png_head_tests.rs"]
mod tests;

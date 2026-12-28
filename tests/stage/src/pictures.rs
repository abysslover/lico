//! Pictures the tests paste, drop and send.

use lico_png::testing::{encode, gradient, noise, slow_crc};

/// A whole PNG and its pixels: a gradient, or noise that does not get smaller.
pub fn make_png(w: u32, h: u32, noisy: bool) -> (Vec<u8>, Vec<u8>) {
    let pixels = if noisy { noise(w as usize, h as usize, u64::from(w) << 16 | u64::from(h)) } else { gradient(w as usize, h as usize) };
    (encode(&pixels, w, h), pixels)
}

/// The first 33 bytes of a PNG that says it has this size; there is no picture behind them.
pub fn forged_head(w: u32, h: u32) -> Vec<u8> {
    let chunk = [b"IHDR", &w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    [b"\x89PNG\r\n\x1a\n", &13u32.to_be_bytes()[..], &chunk, &slow_crc(&chunk).to_be_bytes()].concat()
}

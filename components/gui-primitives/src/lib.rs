//! Layer-0 GUI primitives for Lico: pixel blitting, dark/light theme mapping,
//! scroll-step planning, cached text controls, and pixel icons.

pub mod controls;
pub mod icons;
pub mod lang;
pub mod look;
pub mod pixels;
pub mod scroll;
pub mod theme;
pub mod words;

/// Default monospace font size in logical pixels.
pub const FONT_PX: f32 = 14.0;

/// Default window background colour (`0xAARRGGBB`).
pub const BACKGROUND: u32 = 0xFF10_1418;

/// Characters that take two display columns (CJK, fullwidth, emoji).
pub fn wide(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0x1F300..=0x1FAFF
    )
}

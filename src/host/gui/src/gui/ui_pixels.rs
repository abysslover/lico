//! The pixel work of the main view (moved out of `ui.rs` by M28-P07g so that it is under 800 lines): the scroll step's move of kept rows, the rows a glyph run reaches, the filled
//! rectangle, and the blit of a text buffer into the frame (a covered pixel replaced, a partly covered one mixed per channel).

use super::*;

/// The scroll step's move: the kept rows go to their new place, every other row is background, and the list column is background again
/// (it is drawn anew with its rows). What follows is the code of a full repaint.
pub(super) fn keep_rows(buf: &mut [u32], width: usize, list_w: usize, shift: &scroll::Shift, cleared: &[(i32, i32)]) {
    if shift.dy != 0 {
        buf.copy_within(shift.lo as usize * width..shift.hi as usize * width, (shift.lo + shift.dy) as usize * width);
    }
    for &(a, b) in cleared {
        buf[a as usize * width..b as usize * width].fill(super::super::theme::tone(BACKGROUND));
    }
    for y in (shift.lo + shift.dy) as usize..(shift.hi + shift.dy) as usize {
        buf[y * width..y * width + list_w.min(width)].fill(super::super::theme::tone(BACKGROUND));
    }
}

/// The pixel rows that the glyph bitmaps of one buffer line reach, without drawing anything.
pub(super) fn line_extent(buffer: &mut Buffer, fs: &mut FontSystem, swash: &mut SwashCache, line: usize, ox: i32, oy: i32) -> Extent {
    let mut extent = Extent::EMPTY;
    for run in buffer.layout_runs().filter(|run| run.line_i == line) {
        for glyph in run.glyphs {
            let physical = glyph.physical((0., run.line_y), 1.0);
            let Some(image) = swash.get_image(fs, physical.cache_key).as_ref() else { continue };
            if image.content == SwashContent::SubpixelMask {
                continue;
            }
            let y0 = physical.y - image.placement.top + oy;
            extent.add(physical.x + image.placement.left + ox, y0, y0 + image.placement.height as i32);
        }
    }
    extent
}

/// What `blit_with` does with the glyphs of one buffer line.
pub(in crate::gui) enum Mode<'a> {
    All,
    Skip,
    Rows(&'a [(i32, i32)]), // only the pixel rows in these ranges
}

/// Per buffer line: what to draw of it, and where the extents of the lines that were drawn in full are written.
pub(in crate::gui) struct Lines<'a> {
    pub modes: &'a [Mode<'a>],
    pub extents: &'a mut [Extent],
}

pub(in crate::gui) fn rect(buf: &mut [u32], width: usize, height: usize, x: i32, y: i32, w: i32, h: i32, color: u32) { let color = super::super::theme::tone(color); // M24-P11d: the colour as the theme paints it
    for row in y.max(0)..(y + h).min(height as i32) {
        for col in x.max(0)..(x + w).min(width as i32) {
            if let Some(px) = buf.get_mut(row as usize * width + col as usize) {
                *px = color;
            }
        }
    }
}

pub(in crate::gui) fn blit(buffer: &mut Buffer, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, ox: i32, oy: i32, clip_x: i32, ink: Color) {
    blit_with(buffer, fs, swash, buf, width, height, ox, oy, clip_x, ink, None);
}

#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn blit_with(buffer: &mut Buffer, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, ox: i32, oy: i32, clip_x: i32, ink: Color, mut lines: Option<Lines>) {
    // what `Buffer::draw` does, but a glyph's bitmap is blended row by row from its pixels (most are empty) instead of through a callback per pixel
    buffer.shape_until_scroll(fs, false);
    let clip = clip_x.min(width as i32);
    let modes: Option<&[Mode]> = lines.as_ref().map(|l| l.modes);
    for run in buffer.layout_runs() {
        let mode = modes.map_or(&Mode::All, |m| &m[run.line_i]);
        if matches!(mode, Mode::Skip) {
            continue;
        }
        for glyph in run.glyphs {
            let physical = glyph.physical((0., run.line_y), 1.0);
            let ink = super::super::theme::tone_ink(glyph.color_opt.unwrap_or(ink));
            let Some(image) = swash.get_image(fs, physical.cache_key).as_ref() else { continue };
            let (gw, gh) = (image.placement.width as i32, image.placement.height as i32);
            let (x0, y0) = (physical.x + image.placement.left + ox, physical.y - image.placement.top + oy);
            let (bytes, colored) = match image.content {
                SwashContent::Mask => (1, false),
                SwashContent::Color => (4, true),
                SwashContent::SubpixelMask => continue, // cosmic-text draws nothing for it either
            };
            if let (Some(l), Mode::All) = (lines.as_mut(), mode) {
                l.extents[run.line_i].add(x0, y0, y0 + gh);
            }
            let (first, last) = ((-x0).max(0).min(gw), (clip - x0).clamp(0, gw)); // the columns that fall inside the picture
            if first >= last {
                continue;
            }
            let (r, g, b) = (ink.r() as u32, ink.g() as u32, ink.b() as u32);
            for row in 0..gh {
                let py = y0 + row;
                if py < 0 || py as usize >= height {
                    continue;
                }
                if let Mode::Rows(rows) = mode {
                    if !rows.iter().any(|&(a, b)| py >= a && py < b) {
                        continue;
                    }
                }
                let line = &mut buf[py as usize * width + (x0 + first) as usize..py as usize * width + (x0 + last) as usize];
                let from = (row * gw + first) as usize * bytes;
                let source = &image.data[from..from + (last - first) as usize * bytes];
                if colored {
                    for (dst, texel) in line.iter_mut().zip(source.chunks_exact(4)) {
                        blend(dst, texel[0] as u32, texel[1] as u32, texel[2] as u32, texel[3] as u32);
                    }
                } else {
                    for (dst, &alpha) in line.iter_mut().zip(source) {
                        blend(dst, r, g, b, alpha as u32);
                    }
                }
            }
        }
    }
}

/// One pixel of a glyph over what is there: a covered pixel is replaced, a partly covered one is mixed per channel.
#[inline(always)]
fn blend(dst: &mut u32, r: u32, g: u32, b: u32, alpha: u32) {
    if alpha == 0 {
        return;
    }
    *dst = if alpha == 255 {
        0xFF00_0000 | r << 16 | g << 8 | b
    } else {
        let mix = |s: u32, shift: u32| {
            let d = (*dst >> shift) & 0xFF;
            ((d as i32 + (s as i32 - d as i32) * alpha as i32 / 255) as u32) & 0xFF
        };
        0xFF00_0000 | mix(r, 16) << 16 | mix(g, 8) << 8 | mix(b, 0)
    };
}

#[cfg(test)]
#[path = "ui_pixels_tests.rs"]
mod tests;

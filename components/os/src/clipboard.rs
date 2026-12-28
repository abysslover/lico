//! Windows clipboard read/write for UTF-8 text and PNG/DIB images via Win32 `user32`/`kernel32`.
#![allow(clippy::all, non_snake_case)]

use std::ffi::c_void;
use std::time::{Duration, Instant};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_DIBV5: u32 = 17;
const GMEM_MOVEABLE: u32 = 0x0002;
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(hwnd: isize) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> isize;
    fn SetClipboardData(format: u32, mem: isize) -> isize;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
    fn GlobalFree(mem: isize) -> isize;
    fn GlobalLock(mem: isize) -> *mut c_void;
    fn GlobalUnlock(mem: isize) -> i32;
    fn GlobalSize(mem: isize) -> usize;
}

/// What a clipboard image read produced: raw PNG bytes (preferred) or decoded top-down RGBA pixels from a DIB.
pub enum WinImage {
    Png(Vec<u8>),
    Rgba { width: u32, height: u32, pixels: Vec<u8> },
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

fn open() -> Result<Guard, &'static str> {
    let deadline = Instant::now() + Duration::from_millis(80);
    loop {
        if unsafe { OpenClipboard(0) } != 0 {
            return Ok(Guard);
        }
        if Instant::now() >= deadline {
            return Err("x_error");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn png_format() -> u32 {
    let name: [u16; 4] = [b'P' as u16, b'N' as u16, b'G' as u16, 0];
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

fn read_global(handle: isize, limit: usize) -> Result<Vec<u8>, &'static str> {
    if handle == 0 {
        return Err("empty");
    }
    let size = unsafe { GlobalSize(handle) };
    if size == 0 {
        return Err("empty");
    }
    if size > limit {
        return Err("too_large");
    }
    let ptr = unsafe { GlobalLock(handle) } as *const u8;
    if ptr.is_null() {
        return Err("x_error");
    }
    let data = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
    unsafe { GlobalUnlock(handle) };
    Ok(data)
}

fn write_global(bytes: &[u8]) -> Result<isize, &'static str> {
    let h = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
    if h == 0 {
        return Err("x_error");
    }
    let ptr = unsafe { GlobalLock(h) } as *mut u8;
    if ptr.is_null() {
        unsafe { GlobalFree(h) };
        return Err("x_error");
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        GlobalUnlock(h);
    }
    Ok(h)
}

/// Reads UTF-8 text from the Windows clipboard (`CF_UNICODETEXT`), normalizing `\r\n` to `\n`.
pub fn read_text(limit: usize) -> Result<String, &'static str> {
    let _g = open()?;
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } == 0 {
        return Err("empty");
    }
    let h = unsafe { GetClipboardData(CF_UNICODETEXT) };
    if h == 0 {
        return Err("empty");
    }
    let max_bytes = limit.saturating_mul(2).saturating_add(4);
    let raw = read_global(h, max_bytes)?;
    let words: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&w| w != 0).collect();
    let text = String::from_utf16_lossy(&words).replace("\r\n", "\n");
    if text.len() > limit {
        return Err("too_large");
    }
    Ok(text)
}

/// Writes UTF-8 text onto the Windows clipboard as `CF_UNICODETEXT`.
pub fn write_text(text: &str) -> Result<(), &'static str> {
    let _g = open()?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err("x_error");
    }
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    for w in text.encode_utf16().chain([0u16]) {
        bytes.extend_from_slice(&w.to_le_bytes());
    }
    let h = write_global(&bytes)?;
    if unsafe { SetClipboardData(CF_UNICODETEXT, h) } == 0 {
        unsafe { GlobalFree(h) };
        return Err("x_error");
    }
    Ok(())
}

/// Writes raw PNG bytes onto the Windows clipboard under the registered `"PNG"` format.
pub fn write_png(png: &[u8]) -> Result<(), &'static str> {
    let fmt = png_format();
    if fmt == 0 {
        return Err("x_error");
    }
    let _g = open()?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err("x_error");
    }
    let h = write_global(png)?;
    if unsafe { SetClipboardData(fmt, h) } == 0 {
        unsafe { GlobalFree(h) };
        return Err("x_error");
    }
    Ok(())
}

/// Reads an image from the Windows clipboard: prefers registered `"PNG"`, falls back to `CF_DIB`/`CF_DIBV5`.
pub fn read_image(limit: usize) -> Result<WinImage, &'static str> {
    let _g = open()?;
    let fmt = png_format();
    if fmt != 0 && unsafe { IsClipboardFormatAvailable(fmt) } != 0 {
        let h = unsafe { GetClipboardData(fmt) };
        return Ok(WinImage::Png(read_global(h, limit)?));
    }
    for dib_fmt in [CF_DIBV5, CF_DIB] {
        if unsafe { IsClipboardFormatAvailable(dib_fmt) } != 0 {
            let h = unsafe { GetClipboardData(dib_fmt) };
            let raw = read_global(h, limit.saturating_mul(4).max(64 * 1024 * 1024))?;
            return decode_dib(&raw);
        }
    }
    Err("empty")
}

fn le_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn le_i32(b: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn le_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

/// Decodes uncompressed 24-bit BGR or 32-bit BGRA Windows DIB (`BITMAPINFOHEADER` / `BITMAPV5HEADER`) into top-down RGBA.
fn decode_dib(raw: &[u8]) -> Result<WinImage, &'static str> {
    let hdr = le_u32(raw, 0).ok_or("unsupported")? as usize;
    if hdr < 40 || raw.len() < hdr {
        return Err("unsupported");
    }
    let w = le_i32(raw, 4).ok_or("unsupported")?;
    let h = le_i32(raw, 8).ok_or("unsupported")?;
    let bpp = le_u16(raw, 14).ok_or("unsupported")?;
    let comp = le_u32(raw, 16).ok_or("unsupported")?;
    let colors_used = le_u32(raw, 32).unwrap_or(0) as usize;
    if w <= 0 || h == 0 || w > 16384 || h.unsigned_abs() > 16384 {
        return Err("unsupported");
    }
    if !matches!(bpp, 24 | 32) || !matches!(comp, BI_RGB | BI_BITFIELDS) {
        return Err("unsupported");
    }
    let extra_masks = if hdr == 40 && comp == BI_BITFIELDS { 12 } else { 0 };
    let offset = hdr + extra_masks + colors_used * 4;
    let (width, height) = (w as u32, h.unsigned_abs());
    let top_down = h < 0;
    let stride = ((width as usize * (bpp as usize / 8)) + 3) & !3;
    let need = offset.checked_add(stride.checked_mul(height as usize).ok_or("too_large")?).ok_or("too_large")?;
    if raw.len() < need {
        return Err("unsupported");
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    for row in 0..height as usize {
        let src_row = if top_down { row } else { height as usize - 1 - row };
        let src = &raw[offset + src_row * stride..];
        let dst = &mut pixels[row * width as usize * 4..];
        if bpp == 32 {
            for x in 0..width as usize {
                let (s, d) = (x * 4, x * 4);
                dst[d] = src[s + 2];
                dst[d + 1] = src[s + 1];
                dst[d + 2] = src[s];
                dst[d + 3] = if src[s + 3] == 0 { 255 } else { src[s + 3] };
            }
        } else {
            for x in 0..width as usize {
                let (s, d) = (x * 3, x * 4);
                dst[d] = src[s + 2];
                dst[d + 1] = src[s + 1];
                dst[d + 2] = src[s];
                dst[d + 3] = 255;
            }
        }
    }
    Ok(WinImage::Rgba { width, height, pixels })
}

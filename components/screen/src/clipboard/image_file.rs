//! Streaming clipboard image reader (`read_image_to_file`): reads `image/png`, `image/jpeg`, or `image/webp` from the clipboard directly into an owner-only (`0600`, `O_NOFOLLOW`) temporary
//! file on disk chunk-by-chunk (X11 single-reply or `INCR`), checking only the magic header. Zero forced downscaling (`fit()` is never called), zero `MAX_SIDE` or `32 MiB` storage cap, and
//! bounded RAM regardless of image size.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use lico_os::unix::fs::{OpenOptionsExt, PermissionsExt};
use lico_util::flags::O_NOFOLLOW;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, Property};
use x11rb::protocol::Event;

#[cfg(not(windows))]
use super::{open, xe, ReadLimits, Selection, Session};
use super::ClipError;

/// Read properties in 1 MiB slices (256k 32-bit longs) so neither single-reply nor INCR buffers a huge image in RAM.
const CHUNK_LONGS: u32 = 256 * 1024;
const WRITE_BUF: usize = 64 * 1024;

/// Atoms negotiated when pasting an image without re-encoding.
#[derive(Clone, Copy, Debug)]
pub struct ImageAtoms {
    pub png: Atom,
    pub jpeg: Atom,
    pub webp: Atom,
}

/// Verified temporary image file streamed directly from the clipboard into `dir`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TempClipImage {
    pub temp_path: PathBuf,
    pub ext: &'static str,
    pub mime: &'static str,
    pub size: u64,
    pub incr_chunks: u32,
}

/// Picks the best image target offered by the clipboard owner: `image/png`, then `image/jpeg`, then `image/webp`.
pub fn pick_image_target(offered: &[Atom], atoms: &ImageAtoms) -> Result<Atom, ClipError> {
    [atoms.png, atoms.jpeg, atoms.webp]
        .into_iter()
        .find(|a| offered.contains(a))
        .ok_or_else(|| ClipError::new("unsupported_format", format!("the owner offers {} targets, none of them image/png, image/jpeg, or image/webp", offered.len())))
}

/// Detects canonical `(ext, mime)` from the first 12+ image magic bytes (no pixel decoding, no dimension limit).
pub fn detect_magic(head: &[u8]) -> Option<(&'static str, &'static str)> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else {
        None
    }
}

/// Streaming sink that writes chunks to `BufWriter<W>` while capturing the first 16 bytes for magic-header validation.
pub struct StreamedWriter<W: Write> {
    writer: BufWriter<W>,
    head: [u8; 16],
    head_len: usize,
    size: u64,
}

impl<W: Write> StreamedWriter<W> {
    pub fn new(inner: W) -> Self {
        Self { writer: BufWriter::with_capacity(WRITE_BUF, inner), head: [0u8; 16], head_len: 0, size: 0 }
    }

    pub fn push(&mut self, chunk: &[u8]) -> io::Result<()> {
        if chunk.is_empty() {
            return Ok(());
        }
        if self.head_len < self.head.len() {
            let take = (self.head.len() - self.head_len).min(chunk.len());
            self.head[self.head_len..self.head_len + take].copy_from_slice(&chunk[..take]);
            self.head_len += take;
        }
        self.writer.write_all(chunk)?;
        self.size = self.size.saturating_add(chunk.len() as u64);
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<([u8; 16], usize, u64)> {
        self.writer.flush()?;
        Ok((self.head, self.head_len, self.size))
    }
}

struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    fn create(dir: &Path) -> Result<(Self, File), ClipError> {
        for _ in 0..8 {
            let path = dir.join(format!(".tmp-clip-{}.part", lico_util::random::random_hex(12)));
            match OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(O_NOFOLLOW).open(&path) {
                Ok(file) => {
                    let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
                    return Ok((Self { path: Some(path) }, file));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(io_err(e)),
            }
        }
        Err(ClipError::new("write_failed", "could not create temporary clipboard image file"))
    }

    fn keep(mut self) -> PathBuf {
        self.path.take().unwrap_or_default()
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn io_err(e: io::Error) -> ClipError {
    let reason = if e.raw_os_error() == Some(28) { "disk_full" } else { "write_failed" };
    ClipError::new(reason, e.to_string())
}

#[cfg(not(windows))]
fn stream_property_slice(session: &Session, sink: &mut StreamedWriter<File>, delete_at_end: bool) -> Result<bool, ClipError> {
    let mut offset_longs = 0u32;
    loop {
        let reply = session
            .conn
            .get_property(false, session.win, session.property, AtomEnum::ANY, offset_longs, CHUNK_LONGS)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        if reply.type_ == x11rb::NONE {
            return Ok(false);
        }
        if !reply.value.is_empty() {
            if let Err(e) = sink.push(&reply.value) {
                return Err(io_err(e));
            }
        }
        if reply.bytes_after == 0 {
            if delete_at_end {
                session.conn.delete_property(session.win, session.property).map_err(xe)?;
                session.conn.flush().map_err(xe)?;
            }
            return Ok(true);
        }
        let step_longs = (reply.value.len() / 4) as u32;
        if step_longs == 0 {
            return Err(ClipError::new("x_error", "X11 property stalled with remaining bytes"));
        }
        offset_longs = offset_longs.saturating_add(step_longs);
    }
}

#[cfg(not(windows))]
fn take_to_writer(session: &Session, sink: &mut StreamedWriter<File>) -> Result<u32, ClipError> {
    let first = session
        .conn
        .get_property(false, session.win, session.property, AtomEnum::ANY, 0, CHUNK_LONGS)
        .map_err(xe)?
        .reply()
        .map_err(xe)?;
    if first.type_ == x11rb::NONE {
        return Err(ClipError::new("empty", "the owner set no data"));
    }
    if first.type_ != session.incr {
        if let Err(e) = sink.push(&first.value) {
            let _ = session.conn.delete_property(session.win, session.property);
            let _ = session.conn.flush();
            return Err(io_err(e));
        }
        if first.bytes_after > 0 {
            let mut offset_longs = (first.value.len() / 4) as u32;
            loop {
                let reply = session
                    .conn
                    .get_property(false, session.win, session.property, AtomEnum::ANY, offset_longs, CHUNK_LONGS)
                    .map_err(xe)?
                    .reply()
                    .map_err(xe)?;
                if !reply.value.is_empty() {
                    if let Err(e) = sink.push(&reply.value) {
                        let _ = session.conn.delete_property(session.win, session.property);
                        let _ = session.conn.flush();
                        return Err(io_err(e));
                    }
                }
                if reply.bytes_after == 0 {
                    break;
                }
                let step = (reply.value.len() / 4) as u32;
                if step == 0 {
                    break;
                }
                offset_longs = offset_longs.saturating_add(step);
            }
        }
        session.conn.delete_property(session.win, session.property).map_err(xe)?;
        session.conn.flush().map_err(xe)?;
        return Ok(0);
    }

    // Incremental transfer (INCR): delete property to trigger the first chunk, then stream each chunk straight to disk.
    session.conn.delete_property(session.win, session.property).map_err(xe)?;
    session.conn.flush().map_err(xe)?;
    let mut chunks = 0u32;
    loop {
        match session.event()? {
            Event::PropertyNotify(e) if e.window == session.win && e.atom == session.property && e.state == Property::NEW_VALUE => {
                let peek = session
                    .conn
                    .get_property(false, session.win, session.property, AtomEnum::ANY, 0, 0)
                    .map_err(xe)?
                    .reply()
                    .map_err(xe)?;
                if peek.type_ == x11rb::NONE {
                    continue;
                }
                if peek.bytes_after == 0 {
                    session.conn.delete_property(session.win, session.property).map_err(xe)?;
                    session.conn.flush().map_err(xe)?;
                    return Ok(chunks);
                }
                match stream_property_slice(session, sink, true) {
                    Ok(true) => chunks = chunks.saturating_add(1),
                    Ok(false) => continue,
                    Err(e) => {
                        session.take_the_rest();
                        return Err(e);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Streams a clipboard image (`image/png`, `image/jpeg`, or `image/webp`) directly into a `0600` temp file in `dir`, validating only magic bytes (zero downscaling, no size/dimension cap).
pub fn read_image_to_file(display: Option<&str>, dir: &Path, deadline: Duration) -> Result<TempClipImage, ClipError> {
    #[cfg(windows)]
    {
        let _ = (display, deadline);
        return read_image_to_file_windows(dir);
    }
    #[cfg(not(windows))]
    {
        let limits = ReadLimits { text_max: 0, image_max: usize::MAX, deadline };
        let (session, base_atoms) = open(display, Selection::Clipboard, &limits)?;
        let img_atoms = ImageAtoms {
            png: base_atoms.png,
            jpeg: session.atom(b"image/jpeg")?,
            webp: session.atom(b"image/webp")?,
        };
        let target = match session.targets()? {
            Some(offered) if offered.is_empty() => return Err(ClipError::new("empty", "the owner offers no targets")),
            Some(offered) => Some(pick_image_target(&offered, &img_atoms)?),
            None => None,
        };
        let asked = match target {
            Some(t) => session.ask(t)?,
            None => {
                let mut ok = false;
                for t in [img_atoms.png, img_atoms.jpeg, img_atoms.webp] {
                    if session.ask(t)? {
                        ok = true;
                        break;
                    }
                }
                ok
            }
        };
        if !asked {
            return Err(ClipError::new("empty", "the owner refused the picture"));
        }
        let (guard, file) = TempFileGuard::create(dir)?;
        let mut sink = StreamedWriter::new(file);
        let incr_chunks = take_to_writer(&session, &mut sink)?;
        let (head, head_len, size) = sink.finish().map_err(io_err)?;
        if size < 8 {
            return Err(ClipError::new("bad_image", "the clipboard image has fewer than 8 bytes"));
        }
        let (ext, mime) = detect_magic(&head[..head_len]).ok_or_else(|| ClipError::new("bad_image", "the clipboard bytes are not a PNG, JPEG, WebP, or GIF image"))?;
        Ok(TempClipImage { temp_path: guard.keep(), ext, mime, size, incr_chunks })
    }
}

#[cfg(windows)]
fn read_image_to_file_windows(dir: &Path) -> Result<TempClipImage, ClipError> {
    let (guard, file) = TempFileGuard::create(dir)?;
    match lico_os::clipboard::read_image(usize::MAX).map_err(super::win_clip_err)? {
        lico_os::clipboard::WinImage::Png(bytes) => {
            if bytes.len() < 8 {
                return Err(ClipError::new("bad_image", "the clipboard image is empty"));
            }
            let (ext, mime) = detect_magic(&bytes).ok_or_else(|| ClipError::new("bad_image", "not a valid image"))?;
            let mut w = BufWriter::with_capacity(WRITE_BUF, file);
            w.write_all(&bytes).and_then(|()| w.flush()).map_err(io_err)?;
            Ok(TempClipImage { temp_path: guard.keep(), ext, mime, size: bytes.len() as u64, incr_chunks: 0 })
        }
        lico_os::clipboard::WinImage::Rgba { width, height, pixels } => {
            let writer = BufWriter::with_capacity(WRITE_BUF, file);
            let mut png = lico_png::PngEncoder::new(writer, width, height).map_err(|e| ClipError::new("bad_image", e.to_string()))?;
            let mut row = vec![0u8; width as usize * 3];
            for line in pixels.chunks_exact(width as usize * 4) {
                for (dst, px) in row.chunks_exact_mut(3).zip(line.chunks_exact(4)) {
                    let a = u32::from(px[3]);
                    for i in 0..3 {
                        dst[i] = ((u32::from(px[i]) * a + 255 * (255 - a) + 127) / 255) as u8;
                    }
                }
                png.push_row(&row).map_err(|e| ClipError::new("bad_image", e.to_string()))?;
            }
            let mut writer = png.finish().map_err(|e| ClipError::new("bad_image", e.to_string()))?;
            writer.flush().map_err(io_err)?;
            let path = guard.keep();
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            Ok(TempClipImage { temp_path: path, ext: "png", mime: "image/png", size, incr_chunks: 0 })
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/components/screen/unit/clipboard/image_file_tests.rs"]
mod tests;

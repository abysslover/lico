//! Bounded-memory streaming thumbnailer (`thumbnail_from_reader`) and header-only dimension probe (`probe_dimensions`).
//! Never holds the full image in memory: PNG streams chunks -> 32 KiB DEFLATE ring window -> 2 scanlines -> `RowShrinker`;
//! baseline JPEG streams markers -> 1 MCU strip -> `RowShrinker` -> EXIF rotation on the tiny output thumbnail.
//! Std only, no `unsafe`.

use crate::inflate_stream::ZlibStream;
use crate::jpeg;
use crate::png;
use crate::{Error, Frame, ThumbError};
use std::io::{self, BufReader, Read};

/// Maximum source image width or height accepted by the streaming thumbnailer.
pub const MAX_THUMB_DIM: u32 = 65_536;
/// Maximum bytes per uncompressed scanline accepted by the streaming thumbnailer (512 KiB).
pub const MAX_THUMB_ROW_BYTES: usize = 512 * 1024;
/// Maximum uncompressed bytes processed by the streaming thumbnailer (512 MiB decompression-bomb guard).
pub const MAX_THUMB_INFLATED: u64 = 512 * 1024 * 1024;
/// Maximum PNG chunks accepted by the streaming thumbnailer (covers multi-hundred-MiB files with 8 KiB IDAT chunks).
const MAX_THUMB_CHUNKS: usize = 1_000_000;
/// Maximum header bytes scanned by `probe_dimensions` for JPEG markers before giving up.
const MAX_PROBE_SCAN: usize = 2 * 1024 * 1024;

/// A zero-allocation reader that yields `head[pos..len]` followed by `inner`.
pub(crate) struct PrefixReader<R: Read> {
    head: [u8; 16],
    pos: usize,
    len: usize,
    inner: R,
}

impl<R: Read> PrefixReader<R> {
    pub(crate) fn new(prefix: &[u8], inner: R) -> Self {
        let mut head = [0u8; 16];
        let len = prefix.len().min(head.len());
        head[..len].copy_from_slice(&prefix[..len]);
        Self { head, pos: 0, len, inner }
    }
}

impl<R: Read> Read for PrefixReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos < self.len {
            let take = buf.len().min(self.len - self.pos);
            buf[..take].copy_from_slice(&self.head[self.pos..self.pos + take]);
            self.pos += take;
            return Ok(take);
        }
        self.inner.read(buf)
    }
}

/// Computes target thumbnail size `(out_w, out_h)` fitting within `(max_w, max_h)` while preserving aspect ratio (never upscales).
pub(crate) fn fit_size(src_w: u32, src_h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let (mw, mh) = (max_w.max(1), max_h.max(1));
    if src_w <= mw && src_h <= mh {
        return (src_w, src_h);
    }
    let scale = (f64::from(mw) / f64::from(src_w)).min(f64::from(mh) / f64::from(src_h)).min(1.0);
    let out_w = (f64::from(src_w) * scale).round().clamp(1.0, f64::from(mw)) as u32;
    let out_h = (f64::from(src_h) * scale).round().clamp(1.0, f64::from(mh)) as u32;
    (out_w.min(src_w), out_h.min(src_h))
}

/// Exact integer area-weighted box filter accumulating `[u64; 4]` (R, G, B, A) buckets row-by-row.
/// Memory depends only on `out_w` (plus the output thumbnail `out_w * out_h * 4`), never on source height.
pub(crate) struct RowShrinker {
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
    taken: usize,
    row: usize,
    hsum: Vec<[u64; 4]>,
    acc: Vec<[u64; 4]>,
    pixels: Vec<u32>,
}

impl RowShrinker {
    pub(crate) fn new(sw: usize, sh: usize, dw: usize, dh: usize) -> Self {
        debug_assert!(sw > 0 && sh > 0 && dw > 0 && dh > 0 && dw <= sw && dh <= sh);
        let passthrough = sw == dw && sh == dh;
        Self {
            sw,
            sh,
            dw,
            dh,
            taken: 0,
            row: 0,
            hsum: if passthrough { Vec::new() } else { vec![[0u64; 4]; dw] },
            acc: if passthrough { Vec::new() } else { vec![[0u64; 4]; dw] },
            pixels: Vec::with_capacity(dw.saturating_mul(dh)),
        }
    }

    /// Feeds one source scanline (`sw` pixels in `0xAARRGGBB` format).
    pub(crate) fn push_pixels(&mut self, src: &[u32]) {
        debug_assert_eq!(src.len(), self.sw);
        if self.taken >= self.sh {
            return;
        }
        if self.sw == self.dw && self.sh == self.dh {
            self.pixels.extend_from_slice(src);
            self.taken += 1;
            self.row += 1;
            return;
        }
        let (sw, dw, sh, dh) = (self.sw as u64, self.dw as u64, self.sh as u64, self.dh as u64);
        for slot in &mut self.hsum {
            *slot = [0; 4];
        }
        let (mut i, mut bound) = (0usize, sw);
        for (x, &px) in src.iter().enumerate() {
            let a = u64::from((px >> 24) & 0xFF);
            let r = u64::from((px >> 16) & 0xFF);
            let g = u64::from((px >> 8) & 0xFF);
            let b = u64::from(px & 0xFF);
            let (mut pos, end) = (x as u64 * dw, (x as u64 + 1) * dw);
            loop {
                let take = end.min(bound) - pos;
                let dst = &mut self.hsum[i];
                dst[0] += take * r;
                dst[1] += take * g;
                dst[2] += take * b;
                dst[3] += take * a;
                pos += take;
                if pos == bound {
                    i += 1;
                    bound += sw;
                }
                if pos == end {
                    break;
                }
            }
        }
        let (mut pos, end) = (self.taken as u64 * dh, (self.taken as u64 + 1) * dh);
        let area = sw * sh;
        let two_area = 2 * area;
        loop {
            let vbound = (self.row as u64 + 1) * sh;
            let take = end.min(vbound) - pos;
            for (acc, h) in self.acc.iter_mut().zip(&self.hsum) {
                acc[0] += take * h[0];
                acc[1] += take * h[1];
                acc[2] += take * h[2];
                acc[3] += take * h[3];
            }
            pos += take;
            if pos == vbound {
                for acc in &mut self.acc {
                    let r = ((2 * acc[0] + area) / two_area) as u32;
                    let g = ((2 * acc[1] + area) / two_area) as u32;
                    let b = ((2 * acc[2] + area) / two_area) as u32;
                    let a = ((2 * acc[3] + area) / two_area) as u32;
                    self.pixels.push((a << 24) | (r << 16) | (g << 8) | b);
                    *acc = [0; 4];
                }
                self.row += 1;
            }
            if pos == end {
                break;
            }
        }
        self.taken += 1;
    }

    pub(crate) fn into_pixels(self) -> Vec<u32> {
        self.pixels
    }
}

/// Applies EXIF orientation `1..=8` to a decoded pixel buffer (`0xAARRGGBB`).
pub(crate) fn turn_pixels(pixels: Vec<u32>, w: usize, h: usize, turn: u16) -> (Vec<u32>, usize, usize) {
    if !(2..=8).contains(&turn) {
        return (pixels, w, h);
    }
    let (dw, dh) = if turn >= 5 { (h, w) } else { (w, h) };
    let mut out = Vec::with_capacity(pixels.len());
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
            out.push(pixels[sy * w + sx]);
        }
    }
    (out, dw, dh)
}

/// Parses EXIF orientation (tag `0x0112`, values `1..=8`) from a JPEG `APP1` segment body.
pub(crate) fn exif_orientation(app1_body: &[u8]) -> Option<u16> {
    let tiff = app1_body.strip_prefix(b"Exif\0\0")?;
    let little = match tiff.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let pair = [*tiff.get(at)?, *tiff.get(at + 1)?];
        Some(if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) })
    };
    if u16_at(2)? != 0x002A {
        return None;
    }
    let (a, b) = (u32::from(u16_at(4)?), u32::from(u16_at(6)?));
    let dir = if little { (b << 16) | a } else { (a << 16) | b } as usize;
    let first = dir.checked_add(2)?;
    let max_entries = tiff.len().checked_sub(first)? / 12;
    let count = usize::from(u16_at(dir)?).min(max_entries);
    let entry = (0..count).map(|n| first + n * 12).find(|&at| u16_at(at) == Some(0x0112))?;
    let val = u16_at(entry + 8)?;
    (1..=8).contains(&val).then_some(val)
}

pub(crate) fn map_error(e: Error) -> ThumbError {
    match e {
        Error::Unsupported(what) => ThumbError::Unsupported(what),
        Error::NotAnImage => ThumbError::Unsupported("unsupported image format"),
        Error::TooBig => ThumbError::TooLarge("image exceeds thumbnail cap"),
        Error::Truncated => ThumbError::Invalid("the image is cut short"),
        Error::Chunk(why) | Error::Inflate(why) | Error::Marker(why) | Error::Huffman(why) => ThumbError::Invalid(why),
        Error::Crc => ThumbError::Invalid("a chunk has a wrong checksum"),
        Error::Adler => ThumbError::Invalid("the compressed data has a wrong checksum"),
        Error::Dimensions => ThumbError::Invalid("the image has no width or height"),
    }
}

fn read_exact_or_eof<R: Read>(r: &mut R, buf: &mut [u8]) -> Result<usize, ThumbError> {
    let mut got = 0;
    while got < buf.len() {
        match r.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(ThumbError::Invalid("the stream could not be read")),
        }
    }
    Ok(got)
}

fn read_exact_checked<R: Read>(r: &mut R, buf: &mut [u8]) -> Result<(), ThumbError> {
    if read_exact_or_eof(r, buf)? < buf.len() {
        return Err(ThumbError::Invalid("the image is cut short"));
    }
    Ok(())
}

fn read_chunk_head<R: Read>(r: &mut R) -> Result<(usize, [u8; 4]), ThumbError> {
    let mut head = [0u8; 8];
    read_exact_checked(r, &mut head)?;
    let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if len > 0x7fff_ffff {
        return Err(ThumbError::Invalid("a chunk longer than 2 GiB"));
    }
    Ok((len, [head[4], head[5], head[6], head[7]]))
}

fn skip_chunk_checked<R: Read>(r: &mut R, mut rem: usize, kind: [u8; 4]) -> Result<(), ThumbError> {
    let mut crc = png::crc32_update(!0u32, &kind);
    let mut scratch = [0u8; 8192];
    while rem > 0 {
        let take = rem.min(scratch.len());
        read_exact_checked(r, &mut scratch[..take])?;
        crc = png::crc32_update(crc, &scratch[..take]);
        rem -= take;
    }
    let mut tail = [0u8; 4];
    read_exact_checked(r, &mut tail)?;
    if !crc != u32::from_be_bytes(tail) {
        return Err(ThumbError::Invalid("a chunk has a wrong checksum"));
    }
    Ok(())
}

/// Streams contiguous `IDAT` chunk payloads directly into `ZlibStream`, verifying every chunk's CRC32 incrementally.
struct IdatReader<R: Read> {
    inner: R,
    rem: usize,
    crc: u32,
    chunks: usize,
    done: bool,
    next_chunk: Option<(usize, [u8; 4])>,
    err: Option<ThumbError>,
}

impl<R: Read> IdatReader<R> {
    fn new(inner: R, first_len: usize, chunks: usize) -> Self {
        let crc = png::crc32_update(!0u32, b"IDAT");
        Self { inner, rem: first_len, crc, chunks, done: false, next_chunk: None, err: None }
    }

    fn finish_chunk_and_advance(&mut self) -> Result<bool, ThumbError> {
        let mut tail = [0u8; 4];
        read_exact_checked(&mut self.inner, &mut tail)?;
        if !self.crc != u32::from_be_bytes(tail) {
            return Err(ThumbError::Invalid("a chunk has a wrong checksum"));
        }
        loop {
            let (len, kind) = read_chunk_head(&mut self.inner)?;
            self.chunks += 1;
            if self.chunks > MAX_THUMB_CHUNKS {
                return Err(ThumbError::Invalid("too many chunks"));
            }
            if &kind == b"IDAT" {
                self.crc = png::crc32_update(!0u32, &kind);
                if len == 0 {
                    let mut empty_tail = [0u8; 4];
                    read_exact_checked(&mut self.inner, &mut empty_tail)?;
                    if !self.crc != u32::from_be_bytes(empty_tail) {
                        return Err(ThumbError::Invalid("a chunk has a wrong checksum"));
                    }
                    continue;
                }
                self.rem = len;
                return Ok(true);
            }
            self.next_chunk = Some((len, kind));
            self.done = true;
            return Ok(false);
        }
    }
}

impl<R: Read> Read for IdatReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.done || buf.is_empty() {
            return Ok(0);
        }
        while self.rem == 0 {
            match self.finish_chunk_and_advance() {
                Ok(true) => break,
                Ok(false) => return Ok(0),
                Err(e) => {
                    self.err = Some(e);
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "png idat error"));
                }
            }
        }
        let take = buf.len().min(self.rem);
        loop {
            match self.inner.read(&mut buf[..take]) {
                Ok(0) => {
                    self.err = Some(ThumbError::Invalid("the image is cut short"));
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated idat"));
                }
                Ok(n) => {
                    self.crc = png::crc32_update(self.crc, &buf[..n]);
                    self.rem -= n;
                    return Ok(n);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.err = Some(ThumbError::Invalid("the stream could not be read"));
                    return Err(e);
                }
            }
        }
    }
}

fn png_thumbnail<R: Read>(mut r: R, max_w: u32, max_h: u32) -> Result<Frame, ThumbError> {
    let (ihdr_len, ihdr_kind) = read_chunk_head(&mut r)?;
    if &ihdr_kind != b"IHDR" || ihdr_len != 13 {
        return Err(ThumbError::Invalid("the first chunk is not a header of 13 bytes"));
    }
    let mut ihdr_data = [0u8; 13];
    read_exact_checked(&mut r, &mut ihdr_data)?;
    let mut ihdr_crc = [0u8; 4];
    read_exact_checked(&mut r, &mut ihdr_crc)?;
    let calc = !png::crc32_update(png::crc32_update(!0u32, &ihdr_kind), &ihdr_data);
    if calc != u32::from_be_bytes(ihdr_crc) {
        return Err(ThumbError::Invalid("a chunk has a wrong checksum"));
    }
    let h = png::parse_ihdr(&ihdr_data).map_err(map_error)?;
    if h.width > MAX_THUMB_DIM || h.height > MAX_THUMB_DIM {
        return Err(ThumbError::TooLarge("image dimensions exceed thumbnail cap"));
    }
    let ch = png::channels(h.colour);
    let depth = h.depth as usize;
    let w = h.width as usize;
    let ht = h.height as usize;
    let row_bytes = w.checked_mul(ch).and_then(|v| v.checked_mul(depth / 8)).ok_or(ThumbError::TooLarge("scanline exceeds thumbnail cap"))?;
    if row_bytes > MAX_THUMB_ROW_BYTES {
        return Err(ThumbError::TooLarge("scanline exceeds thumbnail cap"));
    }
    let stride = 1usize.checked_add(row_bytes).ok_or(ThumbError::TooLarge("scanline exceeds thumbnail cap"))?;
    let expected = (ht as u64).checked_mul(stride as u64).ok_or(ThumbError::TooLarge("uncompressed size exceeds thumbnail cap"))?;
    if expected > MAX_THUMB_INFLATED {
        return Err(ThumbError::TooLarge("uncompressed size exceeds thumbnail cap"));
    }
    let bpp = (ch * depth / 8).max(1);

    let mut palette: Option<Vec<u8>> = None;
    let mut chunks = 1usize;
    let first_idat_len = loop {
        let (len, kind) = read_chunk_head(&mut r)?;
        chunks += 1;
        if chunks > MAX_THUMB_CHUNKS {
            return Err(ThumbError::Invalid("too many chunks"));
        }
        match &kind {
            b"IHDR" => return Err(ThumbError::Invalid("a second header")),
            b"PLTE" => {
                if len == 0 || len % 3 != 0 || len > 768 {
                    return Err(ThumbError::Invalid("a palette that is not 1 to 256 whole entries"));
                }
                let mut data = vec![0u8; len];
                read_exact_checked(&mut r, &mut data)?;
                let mut crc_tail = [0u8; 4];
                read_exact_checked(&mut r, &mut crc_tail)?;
                let c = !png::crc32_update(png::crc32_update(!0u32, &kind), &data);
                if c != u32::from_be_bytes(crc_tail) {
                    return Err(ThumbError::Invalid("a chunk has a wrong checksum"));
                }
                if palette.is_none() {
                    palette = Some(data);
                }
            }
            b"IDAT" => break len,
            b"IEND" => return Err(ThumbError::Invalid("no image data")),
            k if k[0] & 0x20 == 0 => return Err(ThumbError::Unsupported("a critical chunk this decoder does not know")),
            _ => skip_chunk_checked(&mut r, len, kind)?,
        }
    };
    if h.colour == 3 && palette.is_none() {
        return Err(ThumbError::Invalid("a palette image without a palette"));
    }

    let idat_reader = IdatReader::new(r, first_idat_len, chunks);
    let mut zlib = ZlibStream::new(idat_reader, expected, MAX_THUMB_INFLATED).map_err(map_error)?;
    let (out_w, out_h) = fit_size(h.width, h.height, max_w, max_h);
    let mut shrinker = RowShrinker::new(w, ht, out_w as usize, out_h as usize);
    let mut prev_row = vec![0u8; row_bytes];
    let mut cur_raw = vec![0u8; stride];
    let mut px_row = Vec::with_capacity(w);
    for y in 0..ht {
        if let Err(e) = zlib.read_exact_out(&mut cur_raw) {
            let reader = zlib.into_inner();
            return Err(reader.err.unwrap_or_else(|| map_error(e)));
        }
        png::unfilter_row(cur_raw[0], &mut cur_raw[1..], (y > 0).then_some(&prev_row[..]), bpp).map_err(map_error)?;
        px_row.clear();
        png::convert_row(&cur_raw[1..], h.colour, h.depth, palette.as_deref(), &mut px_row).map_err(map_error)?;
        shrinker.push_pixels(&px_row);
        prev_row.copy_from_slice(&cur_raw[1..]);
    }
    let mut idat = match zlib.finish() {
        Ok(idat) => idat,
        Err(e) => return Err(map_error(e)),
    };
    if let Some(err) = idat.err.take() {
        return Err(err);
    }

    // Drain remaining chunks until IEND, validating CRCs.
    let mut pending = idat.next_chunk.take();
    let mut chunks = idat.chunks;
    let mut r = idat.inner;
    loop {
        let (len, kind) = match pending.take() {
            Some(c) => c,
            None => {
                chunks += 1;
                if chunks > MAX_THUMB_CHUNKS {
                    return Err(ThumbError::Invalid("too many chunks"));
                }
                read_chunk_head(&mut r)?
            }
        };
        match &kind {
            b"IEND" => {
                if len != 0 {
                    return Err(ThumbError::Invalid("IEND is not empty"));
                }
                skip_chunk_checked(&mut r, 0, kind)?;
                break;
            }
            b"IHDR" => return Err(ThumbError::Invalid("a second header")),
            b"IDAT" => return Err(ThumbError::Invalid("non-contiguous IDAT")),
            k if k[0] & 0x20 == 0 => return Err(ThumbError::Unsupported("a critical chunk this decoder does not know")),
            _ => skip_chunk_checked(&mut r, len, kind)?,
        }
    }

    Ok(Frame { width: out_w, height: out_h, pixels: shrinker.into_pixels(), src_width: h.width, src_height: h.height })
}

/// Streams a PNG or baseline JPEG from `r` into a thumbnail fitting within `(max_w, max_h)` with bounded memory.
pub fn thumbnail_from_reader<R: Read>(r: R, max_w: u32, max_h: u32) -> Result<Frame, ThumbError> {
    if max_w == 0 || max_h == 0 {
        return Err(ThumbError::Invalid("thumbnail max dimensions must be non-zero"));
    }
    let mut br = BufReader::with_capacity(64 * 1024, r);
    let mut sig = [0u8; 8];
    let n = read_exact_or_eof(&mut br, &mut sig)?;
    if n >= 8 && sig == png::SIGNATURE {
        png_thumbnail(br, max_w, max_h)
    } else if n >= 3 && sig[0..3] == [0xFF, 0xD8, 0xFF] {
        jpeg::thumbnail_stream(PrefixReader::new(&sig[2..n], br), max_w, max_h)
    } else {
        Err(ThumbError::Unsupported("unsupported image format"))
    }
}

/// Fast header-only dimension probe for PNG, JPEG (including progressive SOF2 + EXIF orientation), WebP (VP8/VP8L/VP8X), and GIF.
pub fn probe_dimensions<R: Read>(mut r: R) -> Option<(u32, u32)> {
    let mut head = [0u8; 30];
    let mut n = 0usize;
    while n < head.len() {
        match r.read(&mut head[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    // PNG: 8-byte signature + 4-byte len (13) + "IHDR" + 4-byte w + 4-byte h
    if n >= 24 && head[..8] == png::SIGNATURE && &head[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([head[16], head[17], head[18], head[19]]);
        let h = u32::from_be_bytes([head[20], head[21], head[22], head[23]]);
        return (w > 0 && h > 0 && w <= 0x7fff_ffff && h <= 0x7fff_ffff).then_some((w, h));
    }
    // GIF: "GIF87a" / "GIF89a" + le16 w + le16 h
    if n >= 10 && (&head[..6] == b"GIF87a" || &head[..6] == b"GIF89a") {
        let w = u32::from(u16::from_le_bytes([head[6], head[7]]));
        let h = u32::from(u16::from_le_bytes([head[8], head[9]]));
        return (w > 0 && h > 0).then_some((w, h));
    }
    // WebP: "RIFF" <size> "WEBP" <VP8X|VP8 |VP8L>
    if n >= 25 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        return probe_webp(&head[..n]);
    }
    // JPEG: FF D8 FF ... scan markers up to any SOF (including progressive SOF2)
    if n >= 3 && head[..3] == [0xFF, 0xD8, 0xFF] {
        return probe_jpeg(&head[2..n], r);
    }
    None
}

fn probe_webp(head: &[u8]) -> Option<(u32, u32)> {
    let chunk_size = u32::from_le_bytes([head[16], head[17], head[18], head[19]]);
    match &head[12..16] {
        b"VP8X" if head.len() >= 30 && chunk_size >= 10 => {
            let w = 1 + (u32::from(head[24]) | (u32::from(head[25]) << 8) | (u32::from(head[26]) << 16));
            let h = 1 + (u32::from(head[27]) | (u32::from(head[28]) << 8) | (u32::from(head[29]) << 16));
            (w > 0 && h > 0).then_some((w, h))
        }
        b"VP8 " if head.len() >= 30 && chunk_size >= 10 => {
            if (head[20] & 1) != 0 || head[23..26] != [0x9D, 0x01, 0x2A] {
                return None;
            }
            let w = u32::from(u16::from_le_bytes([head[26], head[27]]) & 0x3FFF);
            let h = u32::from(u16::from_le_bytes([head[28], head[29]]) & 0x3FFF);
            (w > 0 && h > 0).then_some((w, h))
        }
        b"VP8L" if head.len() >= 25 && chunk_size >= 5 && head[20] == 0x2F => {
            let bits = u32::from_le_bytes([head[21], head[22], head[23], head[24]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            Some((w, h))
        }
        _ => None,
    }
}

fn probe_jpeg<R: Read>(prefix: &[u8], inner: R) -> Option<(u32, u32)> {
    let mut r = BufReader::with_capacity(8192, std::io::Cursor::new(prefix).chain(inner));
    let mut scanned = 0usize;
    let mut turn = 1u16;
    let read_byte = |r: &mut BufReader<_>, scanned: &mut usize| -> Option<u8> {
        if *scanned >= MAX_PROBE_SCAN {
            return None;
        }
        let mut b = [0u8; 1];
        loop {
            match r.read(&mut b) {
                Ok(0) => return None,
                Ok(_) => {
                    *scanned += 1;
                    return Some(b[0]);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
    };
    let read_n = |r: &mut BufReader<_>, dst: &mut [u8], scanned: &mut usize| -> Option<()> {
        if scanned.saturating_add(dst.len()) > MAX_PROBE_SCAN {
            return None;
        }
        let mut got = 0;
        while got < dst.len() {
            match r.read(&mut dst[got..]) {
                Ok(0) => return None,
                Ok(k) => {
                    got += k;
                    *scanned += k;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
        Some(())
    };
    loop {
        if read_byte(&mut r, &mut scanned)? != 0xFF {
            return None;
        }
        let mut m = read_byte(&mut r, &mut scanned)?;
        while m == 0xFF {
            m = read_byte(&mut r, &mut scanned)?;
        }
        if m == 0 || m == 0xD9 || m == 0xDA {
            return None;
        }
        if m == 0x01 || (0xD0..=0xD8).contains(&m) {
            continue;
        }
        let mut len_b = [0u8; 2];
        read_n(&mut r, &mut len_b, &mut scanned)?;
        let len = usize::from(u16::from_be_bytes(len_b));
        if len < 2 {
            return None;
        }
        let body_len = len - 2;
        // Any SOF marker: C0..=C3, C5..=C7, C9..=CB, CD..=CF
        if matches!(m, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
            if body_len < 5 {
                return None;
            }
            let mut sof = [0u8; 5];
            read_n(&mut r, &mut sof, &mut scanned)?;
            let h = u32::from(u16::from_be_bytes([sof[1], sof[2]]));
            let w = u32::from(u16::from_be_bytes([sof[3], sof[4]]));
            if w == 0 || h == 0 {
                return None;
            }
            return Some(if (5..=8).contains(&turn) { (h, w) } else { (w, h) });
        }
        if m == 0xE1 && turn == 1 && body_len <= 65_533 {
            let mut body = vec![0u8; body_len];
            read_n(&mut r, &mut body, &mut scanned)?;
            if let Some(o) = exif_orientation(&body) {
                turn = o;
            }
        } else {
            let mut rem = body_len;
            let mut skip = [0u8; 4096];
            while rem > 0 {
                let take = rem.min(skip.len());
                read_n(&mut r, &mut skip[..take], &mut scanned)?;
                rem -= take;
            }
        }
    }
}

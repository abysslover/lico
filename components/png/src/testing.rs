//! The two readers the proofs judge the writer by. Nothing here uses the writer's own tables or check functions: reader 1 is written again from the
//! formats (inflate for stored and fixed blocks, the five unfilters, a bitwise CRC-32, a plain Adler-32); reader 2 is two programs outside this
//! crate: `gzip` behind a second chunk parser (`check_with_gzip`: every CRC, the inflate, the end of the stream), and ImageMagick (`identify` for
//! the size, `convert FILE rgb:-` for the pixels). A missing outside program fails the test, it never skips.

use crate::*;
use std::path::PathBuf;
use std::process::Command;

// ---- reader 1: the test's own decoder --------------------------------------------------------------------------------------

const CRC_TABLE: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut b = 0;
        while b < 8 {
            c = if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
            b += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
};

pub fn slow_crc(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = CRC_TABLE[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

pub fn slow_adler(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

struct Rd<'a> {
    d: &'a [u8],
    pos: usize,
    bit: usize,
}

impl Rd<'_> {
    fn bit(&mut self) -> Result<u32, String> {
        let byte = *self.d.get(self.pos).ok_or("the stream ends inside a block")?;
        let b = (byte >> self.bit) & 1;
        self.bit += 1;
        if self.bit == 8 {
            self.bit = 0;
            self.pos += 1;
        }
        Ok(b as u32)
    }
    /// `n` bits, the lowest first.
    fn low(&mut self, n: u32) -> Result<u32, String> {
        let mut v = 0;
        for i in 0..n {
            v |= self.bit()? << i;
        }
        Ok(v)
    }
    /// `n` bits of a Huffman code, the highest first.
    fn high(&mut self, n: u32) -> Result<u32, String> {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | self.bit()?;
        }
        Ok(v)
    }
    fn align(&mut self) {
        if self.bit > 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }
}

/// Inflate for stored and fixed blocks; gives the bytes and how many input bytes the stream took. A dynamic block is an `Err`.
pub fn inflate(d: &[u8]) -> Result<(Vec<u8>, usize), String> {
    // The bases and extra bits of the length and distance codes, worked out from the rule of RFC 1951 (not copied from the writer).
    let mut lens = Vec::new();
    let mut base = 3usize;
    for code in 0..28u32 {
        let extra = if code < 8 { 0 } else { (code - 4) / 4 };
        lens.push((base, extra));
        base += 1 << extra;
    }
    lens.push((258, 0));
    let mut dists = Vec::new();
    let mut base = 1usize;
    for code in 0..30u32 {
        let extra = if code < 4 { 0 } else { (code - 2) / 2 };
        dists.push((base, extra));
        base += 1 << extra;
    }
    let mut rd = Rd { d, pos: 0, bit: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = rd.bit()?;
        match rd.low(2)? {
            0 => {
                rd.align();
                let len = rd.low(16)?;
                let nlen = rd.low(16)?;
                if len != (!nlen & 0xFFFF) {
                    return Err("stored block: NLEN is not the complement of LEN".into());
                }
                let piece = d.get(rd.pos..rd.pos + len as usize).ok_or("stored block runs past the stream")?;
                out.extend_from_slice(piece);
                rd.pos += len as usize;
            }
            1 => loop {
                let mut v = rd.high(7)?;
                let sym = if v <= 0b001_0111 {
                    256 + v
                } else {
                    v = (v << 1) | rd.bit()?;
                    if (0x30..=0xBF).contains(&v) {
                        v - 0x30
                    } else if (0xC0..=0xC7).contains(&v) {
                        280 + v - 0xC0
                    } else {
                        v = (v << 1) | rd.bit()?;
                        if !(0x190..=0x1FF).contains(&v) {
                            return Err("bad literal code".into());
                        }
                        144 + v - 0x190
                    }
                };
                match sym {
                    0..=255 => out.push(sym as u8),
                    256 => break,
                    257..=285 => {
                        let (lb, le) = lens[sym as usize - 257];
                        let len = lb + rd.low(le)? as usize;
                        let dc = rd.high(5)? as usize;
                        let &(db, de) = dists.get(dc).ok_or("distance code 30 or 31")?;
                        let dist = db + rd.low(de)? as usize;
                        if dist > out.len() {
                            return Err(format!("distance {dist} reaches before the start ({} bytes so far)", out.len()));
                        }
                        for _ in 0..len {
                            out.push(out[out.len() - dist]);
                        }
                    }
                    _ => return Err("literal/length symbol 286 or 287".into()),
                }
            },
            t => return Err(format!("block type {t} (dynamic codes are not written by the writer)")),
        }
        if last == 1 {
            break;
        }
    }
    rd.align();
    Ok((out, rd.pos))
}

pub fn unzlib(z: &[u8]) -> Result<Vec<u8>, String> {
    if z.len() < 6 || z[0] & 0x0F != 8 || z[0] >> 4 > 7 || (z[0] as u32 * 256 + z[1] as u32) % 31 != 0 || z[1] & 0x20 != 0 {
        return Err("bad zlib header".into());
    }
    let (out, used) = inflate(&z[2..])?;
    let tail = &z[2 + used..];
    if tail.len() != 4 {
        return Err(format!("{} bytes after the last block, expected the 4 of the Adler-32", tail.len()));
    }
    if u32::from_be_bytes(tail.try_into().unwrap()) != slow_adler(&out) {
        return Err("Adler-32 differs".into());
    }
    Ok(out)
}

pub fn paeth_spec(a: u8, b: u8, c: u8) -> u8 {
    let (a, b, c) = (a as i32, b as i32, c as i32);
    let p = a + b - c;
    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
    (if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }) as u8
}

pub struct Decoded {
    pub w: u32,
    pub h: u32,
    pub pix: Vec<u8>,
    /// How often each filter type was used.
    pub filters: [usize; 5],
    pub idat_chunks: usize,
    pub biggest_idat: usize,
}

pub fn read_png(d: &[u8]) -> Result<Decoded, String> {
    if d.get(..8) != Some(&[0x89, b'P', b'N', b'G', 13, 10, 26, 10][..]) {
        return Err("signature".into());
    }
    let mut pos = 8;
    let (mut kinds, mut idat, mut sizes) = (Vec::<[u8; 4]>::new(), Vec::new(), Vec::new());
    let mut ihdr = Vec::new();
    while pos < d.len() {
        let head = d.get(pos..pos + 8).ok_or("a chunk header is cut off")?;
        let n = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = head[4..8].try_into().unwrap();
        let body = d.get(pos + 8..pos + 8 + n).ok_or("a chunk is cut off")?;
        let crc = d.get(pos + 8 + n..pos + 12 + n).ok_or("a chunk's CRC is cut off")?;
        if u32::from_be_bytes(crc.try_into().unwrap()) != slow_crc(&d[pos + 4..pos + 8 + n]) {
            return Err(format!("CRC of {}", String::from_utf8_lossy(&kind)));
        }
        match &kind {
            b"IHDR" => ihdr = body.to_vec(),
            b"IDAT" => {
                if kinds.last() != Some(b"IHDR") && kinds.last() != Some(b"IDAT") {
                    return Err("IDAT chunks are not in a row".into());
                }
                idat.extend_from_slice(body);
                sizes.push(n);
            }
            b"IEND" if n != 0 => return Err("IEND has data".into()),
            _ => {}
        }
        kinds.push(kind);
        pos += 12 + n;
    }
    if kinds.first() != Some(b"IHDR") || kinds.last() != Some(b"IEND") || kinds.iter().filter(|k| *k == b"IEND").count() != 1 {
        return Err("chunk order".into());
    }
    if ihdr.len() != 13 || ihdr[8..] != [8, 2, 0, 0, 0] {
        return Err("IHDR is not 8-bit RGB without interlace".into());
    }
    let (w, h) = (u32::from_be_bytes(ihdr[..4].try_into().unwrap()), u32::from_be_bytes(ihdr[4..8].try_into().unwrap()));
    let raw = unzlib(&idat)?;
    let rl = w as usize * 3;
    if raw.len() != h as usize * (rl + 1) {
        return Err(format!("{} bytes of image data, expected {}", raw.len(), h as usize * (rl + 1)));
    }
    let mut pix = vec![0u8; h as usize * rl];
    let mut filters = [0usize; 5];
    for y in 0..h as usize {
        let row_in = &raw[y * (rl + 1)..(y + 1) * (rl + 1)];
        let ft = row_in[0] as usize;
        *filters.get_mut(ft).ok_or("filter type over 4")? += 1;
        let data = &row_in[1..];
        let (prev, cur) = if y > 0 {
            let (before, rest) = pix.split_at_mut(y * rl);
            (&before[(y - 1) * rl..], &mut rest[..rl])
        } else {
            (&[][..], &mut pix[..rl])
        };
        match ft {
            0 => cur.copy_from_slice(data),
            1 => {
                for i in 0..rl {
                    let a = if i >= 3 { cur[i - 3] } else { 0 };
                    cur[i] = data[i].wrapping_add(a);
                }
            }
            2 => {
                for i in 0..rl {
                    let b = if y > 0 { prev[i] } else { 0 };
                    cur[i] = data[i].wrapping_add(b);
                }
            }
            3 => {
                for i in 0..rl {
                    let a = if i >= 3 { cur[i - 3] } else { 0 };
                    let b = if y > 0 { prev[i] } else { 0 };
                    cur[i] = data[i].wrapping_add(((a as u16 + b as u16) / 2) as u8);
                }
            }
            _ => {
                for i in 0..rl {
                    let a = if i >= 3 { cur[i - 3] } else { 0 };
                    let b = if y > 0 { prev[i] } else { 0 };
                    let c = if y > 0 && i >= 3 { prev[i - 3] } else { 0 };
                    cur[i] = data[i].wrapping_add(paeth_spec(a, b, c));
                }
            }
        }
    }
    Ok(Decoded { w, h, pix, filters, idat_chunks: sizes.len(), biggest_idat: sizes.iter().copied().max().unwrap_or(0) })
}

// ---- reader 2: programs outside this crate ---------------------------------------------------------------------------------

/// The CRC-32 of a chunk and the deflate of the image are judged by `gzip`: a member of a gzip file ends with the same CRC-32, and holds the same deflate.
/// A chunk is put in as it is (one stored block); `gzip` refuses the member when the CRC of the chunk is not the one of its type and data.
fn chunk_as_member(kind_and_body: &[u8], crc: &[u8], out: &mut Vec<u8>) -> Result<(), String> {
    let len = u16::try_from(kind_and_body.len()).map_err(|_| "a chunk of 64 KB or more")?;
    out.extend_from_slice(&[GZIP_HEAD, &[1], &len.to_le_bytes(), &(!len).to_le_bytes(), kind_and_body].concat());
    out.extend(crc.iter().rev());
    out.extend_from_slice(&u32::from(len).to_le_bytes());
    Ok(())
}

const GZIP_HEAD: &[u8] = &[0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 3];

/// What `gzip` makes of `file`: whether it was content with it, and the bytes it gave out until then.
fn gzip(file: &[u8]) -> (bool, Vec<u8>) {
    let dir = Scratch::new("gzip");
    let at = dir.0.join("t.gz");
    std::fs::write(&at, file).unwrap();
    let done = run(Command::new("gzip").arg("-dc").arg(&at), "gzip");
    (done.status.success(), done.stdout)
}

/// A second chunk parser, with `gzip` for the sums and the inflate: every CRC, the order of the chunks, IHDR, the size of every IDAT, the end of the
/// zlib stream, its Adler-32 (over the bytes `gzip` gave) and the length of the data. An `Err` says what is wrong first.
pub fn check_with_gzip(data: &[u8], w: u32, h: u32, biggest: usize) -> Result<(), String> {
    let wrong = |why: &str| Err(why.to_string());
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return wrong("signature");
    }
    let ihdr = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    let (mut rest, mut kinds, mut idat, mut members, mut ends_empty) = (&data[8..], Vec::<&[u8]>::new(), Vec::new(), Vec::new(), false);
    while !rest.is_empty() {
        if rest.len() < 8 {
            return wrong("header cut off");
        }
        let n = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        if rest.len() < 12 + n {
            return wrong("chunk cut off");
        }
        let (kind, body) = rest[4..8 + n].split_at(4);
        chunk_as_member(&rest[4..8 + n], &rest[8 + n..12 + n], &mut members)?;
        if kind == b"IHDR" && body != ihdr {
            return wrong("IHDR");
        }
        if kind == b"IDAT" {
            if n > biggest || n == 0 || ![Some(&&b"IHDR"[..]), Some(&&b"IDAT"[..])].contains(&kinds.last()) {
                return wrong("IDAT size or place");
            }
            idat.extend_from_slice(body);
        }
        kinds.push(kind);
        ends_empty = n == 0;
        rest = &rest[12 + n..];
    }
    if kinds.first() != Some(&&b"IHDR"[..]) || kinds.last() != Some(&&b"IEND"[..]) || kinds.iter().filter(|k| **k == b"IEND").count() != 1 || !ends_empty {
        return wrong("chunk order");
    }
    if !gzip(&members).0 {
        return wrong("crc of a chunk");
    }
    if idat.len() < 6 || idat[0] & 0x0F != 8 || idat[0] >> 4 > 7 || u16::from_be_bytes([idat[0], idat[1]]) % 31 != 0 || idat[1] & 0x20 != 0 {
        return wrong("zlib header");
    }
    // The first time only to have the bytes: the sum and the length at the end of the member are not known yet, so `gzip` complains of them.
    let (deflate, adler) = idat[2..].split_at(idat.len() - 6);
    let (_, raw) = gzip(&[GZIP_HEAD, deflate, &[0; 8]].concat());
    if raw.len() != h as usize * (1 + 3 * w as usize) {
        return wrong("size of the image data");
    }
    // With the right ones it is content only when the stream ends exactly where the data ends.
    if !gzip(&[GZIP_HEAD, deflate, &slow_crc(&raw).to_le_bytes(), &(raw.len() as u32).to_le_bytes()].concat()).0 {
        return wrong("zlib stream");
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), x| ((a + u32::from(*x)) % 65521, (b + a + u32::from(*x)) % 65521));
    if adler != (b << 16 | a).to_be_bytes() {
        return wrong("Adler-32");
    }
    Ok(())
}

/// A folder under the temporary directory that goes with one test and is removed when it is dropped (the component's own, so that the
/// proofs need nothing outside this module).
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("lico-png-{tag}-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn run(cmd: &mut Command, what: &str) -> std::process::Output {
    cmd.output().unwrap_or_else(|e| panic!("{what} must be installed for these tests (they never skip): {e}"))
}

/// What the two outside programs say about `png`: `check_with_gzip` passes, `identify` gives the size, `convert` gives the pixels.
pub fn outside(png: &[u8], w: u32, h: u32) -> (bool, String, Vec<u8>, String) {
    let dir = Scratch::new("png");
    let file = dir.0.join("t.png");
    std::fs::write(&file, png).unwrap();
    let checked = check_with_gzip(png, w, h, IDAT_MAX);
    let id = run(Command::new("identify").arg("-format").arg("%w %h").arg(&file), "identify (ImageMagick)");
    let cv = run(Command::new("convert").arg(&file).arg("rgb:-"), "convert (ImageMagick)");
    let pixels = if cv.status.success() { cv.stdout } else { Vec::new() };
    let said = format!("gzip: {checked:?} | identify: {}", String::from_utf8_lossy(&id.stdout));
    (checked.is_ok(), String::from_utf8_lossy(&id.stdout).into_owned(), pixels, said)
}

/// Both readers on `png`, which was made from `pix`: the pixels must come back exactly. Returns the first reader's result for the callers' counts.
pub fn both_readers(png: &[u8], w: u32, h: u32, pix: &[u8], name: &str) -> Decoded {
    let dec = read_png(png).unwrap_or_else(|e| panic!("{name}: the test decoder refuses: {e}"));
    assert_eq!((dec.w, dec.h), (w, h), "{name}");
    assert!(dec.pix == pix, "{name}: the test decoder's pixels differ from the input");
    assert!(dec.biggest_idat <= IDAT_MAX, "{name}: an IDAT chunk of {} bytes", dec.biggest_idat);
    let (gzip_ok, size, pixels, said) = outside(png, w, h);
    assert!(gzip_ok, "{name}: the checker with gzip refuses: {said}");
    assert_eq!(size, format!("{w} {h}"), "{name}: identify");
    assert!(pixels.len() == pix.len() && pixels == pix, "{name}: ImageMagick's pixels differ from the input ({said})");
    dec
}

// ---- inputs for the proofs (and for the tests of whoever uses the writer) -------------------------------------------------------

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn byte(&mut self) -> u8 {
        (self.next() >> 32) as u8
    }
    /// A byte below 144: the fixed code writes it in 8 bits, so a block of these is never larger than a stored one.
    pub fn small(&mut self) -> u8 {
        ((self.next() >> 32) % 144) as u8
    }
}

pub fn noise(w: usize, h: usize, seed: u64) -> Vec<u8> {
    let mut r = Rng(seed | 1);
    (0..w * h * 3).map(|_| r.byte()).collect()
}

pub fn colour(w: usize, h: usize, rgb: [u8; 3]) -> Vec<u8> {
    (0..w * h).flat_map(|_| rgb).collect()
}

pub fn gradient(w: usize, h: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            v.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, ((x + y) & 255) as u8]);
        }
    }
    v
}

/// Black blocks of 6 x 10 pixels on white, in bands of 16 rows with a gap between them, the way a screen of text looks.
pub fn text_like(w: usize, h: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let (band, ly) = (y / 16, y % 16);
        for x in 0..w {
            let (cell, lx) = (x / 8, x % 8);
            let ink = (3..13).contains(&ly) && lx < 6 && (cell * 7 + band * 13 + cell * band) % 5 < 3;
            v.extend_from_slice(if ink { &[0, 0, 0] } else { &[255, 255, 255] });
        }
    }
    v
}

pub fn encode(pix: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut e = PngEncoder::new(Vec::new(), w, h).unwrap();
    for row in pix.chunks(w as usize * 3) {
        e.push_row(row).unwrap();
    }
    e.finish().unwrap()
}

/// The bytes ImageMagick's PNG writer makes of the same pixels (the writer `import` uses, its defaults).
pub fn imagemagick_size(pix: &[u8], w: usize, h: usize) -> usize {
    let dir = Scratch::new("pngratio");
    let (raw, out) = (dir.0.join("in.rgb"), dir.0.join("out.png"));
    std::fs::write(&raw, pix).unwrap();
    let r = run(Command::new("convert").args(["-size", &format!("{w}x{h}"), "-depth", "8"]).arg(format!("rgb:{}", raw.display())).arg(&out), "convert (ImageMagick)");
    assert!(r.status.success(), "convert: {}", String::from_utf8_lossy(&r.stderr));
    std::fs::metadata(&out).unwrap().len() as usize
}

//! Streaming RFC 1950/1951 zlib+DEFLATE decompressor over `Read` with a 32 KiB sliding ring window and incremental Adler-32.
//! Zero full-output allocation; bounded by both `expected` and `max_out`. Std only, no `unsafe`.

use crate::inflate::{CLEN_ORDER, DIST_BASE, DIST_EXTRA, LENGTH_BASE, LENGTH_EXTRA};
use crate::Error;
use std::io::{self, Read};

const WINDOW: usize = 32_768;
const WINDOW_MASK: usize = WINDOW - 1;
const FAST_BITS: u32 = 9;
const FAST_SIZE: usize = 1 << FAST_BITS;
const FAST_MASK: u64 = (FAST_SIZE as u64) - 1;

fn bad(why: &'static str) -> Error {
    Error::Inflate(why)
}

struct Adler {
    a: u32,
    b: u32,
    n: usize,
}

impl Adler {
    fn new() -> Self {
        Self { a: 1, b: 0, n: 0 }
    }

    #[inline]
    fn push_byte(&mut self, byte: u8) {
        self.a += byte as u32;
        self.b += self.a;
        self.n += 1;
        if self.n >= 5552 {
            self.a %= 65521;
            self.b %= 65521;
            self.n = 0;
        }
    }

    fn push_slice(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let take = (5552 - self.n).min(bytes.len());
            for &x in &bytes[..take] {
                self.a += x as u32;
                self.b += self.a;
            }
            self.n += take;
            if self.n >= 5552 {
                self.a %= 65521;
                self.b %= 65521;
                self.n = 0;
            }
            bytes = &bytes[take..];
        }
    }

    fn finish(&self) -> u32 {
        ((self.b % 65521) << 16) | (self.a % 65521)
    }
}

struct BitReader<R: Read> {
    inner: R,
    in_buf: [u8; 8192],
    in_pos: usize,
    in_len: usize,
    bits: u64,
    nbits: u32,
    eof: bool,
}

impl<R: Read> BitReader<R> {
    fn new(inner: R) -> Self {
        Self { inner, in_buf: [0; 8192], in_pos: 0, in_len: 0, bits: 0, nbits: 0, eof: false }
    }

    fn refill_buf(&mut self) -> Result<bool, Error> {
        if self.eof {
            return Ok(false);
        }
        loop {
            match self.inner.read(&mut self.in_buf) {
                Ok(0) => {
                    self.eof = true;
                    return Ok(false);
                }
                Ok(n) => {
                    self.in_pos = 0;
                    self.in_len = n;
                    return Ok(true);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(bad("the stream could not be read")),
            }
        }
    }

    #[inline]
    fn fill(&mut self) -> Result<(), Error> {
        while self.nbits <= 56 {
            if self.in_pos >= self.in_len && !self.refill_buf()? {
                break;
            }
            let b = self.in_buf[self.in_pos];
            self.in_pos += 1;
            self.bits |= (b as u64) << self.nbits;
            self.nbits += 8;
        }
        Ok(())
    }

    #[inline]
    fn drop_bits(&mut self, n: u32) {
        self.bits >>= n;
        self.nbits -= n;
    }

    #[inline]
    fn take(&mut self, need: u32) -> Result<u32, Error> {
        if self.nbits < need {
            self.fill()?;
            if self.nbits < need {
                return Err(bad("the stream ends early"));
            }
        }
        let v = (self.bits & ((1u64 << need) - 1)) as u32;
        self.drop_bits(need);
        Ok(v)
    }

    /// Discards the remaining 0..7 bits to align on the next byte boundary without dropping already-buffered whole bytes.
    fn align_byte(&mut self) {
        let skip = self.nbits & 7;
        if skip > 0 {
            self.drop_bits(skip);
        }
    }

    /// Reads `dst.len()` byte-aligned bytes, draining any whole bytes already sitting in `self.bits` and `self.in_buf` first.
    fn read_aligned_bytes(&mut self, mut dst: &mut [u8]) -> Result<(), Error> {
        debug_assert_eq!(self.nbits & 7, 0);
        while !dst.is_empty() && self.nbits >= 8 {
            dst[0] = (self.bits & 0xFF) as u8;
            self.drop_bits(8);
            dst = &mut dst[1..];
        }
        if !dst.is_empty() && self.in_pos < self.in_len {
            let take = dst.len().min(self.in_len - self.in_pos);
            dst[..take].copy_from_slice(&self.in_buf[self.in_pos..self.in_pos + take]);
            self.in_pos += take;
            dst = &mut dst[take..];
        }
        while !dst.is_empty() {
            match self.inner.read(dst) {
                Ok(0) => {
                    self.eof = true;
                    return Err(bad("the stream ends early"));
                }
                Ok(n) => dst = &mut dst[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(bad("the stream could not be read")),
            }
        }
        Ok(())
    }

    fn has_trailing_bytes(&mut self) -> Result<bool, Error> {
        if self.nbits >= 8 || self.in_pos < self.in_len {
            return Ok(true);
        }
        if self.eof {
            return Ok(false);
        }
        self.refill_buf()
    }
}

fn reverse_bits(mut code: u32, len: usize) -> usize {
    let mut rev = 0usize;
    for _ in 0..len {
        rev = (rev << 1) | (code & 1) as usize;
        code >>= 1;
    }
    rev
}

struct StreamHuff {
    /// 9-bit LSB-first lookup: `(len << 12) | sym`, or 0 when length > 9 or invalid.
    lookup: [u16; FAST_SIZE],
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl StreamHuff {
    fn new(lengths: &[u8], fixed_code: bool) -> Result<Self, Error> {
        let mut count = [0u16; 16];
        for &l in lengths {
            if l as usize >= 16 {
                return Err(bad("a code length over 15"));
            }
            count[l as usize] += 1;
        }
        let used = lengths.len() as u32 - count[0] as u32;
        let mut left: i32 = 1;
        for len in 1..16 {
            left <<= 1;
            left -= count[len] as i32;
            if left < 0 {
                return Err(bad("an over-subscribed code"));
            }
        }
        if left > 0 && !fixed_code && used > 1 {
            return Err(bad("an incomplete code"));
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + count[len];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = sym as u16;
                offs[l as usize] += 1;
            }
        }
        let mut lookup = [0u16; FAST_SIZE];
        let mut code: u32 = 0;
        let mut idx: usize = 0;
        for len in 1..=FAST_BITS as usize {
            let n = count[len] as usize;
            for _ in 0..n {
                let sym = symbol[idx];
                let entry = ((len as u16) << 12) | sym;
                let rev = reverse_bits(code, len);
                let step = 1usize << len;
                let mut slot = rev;
                while slot < FAST_SIZE {
                    lookup[slot] = entry;
                    slot += step;
                }
                code += 1;
                idx += 1;
            }
            code <<= 1;
        }
        Ok(Self { lookup, count, symbol })
    }

    #[inline]
    fn decode<R: Read>(&self, br: &mut BitReader<R>) -> Result<u16, Error> {
        if br.nbits < 15 {
            br.fill()?;
        }
        let entry = self.lookup[(br.bits & FAST_MASK) as usize];
        if entry != 0 {
            let len = (entry >> 12) as u32;
            if br.nbits < len {
                return Err(bad("the stream ends early"));
            }
            br.drop_bits(len);
            return Ok(entry & 0x0FFF);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= br.take(1)? as i32;
            let count = self.count[len] as i32;
            if code - count < first {
                return self.symbol.get((index + (code - first)) as usize).copied().ok_or_else(|| bad("a code that is not in the table"));
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(bad("a code that is not in the table"))
    }
}

fn fixed_tables() -> Result<(StreamHuff, StreamHuff), Error> {
    let mut l = [0u8; 288];
    for (i, x) in l.iter_mut().enumerate() {
        *x = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    Ok((StreamHuff::new(&l, true)?, StreamHuff::new(&[5u8; 30], true)?))
}

fn dynamic_tables<R: Read>(br: &mut BitReader<R>) -> Result<(StreamHuff, StreamHuff), Error> {
    let hlit = br.take(5)? as usize + 257;
    let hdist = br.take(5)? as usize + 1;
    let hclen = br.take(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err(bad("too many length or distance codes"));
    }
    let mut cl = [0u8; 19];
    for &i in CLEN_ORDER.iter().take(hclen) {
        cl[i] = br.take(3)? as u8;
    }
    let clen = StreamHuff::new(&cl, false)?;
    let mut lengths = [0u8; 286 + 30];
    let mut n = 0;
    while n < hlit + hdist {
        let sym = clen.decode(br)?;
        if sym < 16 {
            lengths[n] = sym as u8;
            n += 1;
        } else {
            let (value, repeat) = match sym {
                16 => {
                    if n == 0 {
                        return Err(bad("a repeat with nothing before it"));
                    }
                    (lengths[n - 1], 3 + br.take(2)? as usize)
                }
                17 => (0, 3 + br.take(3)? as usize),
                _ => (0, 11 + br.take(7)? as usize),
            };
            if n + repeat > hlit + hdist {
                return Err(bad("a repeat past the end of the lengths"));
            }
            for _ in 0..repeat {
                lengths[n] = value;
                n += 1;
            }
        }
    }
    if lengths[256] == 0 {
        return Err(bad("no end-of-block code"));
    }
    Ok((StreamHuff::new(&lengths[..hlit], false)?, StreamHuff::new(&lengths[hlit..hlit + hdist], false)?))
}

enum Block {
    NeedHeader,
    Stored { rem: usize },
    Huff { lit: StreamHuff, dist: StreamHuff, copy_dist: usize, copy_rem: usize },
    Done,
}

/// Pull-based streaming zlib/DEFLATE decoder using a 32 KiB sliding ring window and incremental Adler-32.
pub(crate) struct ZlibStream<R: Read> {
    br: BitReader<R>,
    win: Vec<u8>,
    win_pos: usize,
    total_out: u64,
    expected: u64,
    last_block: bool,
    block: Block,
    adler: Adler,
}

impl<R: Read> ZlibStream<R> {
    pub(crate) fn new(reader: R, expected: u64, max_out: u64) -> Result<Self, Error> {
        if expected > max_out {
            return Err(Error::TooBig);
        }
        let mut br = BitReader::new(reader);
        let mut hdr = [0u8; 2];
        br.read_aligned_bytes(&mut hdr).map_err(|_| bad("the stream ends at once"))?;
        let (cmf, flg) = (hdr[0] as u32, hdr[1] as u32);
        if cmf & 0x0f != 8 || cmf >> 4 > 7 || (cmf * 256 + flg) % 31 != 0 || flg & 0x20 != 0 {
            return Err(bad("not a zlib header of the deflate method without a dictionary"));
        }
        Ok(Self {
            br,
            win: vec![0u8; WINDOW],
            win_pos: 0,
            total_out: 0,
            expected,
            last_block: false,
            block: Block::NeedHeader,
            adler: Adler::new(),
        })
    }

    pub(crate) fn into_inner(self) -> R {
        self.br.inner
    }

    fn start_block(&mut self) -> Result<(), Error> {
        if self.last_block {
            self.block = Block::Done;
            return Ok(());
        }
        self.last_block = self.br.take(1)? == 1;
        match self.br.take(2)? {
            0 => {
                self.br.align_byte();
                let mut head = [0u8; 4];
                self.br.read_aligned_bytes(&mut head)?;
                let (len, nlen) = (u16::from_le_bytes([head[0], head[1]]), u16::from_le_bytes([head[2], head[3]]));
                if len != !nlen {
                    return Err(bad("a stored block whose length does not match its complement"));
                }
                self.block = Block::Stored { rem: len as usize };
            }
            1 => {
                let (lit, dist) = fixed_tables()?;
                self.block = Block::Huff { lit, dist, copy_dist: 0, copy_rem: 0 };
            }
            2 => {
                let (lit, dist) = dynamic_tables(&mut self.br)?;
                self.block = Block::Huff { lit, dist, copy_dist: 0, copy_rem: 0 };
            }
            _ => return Err(bad("a block of the reserved type")),
        }
        Ok(())
    }

    #[inline]
    fn copy_from_ring(&mut self, dist: usize, mut count: usize, dst: &mut [u8], written: &mut usize) {
        let mut src_pos = (self.win_pos + WINDOW - dist) & WINDOW_MASK;
        while count > 0 {
            let b = self.win[src_pos];
            src_pos = (src_pos + 1) & WINDOW_MASK;
            self.win[self.win_pos] = b;
            self.win_pos = (self.win_pos + 1) & WINDOW_MASK;
            dst[*written] = b;
            *written += 1;
            self.adler.push_byte(b);
            count -= 1;
        }
    }

    /// Fills `dst` completely from the inflated zlib stream.
    pub(crate) fn read_exact_out(&mut self, dst: &mut [u8]) -> Result<(), Error> {
        let mut written = 0usize;
        while written < dst.len() {
            match &mut self.block {
                Block::NeedHeader => self.start_block()?,
                Block::Done => return Err(bad("less data than the header says")),
                Block::Stored { rem } => {
                    if *rem == 0 {
                        self.block = if self.last_block { Block::Done } else { Block::NeedHeader };
                        continue;
                    }
                    let take = (*rem).min(dst.len() - written);
                    if self.total_out + take as u64 > self.expected {
                        return Err(bad("more data than the header says"));
                    }
                    self.br.read_aligned_bytes(&mut dst[written..written + take])?;
                    *rem -= take;
                    self.total_out += take as u64;
                    let slice = &dst[written..written + take];
                    self.adler.push_slice(slice);
                    // inline ring update without borrowing self.block
                    let mut src = slice;
                    while !src.is_empty() {
                        let space = WINDOW - self.win_pos;
                        let n = src.len().min(space);
                        self.win[self.win_pos..self.win_pos + n].copy_from_slice(&src[..n]);
                        self.win_pos = (self.win_pos + n) & WINDOW_MASK;
                        src = &src[n..];
                    }
                    written += take;
                }
                Block::Huff { .. } => {
                    let mut block = std::mem::replace(&mut self.block, Block::NeedHeader);
                    let res = self.pump_huff(&mut block, dst, &mut written);
                    if res.is_ok() {
                        self.block = block;
                    }
                    res?;
                }
            }
        }
        Ok(())
    }

    fn pump_huff(&mut self, block: &mut Block, dst: &mut [u8], written: &mut usize) -> Result<(), Error> {
        let Block::Huff { lit, dist, copy_dist, copy_rem } = block else { return Ok(()) };
        if *copy_rem > 0 {
            let take = (*copy_rem).min(dst.len() - *written);
            if self.total_out + take as u64 > self.expected {
                return Err(bad("more data than the header says"));
            }
            let d = *copy_dist;
            *copy_rem -= take;
            self.total_out += take as u64;
            self.copy_from_ring(d, take, dst, written);
        }
        while *written < dst.len() {
            let sym = lit.decode(&mut self.br)? as usize;
            if sym < 256 {
                if self.total_out >= self.expected {
                    return Err(bad("more data than the header says"));
                }
                let b = sym as u8;
                self.win[self.win_pos] = b;
                self.win_pos = (self.win_pos + 1) & WINDOW_MASK;
                dst[*written] = b;
                *written += 1;
                self.total_out += 1;
                self.adler.push_byte(b);
            } else if sym == 256 {
                *block = if self.last_block { Block::Done } else { Block::NeedHeader };
                return Ok(());
            } else {
                let s = sym - 257;
                if s >= 29 {
                    return Err(bad("a length code that does not exist"));
                }
                let len = LENGTH_BASE[s] as usize + self.br.take(LENGTH_EXTRA[s] as u32)? as usize;
                let d = dist.decode(&mut self.br)? as usize;
                if d >= 30 {
                    return Err(bad("a distance code that does not exist"));
                }
                let distance = DIST_BASE[d] as usize + self.br.take(DIST_EXTRA[d] as u32)? as usize;
                if distance > WINDOW || (distance as u64) > self.total_out {
                    return Err(bad("a distance that reaches before the start"));
                }
                if self.total_out + len as u64 > self.expected {
                    return Err(bad("more data than the header says"));
                }
                let take = len.min(dst.len() - *written);
                self.total_out += take as u64;
                self.copy_from_ring(distance, take, dst, written);
                if len > take {
                    *copy_dist = distance;
                    *copy_rem = len - take;
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// Consumes the final EOB/empty blocks, verifies the Adler-32 trailer and exact output size, and returns the inner reader.
    pub(crate) fn finish(mut self) -> Result<R, Error> {
        loop {
            match &mut self.block {
                Block::Done => break,
                Block::NeedHeader => self.start_block()?,
                Block::Stored { rem } => {
                    if *rem > 0 {
                        return Err(bad("more data than the header says"));
                    }
                    self.block = if self.last_block { Block::Done } else { Block::NeedHeader };
                }
                Block::Huff { copy_rem, .. } if *copy_rem > 0 => {
                    return Err(bad("more data than the header says"));
                }
                Block::Huff { .. } => {
                    let block = std::mem::replace(&mut self.block, Block::NeedHeader);
                    let Block::Huff { lit, .. } = block else { unreachable!() };
                    let sym = lit.decode(&mut self.br)?;
                    if sym != 256 {
                        return Err(bad("more data than the header says"));
                    }
                    self.block = if self.last_block { Block::Done } else { Block::NeedHeader };
                }
            }
        }
        self.br.align_byte();
        let mut tail = [0u8; 4];
        self.br.read_aligned_bytes(&mut tail).map_err(|_| bad("the checksum is missing"))?;
        if self.br.has_trailing_bytes()? {
            return Err(bad("bytes after the checksum"));
        }
        if self.total_out != self.expected {
            return Err(bad("less data than the header says"));
        }
        if u32::from_be_bytes(tail) != self.adler.finish() {
            return Err(Error::Adler);
        }
        Ok(self.into_inner())
    }
}

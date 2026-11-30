//! The two bit readers of the zstd format (RFC 8878): the table descriptions are read from the first bit up, and the streams of symbols from the last bit down. Neither reads past its slice:
//! what is asked beyond it reads as zeros and is counted, so that the caller can tell a stream that was too short.

/// Eight bytes of `data` from `at` as a little-endian number, the bytes past the end being zeros.
fn load(data: &[u8], at: usize) -> u64 {
    let rest = data.get(at..).unwrap_or(&[]);
    let mut bytes = [0u8; 8];
    let n = rest.len().min(8);
    bytes[..n].copy_from_slice(&rest[..n]);
    u64::from_le_bytes(bytes)
}

fn mask(bits: u32) -> u64 {
    if bits >= 64 {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    }
}

/// The bits of a slice from the first one up (the least significant bit of the first byte first), as the descriptions of the tables are written.
pub(super) struct Forward<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Forward<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Forward { data, at: 0 }
    }

    /// The next `n` bits (at most 32) without taking them.
    pub(super) fn peek(&self, n: u32) -> u32 {
        ((load(self.data, self.at / 8) >> (self.at % 8)) & mask(n)) as u32
    }

    pub(super) fn skip(&mut self, n: u32) {
        self.at += n as usize;
    }

    pub(super) fn take(&mut self, n: u32) -> u32 {
        let value = self.peek(n);
        self.skip(n);
        value
    }

    /// Whether more bits were taken than the slice holds.
    pub(super) fn overrun(&self) -> bool {
        self.at > self.data.len() * 8
    }

    /// The bytes the bits taken so far fill (the last one may be only partly used).
    pub(super) fn bytes_used(&self) -> usize {
        self.at.div_ceil(8)
    }
}

/// The bits of a stream from the last one down: the last byte of the slice holds a single 1 bit after the data (and zeros above it), and the first bit read is the one under it.
pub(super) struct Backward<'a> {
    data: &'a [u8],
    left: i64,
}

impl<'a> Backward<'a> {
    /// `None` for a slice that is empty or whose last byte is zero: such a stream has no end mark.
    pub(super) fn new(data: &'a [u8]) -> Option<Self> {
        let last = *data.last()?;
        if last == 0 {
            return None;
        }
        let mark = 7 - last.leading_zeros() as i64;
        Some(Backward { data, left: 8 * (data.len() as i64 - 1) + mark })
    }

    /// The next `n` bits (at most 56) without taking them; what lies below the first bit of the stream reads as zeros.
    pub(super) fn peek(&self, n: u32) -> u64 {
        let want = i64::from(n);
        if self.left >= want {
            let start = (self.left - want) as usize;
            (load(self.data, start / 8) >> (start % 8)) & mask(n)
        } else if self.left > 0 {
            (load(self.data, 0) & mask(self.left as u32)) << (want - self.left)
        } else {
            0
        }
    }

    pub(super) fn skip(&mut self, n: u32) {
        self.left -= i64::from(n);
    }

    pub(super) fn take(&mut self, n: u32) -> u64 {
        let value = self.peek(n);
        self.skip(n);
        value
    }

    /// Whether more bits were taken than the stream holds.
    pub(super) fn overrun(&self) -> bool {
        self.left < 0
    }

    /// Whether every bit was taken, no more and no less: how a stream that was decoded to its end looks.
    pub(super) fn exhausted(&self) -> bool {
        self.left == 0
    }
}

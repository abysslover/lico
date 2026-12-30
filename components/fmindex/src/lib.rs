//! An FM-index: which documents of a corpus hold a word, found without reading them (`M25-P28c-4`).
//!
//! Brought over from the owner's CBOT project (the crate `cbot-fm`: `sais.rs` as it is, the building and the searching of `index.rs` in the same way: the suffix array by SA-IS, the Burrows-Wheeler transform,
//! the counts of each symbol at every 1,024th row, the suffix array kept at every 32nd position, the backward search, the walk back to a kept position) on the owner's word of 2026-12-01 (OD-186). What is
//! not brought: the memory-mapped files, the arrays of numpy, the digests of the files, the fuzzy finder, the streaming grep and the manager of segments (they are CBOT's own, and Lico has no dependency
//! for them). Lico's own: the file format (a plain header, the arrays and one checksum, `to_bytes` and `from_bytes`), the check of every field of a file before it is used (a file that was cut or changed
//! is refused by name and never answers), and the leaf rule: this crate has no dependency (std only).
//!
//! The corpus is a list of documents, byte strings that hold neither `0x00` nor `0xFF` (the folded text of a file is valid UTF-8, which has neither). The text of the index is the documents each followed
//! by `0xFF`, then one `0x00`; a word is never found across two documents because a word has no `0xFF`. A word is found where it is, in any document, as a part of a longer word too: the same test as
//! `str::contains` that the scan of `bot_find` makes, so that the index and the scan answer alike (the tests make every answer of the one equal to the answer of a naive scan).

mod mapped;
mod sais;
#[cfg(test)]
#[path = "../../../tests/components/fmindex/unit/tests.rs"]
mod tests;
/// Test support for whoever tests with the index (what the system says of a map). Only with the feature `testing` (or in this crate's own tests); never in the production build.
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use mapped::Mapped;

type Result<T> = std::result::Result<T, &'static str>;

/// Ends a document in the text of the index; no valid UTF-8 holds it.
pub const SEPARATOR: u8 = 0xFF;
/// Ends the text of the index; the suffix array builder needs it to be the one smallest symbol.
pub const TERMINATOR: u8 = 0x00;
/// The rows between two counts, and the distance between two kept positions of the suffix array: a smaller number is faster and bigger on disk.
pub const CHECKPOINT: usize = 1024;
pub const SAMPLE: usize = 32;

const MAGIC: [u8; 8] = *b"LICOFM1\n";
const VERSION: u32 = 1;
/// The magic and the seven numbers of the header: version, n, shift, sample, sigma, documents, kept positions.
const HEAD: usize = 8 + 4 * 7;

/// Where the arrays lie in the image (the offset of each; the lengths follow from the header).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Offsets {
    bwt: usize,
    ckpt: usize,
    bits: usize,
    rows: usize,
    vals: usize,
    starts: usize,
}

/// An FM-index over a list of documents, kept as its own file: the image is the bytes of the file (a `Vec<u8>` that was built or read, or a `Mapped` file), the arrays are read out of it where they lie, and
/// nothing is copied from it. Built once (`build`), read many times, never changed.
#[derive(Clone)]
pub struct Fm<B = Vec<u8>> {
    image: B,
    /// The length of the text of the index (the documents, a separator after each, and the terminator).
    n: usize,
    /// The counts are kept at every `1 << shift` rows.
    shift: u32,
    /// How many different bytes the text has.
    sigma: usize,
    /// The column of a byte in the counts (`-1` for a byte that the text does not have).
    col: [i16; 256],
    /// How many bytes of the text are smaller than `b`: where the rows of `b` begin.
    c: [u32; 257],
    /// How many documents, and how many rows keep a position of the suffix array.
    ndocs: usize,
    marked: usize,
    at: Offsets,
}

/// The documents that hold a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The numbers of the documents, in order, none twice: those of the first `max_rows` places of the pattern.
    pub docs: Vec<usize>,
    /// How many places the pattern has in all.
    pub rows: usize,
    /// Whether every place was looked at (`docs` is all of them), and the index was whole.
    pub complete: bool,
}

fn count_byte(haystack: &[u8], needle: u8) -> usize {
    haystack.iter().filter(|&&b| b == needle).count()
}

/// A checksum of a file (64 bits, eight bytes at a time in four lanes that do not wait for one another): it finds a file that was cut or changed, it keeps nobody out. Every step is a one-to-one
/// map of the word it takes in (xor, multiply by an odd number, rotate), so that a change of one word, of the length or of the tail always changes the sum. The first version of it (FNV-1a, a byte
/// at a time) was measured on 2026-12-02 at 1.3 ns a byte and made a third of the time of a search of a big folder, which loads every file of the index; this one is about twenty times faster.
pub fn checksum(bytes: &[u8]) -> u64 {
    const K: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut lane = [0x243f_6a88_85a3_08d3u64, 0x1319_8a2e_0370_7344, 0xa409_3822_299f_31d0, 0x082e_fa98_ec4e_6c89];
    let mut blocks = bytes.chunks_exact(32);
    for block in &mut blocks {
        for (state, word) in lane.iter_mut().zip(block.chunks_exact(8)) {
            let word = u64::from_le_bytes([word[0], word[1], word[2], word[3], word[4], word[5], word[6], word[7]]);
            *state = (*state ^ word).wrapping_mul(K).rotate_left(31);
        }
    }
    let tail = blocks.remainder().iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let mut h = (bytes.len() as u64).wrapping_mul(K);
    for state in lane {
        h = (h.rotate_left(27) ^ state).wrapping_mul(K);
    }
    (h.rotate_left(27) ^ tail).wrapping_mul(K)
}

fn put_u32s(out: &mut Vec<u8>, values: &[u32]) {
    out.reserve(values.len() * 4);
    values.iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

#[cfg(test)]
fn take_u32s(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn take_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// What a build has made, before it is put in the one image.
struct Parts {
    n: usize,
    shift: u32,
    sample: usize,
    sigma: usize,
    sym: Vec<u8>,
    c: [u32; 257],
    bwt: Vec<u8>,
    ckpt: Vec<u32>,
    bits: Vec<u8>,
    rows: Vec<u32>,
    vals: Vec<u32>,
    starts: Vec<u32>,
}

/// The file of a build: the header, the arrays one after the other (each let go of as soon as it is copied, so that the peak is not both), and the checksum of all of it.
fn assemble(parts: Parts) -> Result<Vec<u8>> {
    let Parts { n, shift, sample, sigma, sym, c, bwt, ckpt, bits, rows, vals, starts } = parts;
    let mut out: Vec<u8> = Vec::new();
    out.try_reserve_exact(HEAD + sigma + 257 * 4 + n + ckpt.len() * 4 + bits.len() + rows.len() * 8 + starts.len() * 4 + 8).map_err(|_| "alloc_failed")?;
    out.extend_from_slice(&MAGIC);
    put_u32s(&mut out, &[VERSION, n as u32, shift, sample as u32, sigma as u32, starts.len() as u32, rows.len() as u32]);
    out.extend_from_slice(&sym);
    put_u32s(&mut out, &c);
    out.extend_from_slice(&bwt);
    drop(bwt);
    put_u32s(&mut out, &ckpt);
    drop(ckpt);
    out.extend_from_slice(&bits);
    put_u32s(&mut out, &rows);
    put_u32s(&mut out, &vals);
    put_u32s(&mut out, &starts);
    let sum = checksum(&out);
    out.extend_from_slice(&sum.to_le_bytes());
    Ok(out)
}

impl Fm {
    /// The index of `docs` with the usual block and sample sizes.
    pub fn build<D: AsRef<[u8]>>(docs: &[D]) -> Result<Fm> {
        Fm::build_with(docs, CHECKPOINT, SAMPLE)
    }

    /// The index of `docs`. `checkpoint` is a power of two (at most `2^30`), `sample` at least one; the tests use small ones so that the walks are short. A document that holds `0x00` or `0xFF`
    /// is `reserved_byte`, a text of `2^31 - 1` bytes or more is `text_too_long`.
    pub fn build_with<D: AsRef<[u8]>>(docs: &[D], checkpoint: usize, sample: usize) -> Result<Fm> {
        if checkpoint == 0 || !checkpoint.is_power_of_two() || checkpoint > (1usize << 30) {
            return Err("checkpoint_not_power_of_two");
        }
        if sample == 0 {
            return Err("sample_must_be_positive");
        }
        let mut total = 1usize;
        for doc in docs {
            let doc = doc.as_ref();
            if doc.contains(&SEPARATOR) || doc.contains(&TERMINATOR) {
                return Err("reserved_byte");
            }
            total = total.checked_add(doc.len() + 1).ok_or("text_too_long")?;
        }
        sais::validate_sa_len(total)?;
        let mut blob: Vec<u8> = Vec::new();
        blob.try_reserve_exact(total).map_err(|_| "alloc_failed")?;
        let mut starts = Vec::with_capacity(docs.len());
        for doc in docs {
            starts.push(blob.len() as u32);
            blob.extend_from_slice(doc.as_ref());
            blob.push(SEPARATOR);
        }
        blob.push(TERMINATOR);
        let n = blob.len();

        let sa = sais::build_sa(&blob)?;
        let mut bwt = vec![0u8; n];
        let mut counts = [0usize; 256];
        for (row, &at) in sa.iter().enumerate() {
            let at = at as usize;
            bwt[row] = if at == 0 { blob[n - 1] } else { blob[at - 1] };
            counts[blob[row] as usize] += 1;
        }
        drop(blob);

        let mut c = [0u32; 257];
        let mut sum = 0u32;
        for (b, &count) in counts.iter().enumerate() {
            c[b] = sum;
            sum += count as u32;
        }
        c[256] = sum;
        let mut sym = Vec::new();
        let mut col = [-1i16; 256];
        for (b, &count) in counts.iter().enumerate() {
            if count > 0 {
                col[b] = sym.len() as i16;
                sym.push(b as u8);
            }
        }
        let sigma = sym.len();

        let shift = checkpoint.trailing_zeros();
        let blocks = n.div_ceil(checkpoint);
        let mut ckpt = vec![0u32; (blocks + 1) * sigma];
        for block in 0..blocks {
            ckpt.copy_within(block * sigma..(block + 1) * sigma, (block + 1) * sigma);
            let (lo, hi) = (block << shift, ((block + 1) << shift).min(n));
            for &b in &bwt[lo..hi] {
                ckpt[(block + 1) * sigma + col[b as usize] as usize] += 1;
            }
        }

        let mut bits = vec![0u8; n.div_ceil(8)];
        let (mut rows, mut vals) = (Vec::with_capacity(n / sample + 1), Vec::with_capacity(n / sample + 1));
        for (row, &at) in sa.iter().enumerate() {
            if (at as usize).is_multiple_of(sample) {
                bits[row >> 3] |= 1u8 << (row & 7);
                rows.push(row as u32);
                vals.push(at as u32);
            }
        }
        drop(sa);
        Fm::open(assemble(Parts { n, shift, sample, sigma, sym, c, bwt, ckpt, bits, rows, vals, starts })?)
    }

    /// The index of a file made by `to_bytes`, copied (see `open`): the tests make their files by hand with it.
    #[cfg(any(test, feature = "testing"))]
    pub fn from_bytes(bytes: &[u8]) -> Result<Fm> {
        Fm::open(bytes.to_vec())
    }

    /// For the tests: this index with each kept row moved to the next row where that is free. The structure is valid and the file is sealed as any other, but a walk that ends in a row that moved finds no
    /// position, so what the index says of a word is not whole (`complete` is false) while every check of the file passes: the state a bug of the build, or a file made by hand, could leave.
    #[cfg(any(test, feature = "testing"))]
    pub fn with_the_kept_rows_moved(mut self) -> Fm {
        for k in 0..self.marked {
            let next = if k + 1 < self.marked { self.row(k + 1) } else { self.n as u32 };
            let now = self.row(k);
            if now + 1 < next {
                let at = self.at.rows + 4 * k;
                self.image[at..at + 4].copy_from_slice(&(now + 1).to_le_bytes());
            }
        }
        let body = self.image.len() - 8;
        let sum = checksum(&self.image[..body]);
        self.image[body..].copy_from_slice(&sum.to_le_bytes());
        self
    }
}

impl<B: AsRef<[u8]>> PartialEq for Fm<B> {
    fn eq(&self, other: &Fm<B>) -> bool {
        self.bytes() == other.bytes()
    }
}

impl<B: AsRef<[u8]>> Eq for Fm<B> {}

impl<B: AsRef<[u8]>> std::fmt::Debug for Fm<B> {
    /// The size of it, not the bytes (an index is megabytes: a failed test must not print them).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Fm {{ text: {}, docs: {}, bytes: {} }}", self.n, self.ndocs, self.bytes().len())
    }
}

impl<B: AsRef<[u8]>> Fm<B> {
    /// The index that a file is, in the bytes of it (the image is kept: a `Vec<u8>` is taken over, a `Mapped` is read where it lies). Every field is checked before it is used, so that a file that was cut,
    /// changed or made by hand is refused (`corrupt`, `version`) and an index that is returned can be asked anything without a panic. The checks read all of the file once: the checksum, the table of
    /// symbols, the transform and the arrays of numbers.
    pub fn open(image: B) -> Result<Fm<B>> {
        let (n, shift, sigma, ndocs, marked, col, c, at) = {
            let bytes = image.as_ref();
            if bytes.len() < HEAD + 8 || bytes[..8] != MAGIC {
                return Err("corrupt");
            }
            let (body, tail) = bytes.split_at(bytes.len() - 8);
            if checksum(body) != u64::from_le_bytes(tail.try_into().map_err(|_| "corrupt")?) {
                return Err("corrupt");
            }
            let field = |k: usize| take_u32(body, 8 + 4 * k) as usize;
            if field(0) != VERSION as usize {
                return Err("version");
            }
            let (n, shift, sample, sigma, ndocs, marked) = (field(1), field(2), field(3), field(4), field(5), field(6));
            if n == 0 || n >= (1usize << 31) - 1 || shift > 30 || sample == 0 || sigma == 0 || sigma > 256 || marked == 0 || marked > n {
                return Err("corrupt");
            }
            let blocks = n.div_ceil(1usize << shift);
            let ckpt_len = (blocks + 1).checked_mul(sigma).ok_or("corrupt")?;
            // the arrays, one after the other; every length is a number of this file's own header, so the sum is the length of the file or the file is refused
            let sizes = [sigma, 257 * 4, n, ckpt_len * 4, n.div_ceil(8), marked * 4, marked * 4, ndocs * 4];
            let mut start = [0usize; 9];
            start[0] = HEAD;
            for (k, size) in sizes.iter().enumerate() {
                start[k + 1] = start[k].checked_add(*size).ok_or("corrupt")?;
            }
            if start[8] != body.len() {
                return Err("corrupt");
            }
            let part = |k: usize| &body[start[k]..start[k + 1]];
            let sym = part(0);
            if sym.windows(2).any(|w| w[0] >= w[1]) {
                return Err("corrupt");
            }
            let mut col = [-1i16; 256];
            for (j, &b) in sym.iter().enumerate() {
                col[b as usize] = j as i16;
            }
            let mut c = [0u32; 257];
            for (k, slot) in c.iter_mut().enumerate() {
                *slot = take_u32(part(1), 4 * k);
            }
            if c[0] != 0 || c[256] as usize != n || c.windows(2).any(|w| w[0] > w[1]) {
                return Err("corrupt");
            }
            if part(2).iter().any(|&b| col[b as usize] < 0) {
                return Err("corrupt");
            }
            // the kept rows rise and lie in the text, the kept positions and the beginnings of the documents lie in it, and the beginnings rise
            if !rises_below(part(5), n) || !below(part(6), n) || !rises_below(part(7), n) {
                return Err("corrupt");
            }
            (n, shift as u32, sigma, ndocs, marked, col, c, Offsets { bwt: start[2], ckpt: start[3], bits: start[4], rows: start[5], vals: start[6], starts: start[7] })
        };
        Ok(Fm { image, n, shift, sigma, col, c, ndocs, marked, at })
    }

    fn bytes(&self) -> &[u8] {
        self.image.as_ref()
    }

    /// The file this index is, as it lies (the last eight bytes are its checksum).
    pub fn as_bytes(&self) -> &[u8] {
        self.bytes()
    }

    /// The file as a vector (a copy).
    pub fn to_bytes(&self) -> Vec<u8> {
        self.bytes().to_vec()
    }

    /// What the index is read out of.
    pub fn image(&self) -> &B {
        &self.image
    }

    /// The length of the text of the index (the tests size an index by it; the host never asks).
    #[cfg(any(test, feature = "testing"))]
    pub fn len(&self) -> usize {
        self.n
    }

    /// How many documents the index holds.
    pub fn docs(&self) -> usize {
        self.ndocs
    }

    /// The `i`th count of the table of counts.
    fn ckpt(&self, i: usize) -> usize {
        take_u32(self.bytes(), self.at.ckpt + 4 * i) as usize
    }

    /// The rows `lo..hi` of the transform.
    fn bwt(&self, lo: usize, hi: usize) -> &[u8] {
        &self.bytes()[self.at.bwt + lo..self.at.bwt + hi]
    }

    /// The `k`th kept row.
    fn row(&self, k: usize) -> u32 {
        take_u32(self.bytes(), self.at.rows + 4 * k)
    }

    /// The position in the text of the `k`th kept row.
    fn val(&self, k: usize) -> u32 {
        take_u32(self.bytes(), self.at.vals + 4 * k)
    }

    /// Where the `d`th document begins in the text.
    fn start(&self, d: usize) -> u32 {
        take_u32(self.bytes(), self.at.starts + 4 * d)
    }

    /// How many times `b` is in the first `i` rows of the transform; `col` is its column.
    fn occ(&self, col: usize, b: u8, i: usize) -> usize {
        let r = i >> self.shift;
        let base = r << self.shift;
        if i == base {
            return self.ckpt(r * self.sigma + col);
        }
        let next = base + (1usize << self.shift);
        if next <= self.n && next - i < i - base {
            // the count at the next block, less what lies between `i` and it: the shorter walk
            self.ckpt((r + 1) * self.sigma + col).saturating_sub(count_byte(self.bwt(i, next), b))
        } else {
            self.ckpt(r * self.sigma + col) + count_byte(self.bwt(base, i), b)
        }
    }

    /// The rows `sp..ep` of the suffixes that begin with `pattern`, by a backward search; `(0, 0)` when there are none. An empty pattern, and a pattern that holds a separator or the terminator, find nothing.
    pub fn range(&self, pattern: &[u8]) -> (usize, usize) {
        if pattern.is_empty() || pattern.iter().any(|&b| b == SEPARATOR || b == TERMINATOR) {
            return (0, 0);
        }
        let (mut sp, mut ep) = (0usize, self.n);
        for &b in pattern.iter().rev() {
            let col = self.col[b as usize];
            if col < 0 {
                return (0, 0);
            }
            let base = self.c[b as usize] as usize;
            sp = base + self.occ(col as usize, b, sp);
            ep = base + self.occ(col as usize, b, ep);
            if sp >= ep || ep > self.n {
                return (0, 0);
            }
        }
        (sp, ep)
    }

    /// How many times `pattern` is in the text (overlapping ones too).
    pub fn count(&self, pattern: &[u8]) -> usize {
        let (sp, ep) = self.range(pattern);
        ep - sp
    }

    /// The kept row `row`, if it is one: its place among the kept rows.
    fn kept(&self, row: u32) -> Option<usize> {
        let (mut lo, mut hi) = (0usize, self.marked);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.row(mid).cmp(&row) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Equal => return Some(mid),
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        None
    }

    /// Where in the text the suffix of row `row` begins: back by one byte at a time to a row whose position is kept. None for an index that is not whole.
    pub fn position(&self, mut row: usize) -> Option<usize> {
        let mut steps = 0usize;
        loop {
            if row >= self.n {
                return None;
            }
            if (self.bytes()[self.at.bits + (row >> 3)] >> (row & 7)) & 1 == 1 {
                break;
            }
            let b = self.bwt(row, row + 1)[0];
            let col = self.col[b as usize];
            if col < 0 || steps > self.n {
                return None;
            }
            row = self.c[b as usize] as usize + self.occ(col as usize, b, row);
            steps += 1;
        }
        let at = self.kept(row as u32)?;
        Some(self.val(at) as usize + steps)
    }

    /// The document that holds text position `at`, and the offset in it.
    pub fn doc_of(&self, at: usize) -> Option<(usize, usize)> {
        let (mut lo, mut hi) = (0usize, self.ndocs); // how many documents begin at or before `at`
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.start(mid) as usize <= at {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let doc = lo.checked_sub(1)?;
        Some((doc, at - self.start(doc) as usize))
    }

    /// The documents that hold `pattern`, looking at the first `max_rows` places of it. `complete` is false when the pattern has more places than that (it is too common to be told apart cheaply) or
    /// the index is not whole: then `docs` is some of the documents, not all, and the caller must not take it for all.
    pub fn documents(&self, pattern: &[u8], max_rows: usize) -> Found {
        let (sp, ep) = self.range(pattern);
        let rows = ep - sp;
        let mut docs = Vec::new();
        let mut whole = true;
        for row in sp..sp + rows.min(max_rows) {
            match self.position(row).and_then(|at| self.doc_of(at)) {
                Some((doc, _)) => docs.push(doc),
                None => {
                    whole = false;
                    break;
                }
            }
        }
        docs.sort_unstable();
        docs.dedup();
        Found { docs, rows, complete: whole && rows <= max_rows }
    }

    /// Every place of `pattern` as (document, offset), in order: for the tests, which compare it with a plain scan.
    #[cfg(any(test, feature = "testing"))]
    pub fn places(&self, pattern: &[u8]) -> Vec<(usize, usize)> {
        let (sp, ep) = self.range(pattern);
        let mut out: Vec<(usize, usize)> = (sp..ep).filter_map(|row| self.position(row).and_then(|at| self.doc_of(at))).collect();
        out.sort_unstable();
        out
    }
}

/// Whether every number of `words` (little-endian, four bytes each) is below `limit`.
fn below(words: &[u8], limit: usize) -> bool {
    words.chunks_exact(4).all(|w| (u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize) < limit)
}

/// Whether the numbers of `words` are below `limit` and each is more than the one before.
fn rises_below(words: &[u8], limit: usize) -> bool {
    let mut before: Option<u32> = None;
    words.chunks_exact(4).all(|w| {
        let now = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        let ok = (now as usize) < limit && before.is_none_or(|b| b < now);
        before = Some(now);
        ok
    })
}

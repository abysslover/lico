//! Linear-time suffix array builder (SA-IS: Nong, Zhang and Chan, 2009).
//!
//! Brought over from the owner's CBOT project (the crate `cbot-fm`, the file `sais.rs`, as it stood in its `rust-main` work tree on 2026-11-23), on the owner's word of 2026-12-01 (OD-186). The algorithm is the
//! same, line for line. What differs: an error is a plain code (`&'static str`, as everywhere in this host) and not the project's own error type, the check for a second terminator is a scan of the
//! text and not a call of `memchr`, and the tests are in `tests.rs` with the others of this module. It names no other module of the host.
//!
//! Contract: a non-empty `text` ends with one `0x00` byte that is nowhere else in it, and is shorter than `2^31 - 1` bytes, so that every suffix index fits in a non-negative `i32`.

type Result<T> = std::result::Result<T, &'static str>;

const EMPTY: i32 = -1;

trait Sym: Copy {
    fn ix(self) -> usize;
}

impl Sym for u8 {
    #[inline(always)]
    fn ix(self) -> usize {
        self as usize
    }
}

impl Sym for i32 {
    #[inline(always)]
    fn ix(self) -> usize {
        debug_assert!(self >= 0);
        self as usize
    }
}

/// A vector of `len` copies of `fill`, or an error when the memory cannot be had (a build is made on a thread of its own and must not bring the host down).
fn alloc_vec<T: Copy>(len: usize, fill: T) -> Result<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| "alloc_failed")?;
    v.resize(len, fill);
    Ok(v)
}

/// Type bit-vector: bit `i` set means suffix `i` is S-type.
struct Bits(Vec<u64>);

impl Bits {
    fn new(n: usize) -> Result<Self> {
        Ok(Self(alloc_vec(n / 64 + 1, 0u64)?))
    }

    #[inline(always)]
    fn get(&self, i: usize) -> bool {
        (self.0[i >> 6] >> (i & 63)) & 1 == 1
    }

    #[inline(always)]
    fn set(&mut self, i: usize) {
        self.0[i >> 6] |= 1u64 << (i & 63);
    }
}

#[inline(always)]
fn is_lms(t: &Bits, i: usize) -> bool {
    i > 0 && t.get(i) && !t.get(i - 1)
}

fn classify<T: Sym>(s: &[T]) -> Result<Bits> {
    let n = s.len();
    let mut t = Bits::new(n)?;
    t.set(n - 1);
    let mut next_is_s = true;
    for i in (0..n - 1).rev() {
        let (a, b) = (s[i].ix(), s[i + 1].ix());
        let is_s = a < b || (a == b && next_is_s);
        if is_s {
            t.set(i);
        }
        next_is_s = is_s;
    }
    Ok(t)
}

/// Prefix sums over symbol counts: bucket `c` is `base[c]..base[c + 1]`.
fn bucket_base<T: Sym>(s: &[T], k: usize) -> Result<Vec<u32>> {
    let mut base = alloc_vec(k + 1, 0u32)?;
    for &c in s {
        base[c.ix() + 1] += 1;
    }
    for c in 0..k {
        base[c + 1] += base[c];
    }
    Ok(base)
}

fn induce_l<T: Sym>(s: &[T], sa: &mut [i32], t: &Bits, base: &[u32], bkt: &mut [u32], k: usize) {
    bkt.copy_from_slice(&base[..k]);
    for i in 0..s.len() {
        let v = sa[i];
        if v > 0 {
            let j = (v - 1) as usize;
            if !t.get(j) {
                let c = s[j].ix();
                sa[bkt[c] as usize] = j as i32;
                bkt[c] += 1;
            }
        }
    }
}

fn induce_s<T: Sym>(s: &[T], sa: &mut [i32], t: &Bits, base: &[u32], bkt: &mut [u32], k: usize) {
    bkt.copy_from_slice(&base[1..k + 1]);
    for i in (0..s.len()).rev() {
        let v = sa[i];
        if v > 0 {
            let j = (v - 1) as usize;
            if t.get(j) {
                let c = s[j].ix();
                bkt[c] -= 1;
                sa[bkt[c] as usize] = j as i32;
            }
        }
    }
}

fn sais<T: Sym>(s: &[T], sa: &mut [i32], k: usize) -> Result<()> {
    let n = s.len();
    debug_assert_eq!(sa.len(), n);
    if n == 1 {
        sa[0] = 0;
        return Ok(());
    }
    let t = classify(s)?;
    let n1: usize;
    let names: usize;
    {
        let base = bucket_base(s, k)?;
        let mut bkt = alloc_vec(k, 0u32)?;

        // Stage 1: induced-sort the LMS substrings from LMS positions at bucket ends.
        sa.fill(EMPTY);
        bkt.copy_from_slice(&base[1..k + 1]);
        for (i, &sym_val) in s.iter().enumerate().skip(1) {
            if is_lms(&t, i) {
                let c = sym_val.ix();
                bkt[c] -= 1;
                sa[bkt[c] as usize] = i as i32;
            }
        }
        induce_l(s, sa, &t, &base, &mut bkt, k);
        induce_s(s, sa, &t, &base, &mut bkt, k);

        // Compact sorted LMS substrings into sa[0..n1].
        let mut m = 0usize;
        for i in 0..n {
            let v = sa[i];
            if v > 0 && is_lms(&t, v as usize) {
                sa[m] = v;
                m += 1;
            }
        }
        n1 = m;
        sa[n1..].fill(EMPTY);

        // Assign names to LMS substrings; store at sa[n1 + pos / 2].
        let mut name = 0i32;
        let mut prev = usize::MAX;
        for i in 0..n1 {
            let pos = sa[i] as usize;
            let diff = if prev == usize::MAX {
                true
            } else {
                let mut d = 0usize;
                loop {
                    if s[pos + d].ix() != s[prev + d].ix() || t.get(pos + d) != t.get(prev + d) {
                        break true;
                    }
                    if d > 0 && (is_lms(&t, pos + d) || is_lms(&t, prev + d)) {
                        break false;
                    }
                    d += 1;
                }
            };
            if diff {
                name += 1;
                prev = pos;
            }
            sa[n1 + (pos >> 1)] = name - 1;
        }
        names = name as usize;

        // Compact the reduced text s1 into the tail of sa.
        let mut j = n - 1;
        for i in (n1..n).rev() {
            if sa[i] != EMPTY {
                sa[j] = sa[i];
                j = j.wrapping_sub(1);
            }
        }
    }

    // Stage 2: suffix array of the reduced text in the head of sa.
    {
        let (head, tail) = sa.split_at_mut(n - n1);
        let s1: &[i32] = tail;
        let sa1 = &mut head[..n1];
        if names < n1 {
            sais::<i32>(s1, sa1, names)?;
        } else {
            for i in 0..n1 {
                sa1[s1[i] as usize] = i as i32;
            }
        }
    }

    // Stage 3: induce the full suffix array from sorted LMS suffixes.
    let base = bucket_base(s, k)?;
    let mut bkt = alloc_vec(k, 0u32)?;
    let mut j = 0usize;
    for i in 1..n {
        if is_lms(&t, i) {
            sa[n - n1 + j] = i as i32;
            j += 1;
        }
    }
    for i in 0..n1 {
        sa[i] = sa[n - n1 + sa[i] as usize];
    }
    sa[n1..].fill(EMPTY);
    bkt.copy_from_slice(&base[1..k + 1]);
    for i in (0..n1).rev() {
        let p = sa[i] as usize;
        sa[i] = EMPTY;
        let c = s[p].ix();
        bkt[c] -= 1;
        sa[bkt[c] as usize] = p as i32;
    }
    induce_l(s, sa, &t, &base, &mut bkt, k);
    induce_s(s, sa, &t, &base, &mut bkt, k);
    Ok(())
}

/// Whether `n` fits inside a signed 32-bit suffix array index (`n < 2^31 - 1`): `text_too_long` when it does not.
#[inline]
pub(crate) fn validate_sa_len(n: usize) -> Result<()> {
    if n >= (1usize << 31) - 1 {
        return Err("text_too_long");
    }
    Ok(())
}

/// The suffix array of `text`: the start of every suffix, in the order of the suffixes. `text` is empty, or ends with a `0x00` that is nowhere else in it and is shorter than `2^31 - 1`
/// (`text_too_long`, `terminator_not_unique_last`).
pub fn build_sa(text: &[u8]) -> Result<Vec<i32>> {
    let n = text.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    validate_sa_len(n)?;
    if text[n - 1] != 0x00 || text[..n - 1].contains(&0x00) {
        return Err("terminator_not_unique_last");
    }
    let mut sa = alloc_vec(n, 0i32)?;
    sais(text, &mut sa, 256)?;
    Ok(sa)
}

//! The tables of finite state entropy coding of zstd (RFC 8878, 4.1): how a table is described in a block, how it is built from the counts, and the three default tables.

use super::bits::Forward;

/// One state of a table: the symbol it gives, and the next state, which is `base` plus the next `bits` bits of the stream.
#[derive(Clone, Copy, Default)]
pub(super) struct Entry {
    pub(super) symbol: u8,
    pub(super) bits: u8,
    pub(super) base: u16,
}

#[derive(Clone)]
pub(super) struct Table {
    /// The bits of the first state; the table has `1 << log` states.
    pub(super) log: u32,
    pub(super) states: Vec<Entry>,
}

impl Table {
    /// A table of one symbol that is always the same (the mode "run" of a block): no bit is read for it.
    pub(super) fn run(symbol: u8) -> Self {
        Table { log: 0, states: vec![Entry { symbol, bits: 0, base: 0 }] }
    }

    pub(super) fn state(&self, index: u64) -> Option<&Entry> {
        self.states.get(usize::try_from(index).ok()?)
    }
}

/// The table of the counts `counts` (`-1` is a symbol of "less than one", which takes one state at the top of the table) for `1 << log` states; `None` when they do not make a table.
pub(super) fn build(counts: &[i16], log: u32) -> Option<Table> {
    let size = 1usize << log;
    let mut states = vec![Entry::default(); size];
    let mut next = vec![0u32; counts.len()];
    let mut high = size as isize - 1;
    let mut total = 0usize;
    for (symbol, &count) in counts.iter().enumerate() {
        if count == -1 {
            *states.get_mut(usize::try_from(high).ok()?)? = Entry { symbol: u8::try_from(symbol).ok()?, bits: 0, base: 0 };
            high -= 1;
            next[symbol] = 1;
            total += 1;
        } else if count >= 0 {
            next[symbol] = u32::try_from(count).ok()?;
            total += count as usize;
        } else {
            return None;
        }
    }
    if total != size {
        return None;
    }
    let (step, mask) = ((size >> 1) + (size >> 3) + 3, size - 1);
    let mut at = 0usize;
    for (symbol, &count) in counts.iter().enumerate() {
        for _ in 0..count.max(0) {
            states[at].symbol = u8::try_from(symbol).ok()?;
            loop {
                at = (at + step) & mask;
                if at as isize <= high {
                    break;
                }
            }
        }
    }
    if at != 0 {
        return None;
    }
    for entry in &mut states {
        let slot = &mut next[entry.symbol as usize];
        let number = *slot;
        *slot += 1;
        let bits = log - (31 - number.leading_zeros());
        entry.bits = bits as u8;
        entry.base = u16::try_from((number << bits) - size as u32).ok()?;
    }
    Some(Table { log, states })
}

/// The table described at the start of `data` (its `max_symbol` is the largest symbol, `max_log` the largest accuracy) and how many bytes the description takes.
pub(super) fn read(data: &[u8], max_symbol: usize, max_log: u32) -> Option<(Table, usize)> {
    let mut bits = Forward::new(data);
    let log = 5 + bits.take(4);
    if log > max_log {
        return None;
    }
    let mut remaining = (1i32 << log) + 1;
    let mut threshold = 1i32 << log;
    let mut width = log + 1;
    let mut counts: Vec<i16> = Vec::new();
    let mut after_zero = false;
    while remaining > 1 && counts.len() <= max_symbol {
        if after_zero {
            let mut at = counts.len();
            loop {
                let repeat = bits.take(2) as usize;
                at += repeat;
                if repeat != 3 {
                    break;
                }
            }
            if at > max_symbol {
                return None;
            }
            counts.resize(at, 0);
        }
        let room = 2 * threshold - 1 - remaining;
        let small = bits.peek(width - 1) as i32;
        let value = if small < room {
            bits.skip(width - 1);
            small
        } else {
            let wide = bits.peek(width) as i32;
            bits.skip(width);
            if wide >= threshold {
                wide - room
            } else {
                wide
            }
        };
        let count = value - 1;
        remaining -= count.abs();
        counts.push(i16::try_from(count).ok()?);
        after_zero = count == 0;
        if remaining < threshold {
            if remaining <= 1 {
                break;
            }
            width = 32 - (remaining as u32).leading_zeros();
            threshold = 1 << (width - 1);
        }
        if bits.overrun() {
            return None;
        }
    }
    if remaining != 1 || bits.overrun() {
        return None;
    }
    Some((build(&counts, log)?, bits.bytes_used()))
}

/// The table of the literal lengths, of the offsets and of the match lengths when a block says "the default" (RFC 8878, 3.1.1.3.2.2).
pub(super) fn default_literal_lengths() -> Option<Table> {
    const COUNTS: [i16; 36] = [4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1];
    build(&COUNTS, 6)
}

pub(super) fn default_offsets() -> Option<Table> {
    const COUNTS: [i16; 29] = [1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1];
    build(&COUNTS, 5)
}

pub(super) fn default_match_lengths() -> Option<Table> {
    const COUNTS: [i16; 53] = [
        1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
    ];
    build(&COUNTS, 6)
}

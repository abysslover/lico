//! A compressed block of zstd (RFC 8878, 3.1.1.3): the literals, then the sequences that interleave them with matches copied from what was decoded before. Everything is checked as it is
//! read and a block that does not add up is refused as a whole (`None`): this reader never decodes "as far as it goes".

use super::bits::Backward;
use super::codes::{LITERAL_BASE, LITERAL_BITS, LITERAL_LOG, LITERAL_SYMBOLS, MATCH_BASE, MATCH_BITS, MATCH_LOG, MATCH_SYMBOLS, OFFSET_LOG, OFFSET_SYMBOLS};
use super::fse::{self, Table};
use super::huffman::{self, Code};

/// What a block may take over from an earlier one of the same frame: the code of the literals, the three tables, and the three offsets that were used last.
pub(super) struct Entropy {
    code: Option<Code>,
    literal_lengths: Option<Table>,
    offsets: Option<Table>,
    match_lengths: Option<Table>,
    repeats: [u64; 3],
}

impl Entropy {
    pub(super) fn new() -> Self {
        Entropy { code: None, literal_lengths: None, offsets: None, match_lengths: None, repeats: [1, 4, 8] }
    }
}

/// The literals of a block: raw, one byte repeated, or coded (with a code of its own or the one of the block before).
fn literals(entropy: &mut Entropy, out: &mut Vec<u8>, input: &[u8], limit: usize) -> Option<usize> {
    let head = *input.first()?;
    let (kind, format) = (head & 3, (head >> 2) & 3);
    if kind < 2 {
        let (width, size) = match format {
            0 | 2 => (1, usize::from(head >> 3)),
            1 => (2, (usize::from(head) >> 4) | (usize::from(*input.get(1)?) << 4)),
            _ => (3, (usize::from(head) >> 4) | (usize::from(*input.get(1)?) << 4) | (usize::from(*input.get(2)?) << 12)),
        };
        if size > limit {
            return None;
        }
        out.clear();
        if kind == 0 {
            out.extend_from_slice(input.get(width..width + size)?);
            return Some(width + size);
        }
        out.resize(size, *input.get(width)?);
        return Some(width + 1);
    }
    let (width, four, bits) = match format {
        0 => (3, false, 10),
        1 => (3, true, 10),
        2 => (4, true, 14),
        _ => (5, true, 18),
    };
    let mut raw = 0u64;
    for at in 0..width {
        raw |= u64::from(*input.get(at)?) << (8 * at);
    }
    let field = (1u64 << bits) - 1;
    let (size, packed) = (((raw >> 4) & field) as usize, ((raw >> (4 + bits)) & field) as usize);
    if size > limit {
        return None;
    }
    let body = input.get(width..width + packed)?;
    let streams = if kind == 2 {
        let (code, used) = huffman::read(body)?;
        entropy.code = Some(code);
        body.get(used..)?
    } else {
        body
    };
    entropy.code.as_ref()?.decode(streams, four, size, out)?;
    Some(width + packed)
}

/// One of the three tables of a block, as its mode says: the default, a single symbol, a table described in the block, or the one of the block before.
fn pick(mode: u8, before: Option<Table>, input: &[u8], at: &mut usize, symbols: usize, log: u32, default: fn() -> Option<Table>) -> Option<Table> {
    match mode {
        0 => default(),
        1 => {
            let symbol = *input.get(*at)?;
            *at += 1;
            (usize::from(symbol) <= symbols).then(|| Table::run(symbol))
        }
        2 => {
            let (table, used) = fse::read(input.get(*at..)?, symbols, log)?;
            *at += used;
            Some(table)
        }
        _ => before,
    }
}

/// `length` bytes copied from `offset` bytes back, one after the other, so that a match that overlaps itself repeats what it has just written.
fn copy_match(out: &mut Vec<u8>, offset: usize, length: usize) {
    let from = out.len() - offset;
    let mut left = length;
    while left > 0 {
        let step = left.min(out.len() - from);
        out.extend_from_within(from..from + step);
        left -= step;
    }
}

/// The offset a sequence means, and the three offsets after it (RFC 8878, 3.1.1.5): the values 1 to 3 name one of the last three, one further when the sequence has no literals.
fn offset_of(value: u64, literals: usize, repeats: [u64; 3]) -> Option<(u64, [u64; 3])> {
    if value > 3 {
        let offset = value - 3;
        return Some((offset, [offset, repeats[0], repeats[1]]));
    }
    let index = value as usize - 1 + usize::from(literals == 0);
    let offset = if index == 3 { repeats[0].checked_sub(1)? } else { repeats[index] };
    if offset == 0 {
        return None;
    }
    let next = match index {
        0 => repeats,
        1 => [repeats[1], repeats[0], repeats[2]],
        _ => [offset, repeats[0], repeats[1]],
    };
    Some((offset, next))
}

/// The sequences of a block, run over `literals`: what is appended to `out` is at most `limit` bytes, and no offset reaches back over `window` bytes or before the start of the frame.
fn sequences(entropy: &mut Entropy, literals: &[u8], input: &[u8], out: &mut Vec<u8>, window: u64, limit: usize) -> Option<()> {
    let start = out.len();
    let first = *input.first()?;
    let (count, mut at) = if first < 128 {
        (usize::from(first), 1)
    } else if first < 255 {
        ((usize::from(first - 128) << 8) + usize::from(*input.get(1)?), 2)
    } else {
        (usize::from(*input.get(1)?) + (usize::from(*input.get(2)?) << 8) + 0x7F00, 3)
    };
    if count == 0 {
        if at != input.len() || literals.len() > limit {
            return None;
        }
        out.extend_from_slice(literals);
        return Some(());
    }
    let modes = *input.get(at)?;
    at += 1;
    if modes & 3 != 0 {
        return None;
    }
    entropy.literal_lengths = Some(pick(modes >> 6, entropy.literal_lengths.take(), input, &mut at, LITERAL_SYMBOLS, LITERAL_LOG, fse::default_literal_lengths)?);
    entropy.offsets = Some(pick((modes >> 4) & 3, entropy.offsets.take(), input, &mut at, OFFSET_SYMBOLS, OFFSET_LOG, fse::default_offsets)?);
    entropy.match_lengths = Some(pick((modes >> 2) & 3, entropy.match_lengths.take(), input, &mut at, MATCH_SYMBOLS, MATCH_LOG, fse::default_match_lengths)?);
    let (lengths, offsets, matches) = (entropy.literal_lengths.as_ref()?, entropy.offsets.as_ref()?, entropy.match_lengths.as_ref()?);
    let mut bits = Backward::new(input.get(at..)?)?;
    let (mut length_state, mut offset_state, mut match_state) = (bits.take(lengths.log), bits.take(offsets.log), bits.take(matches.log));
    let (mut used, mut repeats) = (0usize, entropy.repeats);
    for index in 0..count {
        let (length, offset, matched) = (lengths.state(length_state)?, offsets.state(offset_state)?, matches.state(match_state)?);
        let code = u32::from(offset.symbol);
        let value = (1u64 << code) + bits.take(code);
        let match_length = MATCH_BASE[usize::from(matched.symbol)] + bits.take(MATCH_BITS[usize::from(matched.symbol)]) as usize;
        let literal_length = LITERAL_BASE[usize::from(length.symbol)] + bits.take(LITERAL_BITS[usize::from(length.symbol)]) as usize;
        if index + 1 < count {
            length_state = u64::from(length.base) + bits.take(u32::from(length.bits));
            match_state = u64::from(matched.base) + bits.take(u32::from(matched.bits));
            offset_state = u64::from(offset.base) + bits.take(u32::from(offset.bits));
        }
        if bits.overrun() {
            return None;
        }
        let (back, next) = offset_of(value, literal_length, repeats)?;
        repeats = next;
        let end = used.checked_add(literal_length).filter(|end| *end <= literals.len())?;
        out.extend_from_slice(&literals[used..end]);
        used = end;
        if back > window || back > out.len() as u64 || (out.len() - start) + match_length > limit {
            return None;
        }
        copy_match(out, back as usize, match_length);
    }
    if !bits.exhausted() {
        return None;
    }
    out.extend_from_slice(&literals[used..]);
    entropy.repeats = repeats;
    ((out.len() - start) <= limit).then_some(())
}

/// The compressed block `input`, decoded onto the end of `out` (everything of the frame so far, as far as the window goes back); `literals` is a buffer that is kept from one block to the next.
pub(super) fn decode(entropy: &mut Entropy, literals_buffer: &mut Vec<u8>, input: &[u8], out: &mut Vec<u8>, window: u64, limit: usize) -> Option<()> {
    let used = literals(entropy, literals_buffer, input, limit)?;
    sequences(entropy, literals_buffer, input.get(used..)?, out, window, limit)
}

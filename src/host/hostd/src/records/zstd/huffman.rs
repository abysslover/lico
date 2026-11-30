//! The Huffman codes of the literals of a zstd block (RFC 8878, 4.2): the description of a code (weights, written directly or as a table of finite state entropy), the table that decodes it,
//! and the streams of literals (one, or four that are decoded one after the other).

use super::bits::Backward;
use super::fse;

/// The longest code of a block: weights over this are not a code.
const MAX_BITS: u32 = 11;

/// A code, ready to decode: for every `bits` of the stream the symbol and how many of the bits are its code.
pub(super) struct Code {
    log: u32,
    table: Vec<(u8, u8)>,
}

/// The weights written as a table of finite state entropy and a stream of two interleaved states (the last symbol of the stream comes from the state that was not just updated).
fn fse_weights(data: &[u8]) -> Option<Vec<u8>> {
    let (table, used) = fse::read(data, 12, 6)?;
    let mut stream = Backward::new(data.get(used..)?)?;
    let mut first = table.state(stream.take(table.log))?;
    let mut second = table.state(stream.take(table.log))?;
    if stream.overrun() {
        return None;
    }
    let mut weights = Vec::with_capacity(256);
    loop {
        weights.push(first.symbol);
        first = table.state(u64::from(first.base) + stream.take(u32::from(first.bits)))?;
        if stream.overrun() {
            weights.push(second.symbol);
            break;
        }
        weights.push(second.symbol);
        second = table.state(u64::from(second.base) + stream.take(u32::from(second.bits)))?;
        if stream.overrun() {
            weights.push(first.symbol);
            break;
        }
        if weights.len() > 255 {
            return None;
        }
    }
    Some(weights)
}

/// The code described at the start of `data` and how many bytes the description takes.
pub(super) fn read(data: &[u8]) -> Option<(Code, usize)> {
    let head = usize::from(*data.first()?);
    let (mut weights, used) = if head >= 128 {
        let count = head - 127;
        let bytes = count.div_ceil(2);
        let packed = data.get(1..1 + bytes)?;
        let weights = (0..count).map(|i| if i % 2 == 0 { packed[i / 2] >> 4 } else { packed[i / 2] & 15 }).collect();
        (weights, 1 + bytes)
    } else {
        (fse_weights(data.get(1..1 + head)?)?, 1 + head)
    };
    // the weight of the last symbol is not written: the codes fill the table to the last slot
    let mut sum = 0u32;
    for &weight in &weights {
        if u32::from(weight) > MAX_BITS {
            return None;
        }
        if weight > 0 {
            sum += 1 << (weight - 1);
        }
    }
    if sum == 0 || weights.len() > 255 {
        return None;
    }
    let log = 32 - sum.leading_zeros();
    let rest = (1u32 << log) - sum;
    if log > MAX_BITS || !rest.is_power_of_two() {
        return None;
    }
    weights.push(rest.trailing_zeros() as u8 + 1);

    let mut start = [0usize; MAX_BITS as usize + 2];
    let mut count = [0usize; MAX_BITS as usize + 2];
    for &weight in &weights {
        count[usize::from(weight)] += 1;
    }
    let mut at = 0usize;
    for weight in 1..=log as usize {
        start[weight] = at;
        at += count[weight] << (weight - 1);
    }
    let mut table = vec![(0u8, 0u8); 1 << log];
    for (symbol, &weight) in weights.iter().enumerate() {
        if weight == 0 {
            continue;
        }
        let span = 1usize << (weight - 1);
        let slot = &mut start[usize::from(weight)];
        table[*slot..*slot + span].fill((symbol as u8, (log + 1 - u32::from(weight)) as u8));
        *slot += span;
    }
    Some((Code { log, table }, used))
}

impl Code {
    /// `count` symbols of one stream, appended to `out`; the stream must end with the last of them, to the bit.
    fn stream(&self, data: &[u8], count: usize, out: &mut Vec<u8>) -> Option<()> {
        let mut bits = Backward::new(data)?;
        for _ in 0..count {
            let (symbol, width) = self.table[bits.peek(self.log) as usize];
            bits.skip(u32::from(width));
            out.push(symbol);
        }
        (bits.exhausted()).then_some(())
    }

    /// The `size` literals of `data`: one stream, or four whose sizes (three of them) come first as 16 bits each.
    pub(super) fn decode(&self, data: &[u8], four: bool, size: usize, out: &mut Vec<u8>) -> Option<()> {
        out.clear();
        if !four {
            return self.stream(data, size, out);
        }
        let sizes = data.get(..6)?;
        let (a, b, c) = (usize::from(u16::from_le_bytes([sizes[0], sizes[1]])), usize::from(u16::from_le_bytes([sizes[2], sizes[3]])), usize::from(u16::from_le_bytes([sizes[4], sizes[5]])));
        let rest = &data[6..];
        let d = rest.len().checked_sub(a + b + c)?;
        let each = size.div_ceil(4);
        let last = size.checked_sub(3 * each)?;
        self.stream(rest.get(..a)?, each, out)?;
        self.stream(rest.get(a..a + b)?, each, out)?;
        self.stream(rest.get(a + b..a + b + c)?, each, out)?;
        self.stream(rest.get(a + b + c..a + b + c + d)?, last, out)
    }
}

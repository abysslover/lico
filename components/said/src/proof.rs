//! What a line carries to show, in a damaged store, whose it is and that its text is its own (`torn.rs`); nothing reads it in normal use. It is one number of two halves of 32 bits: the upper one is over the
//! handle of its conversation and the numbers of its row, the lower one over the text. It lies on the disk, so the sum is written out here (FNV-1a, 64 bits folded to 32) and never changes: that of std may.

use crate::Line;

/// The sum over nothing.
pub const START: u64 = 0xCBF2_9CE4_8422_2325;

/// The sum over what `sum` is over and `bytes` after it.
pub fn summed(sum: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(sum, |sum, byte| (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01B3))
}

pub fn folded(sum: u64) -> u32 {
    (sum >> 32) as u32 ^ sum as u32
}

pub fn of_handle(handle: &str) -> u32 {
    folded(summed(START, handle.as_bytes()))
}

/// Over the saying, the seq, the time, the person, the agents and how many bytes the text has.
fn of_numbers(numbers: [i64; 6]) -> u32 {
    folded(numbers.iter().fold(START, |sum, number| summed(sum, &number.to_le_bytes())))
}

pub fn of(handle: &str, line: &Line) -> i64 {
    let numbers = of_numbers([line.saying, line.seq, line.at, line.person.into(), line.between.into(), line.text.len() as i64]);
    (u64::from(of_handle(handle) ^ numbers) << 32 | u64::from(folded(summed(START, line.text.as_bytes())))) as i64
}

/// What `of_handle` is of the conversation of a line, when its numbers are as they were written. So every name that its conversation may have is compared with one number.
pub fn whose(proof: i64, numbers: [i64; 6]) -> u32 {
    (proof as u64 >> 32) as u32 ^ of_numbers(numbers)
}

#[cfg(test)]
#[path = "../../../tests/components/said/unit/proof__tests.rs"]
mod tests;

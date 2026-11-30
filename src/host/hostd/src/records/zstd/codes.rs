//! What the symbols of the sequences of a zstd block stand for (RFC 8878, 3.1.1.3.2.1.1): a literal length code and a match length code give a base and a number of extra bits to add to it.

/// The literal length codes 0 to 35: the base, and the bits that are read and added to it.
pub(super) const LITERAL_BASE: [usize; 36] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 40, 48, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536,
];
pub(super) const LITERAL_BITS: [u32; 36] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

/// The match length codes 0 to 52 (the least match is 3 bytes).
pub(super) const MATCH_BASE: [usize; 53] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027, 2051, 4099,
    8195, 16387, 32771, 65539,
];
pub(super) const MATCH_BITS: [u32; 53] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
];

/// The largest symbols of the three tables of a block, and the largest accuracy of each.
pub(super) const LITERAL_SYMBOLS: usize = 35;
pub(super) const OFFSET_SYMBOLS: usize = 31;
pub(super) const MATCH_SYMBOLS: usize = 52;
pub(super) const LITERAL_LOG: u32 = 9;
pub(super) const OFFSET_LOG: u32 = 8;
pub(super) const MATCH_LOG: u32 = 9;

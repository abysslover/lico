//! The tests of the parts of the decoder of zstd (`M25-P20`): the checksum against the ones the real program wrote, the tables against what they must add up to, and the two bit readers.
//! The decoder as a whole is tested against frames of the real program in `../zstd_tests.rs`.

use super::bits::{Backward, Forward};
use super::codes::{LITERAL_BASE, LITERAL_BITS, MATCH_BASE, MATCH_BITS};
use super::fse;
use super::xxh64::Xxh64;

/// The low 32 bits of the XXH64 that `zstd -C` writes at the end of a frame, for `(0..n).map(|i| (i * 7 + 3) as u8)` (n = 0, 1, 3, 4, 7, 8, 15, 31, 32, 33, 63, 64, 65, 100, 1000).
const WRITTEN: [(usize, u32); 15] = [
    (0, 0x51d8_e999),
    (1, 0xbc1f_4bb6),
    (3, 0x52e5_64c9),
    (4, 0x66ee_9fda),
    (7, 0x59ce_60d8),
    (8, 0xc6f9_0092),
    (15, 0x43cc_8e32),
    (31, 0xcc4a_6119),
    (32, 0xf790_fd97),
    (33, 0xba58_8784),
    (63, 0x31c7_493c),
    (64, 0xf6ee_b01f),
    (65, 0xb2bd_12f1),
    (100, 0x170f_e531),
    (1000, 0x33f1_a3fb),
];

fn input(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 + 3) as u8).collect()
}

#[test]
fn the_checksum_is_what_the_real_program_wrote_for_every_length_that_takes_another_path_and_for_any_split_of_the_input() {
    for (n, low) in WRITTEN {
        let data = input(n);
        let mut whole = Xxh64::new();
        whole.update(&data);
        assert_eq!(whole.digest() as u32, low, "{n} bytes");
        for step in [1usize, 3, 7, 31, 32, 33, 64] {
            let mut pieces = Xxh64::new();
            for piece in data.chunks(step) {
                pieces.update(piece);
            }
            assert_eq!(pieces.digest(), whole.digest(), "{n} bytes in pieces of {step}");
        }
    }
    let mut empty = Xxh64::new();
    empty.update(b"");
    assert_eq!(empty.digest(), 0xEF46_DB37_51D8_E999, "the XXH64 of nothing, as its authors give it");
    let mut abc = Xxh64::new();
    abc.update(b"abc");
    assert_eq!(abc.digest(), 0x44BC_2CF5_AD77_0999);
}

#[test]
fn the_default_tables_are_whole_and_the_codes_of_the_lengths_run_on_without_a_gap() {
    let (lengths, offsets, matches) = (fse::default_literal_lengths().unwrap(), fse::default_offsets().unwrap(), fse::default_match_lengths().unwrap());
    assert_eq!((lengths.states.len(), offsets.states.len(), matches.states.len()), (64, 32, 64));
    assert_eq!((lengths.log, offsets.log, matches.log), (6, 5, 6));
    let spread = |table: &fse::Table| {
        let mut states = vec![0usize; 64];
        for state in &table.states {
            states[usize::from(state.symbol)] += 1;
            assert!(usize::from(state.base) + (1usize << state.bits) <= table.states.len(), "a state stays inside the table");
        }
        states
    };
    let (l, o, m) = (spread(&lengths), spread(&offsets), spread(&matches));
    assert_eq!((l[0], l[1], l[2], l[13], l[25], l[35]), (4, 3, 2, 1, 3, 1), "states of each literal length symbol are its count");
    assert_eq!((o[0], o[6], o[9], o[24], o[28]), (1, 2, 1, 1, 1), "and of each offset symbol");
    assert_eq!((m[0], m[1], m[2], m[9], m[45], m[46], m[52]), (1, 4, 3, 1, 1, 1, 1), "and of each match length symbol");
    assert_eq!((l.iter().sum::<usize>(), o.iter().sum::<usize>(), m.iter().sum::<usize>()), (64, 32, 64));
    // the base of a code is the base before it and the most the bits before it can add
    for code in 1..LITERAL_BASE.len() {
        assert_eq!(LITERAL_BASE[code], LITERAL_BASE[code - 1] + (1usize << LITERAL_BITS[code - 1]), "literal length code {code}");
    }
    for code in 1..MATCH_BASE.len() {
        assert_eq!(MATCH_BASE[code], MATCH_BASE[code - 1] + (1usize << MATCH_BITS[code - 1]), "match length code {code}");
    }
    assert_eq!((LITERAL_BASE[35], LITERAL_BITS[35], MATCH_BASE[52], MATCH_BITS[52]), (65536, 16, 65539, 16));
}

#[test]
fn a_table_that_does_not_add_up_is_not_a_table() {
    assert!(fse::build(&[4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1], 6).is_some());
    assert!(fse::build(&[4, 3, 2], 6).is_none(), "counts that do not fill the table");
    assert!(fse::build(&[40, 40], 6).is_none(), "counts that overfill it");
    assert!(fse::build(&[-2, 66], 6).is_none(), "a count that is not one");
    assert!(fse::read(&[], 35, 9).is_none(), "nothing to read");
    assert!(fse::read(&[0x0F, 0xFF], 35, 9).is_none(), "an accuracy over the largest of the table");
}

#[test]
fn the_bits_are_read_from_the_first_up_and_from_the_last_down() {
    let mut forward = Forward::new(&[0b1010_0110, 0b0000_0001]);
    assert_eq!((forward.take(3), forward.take(4), forward.take(2)), (0b110, 0b0100, 0b11));
    assert_eq!(forward.bytes_used(), 2);
    assert!(!forward.overrun());
    forward.skip(8);
    assert!(forward.overrun() && forward.take(4) == 0, "past the end reads as zeros and is told");

    // 0b0001_0110 then 0b0000_0101 as the last byte: the end mark is the highest set bit of the last one, and ten bits lie under it
    let mut backward = Backward::new(&[0b0001_0110, 0b0000_0101]).unwrap();
    assert_eq!(backward.take(2), 0b01, "the bits under the mark, the high one first");
    assert_eq!(backward.take(4), 0b0001);
    assert_eq!(backward.take(2), 0b01, "and on into the byte before");
    assert!(!backward.exhausted());
    assert_eq!(backward.take(2), 0b10);
    assert!(backward.exhausted() && !backward.overrun(), "every bit taken, no more and no less");
    assert!(Backward::new(&[]).is_none() && Backward::new(&[1, 0]).is_none(), "a stream whose last byte is zero has no end mark");
    let mut short = Backward::new(&[0b0000_0001]).unwrap();
    assert_eq!(short.take(3), 0);
    assert!(short.overrun(), "more bits than the stream holds are told");
}

//! Blocks written by hand as RFC 8878 says, with a small encoder of the sequences (a search over the states of the predefined tables), for what the real `zstd` program does not make: a stream
//! that ends with bits left over, a repeat offset after a sequence with no literals, a match that reaches back over the window. The expected bytes are the format's, worked out by hand, and
//! the real program reads each of these frames to the same bytes, or refuses it as corrupt where this decoder does (checked when they were written), so they do not rest on this decoder being right.
//! The one exception is the match that reaches back over the window: the real program decodes it (it takes what its buffer holds), this decoder refuses it, because its memory is the window.

use std::io::{self, Read};

use super::codes::{LITERAL_BITS, MATCH_BITS};
use super::fse::{self, Table};
use super::Frames;
use crate::records::Refusal;

fn decode(frame: &[u8]) -> (io::Result<Vec<u8>>, Option<Refusal>) {
    let mut frames = Frames::new(frame, 1 << 20);
    let mut out = Vec::new();
    let result = frames.read_to_end(&mut out).map(|_| out);
    (result, frames.refusal())
}

/// A frame with a window of 1 KiB (no single segment, no size said, no checksum): `blocks` as `(last, kind, body)`, kind 0 raw, 2 compressed.
fn frame_of(blocks: &[(bool, u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x00];
    for (last, kind, body) in blocks {
        let header = ((body.len() as u32) << 3) | (kind << 1) | u32::from(*last);
        out.extend(&header.to_le_bytes()[..3]);
        out.extend(body);
    }
    out
}

/// The stream of values in the order they are read (each from its highest bit) with the end mark under which the first of them lies.
fn stream(read: &[(u64, u32)]) -> Vec<u8> {
    let mut bits = vec![true];
    for &(value, width) in read {
        for at in (0..width).rev() {
            bits.push(((value >> at) & 1) == 1);
        }
    }
    while bits.len() % 8 != 0 {
        bits.insert(0, false);
    }
    let mut bytes: Vec<u8> = bits.chunks(8).map(|byte| byte.iter().fold(0u8, |sum, bit| (sum << 1) | u8::from(*bit))).collect();
    bytes.reverse();
    bytes
}

/// The states of `table` that give `symbols` one after the other, each reachable from the one before by the bits that come with it.
fn chain(table: &Table, symbols: &[u8], from: Option<usize>) -> Option<Vec<usize>> {
    let Some((first, rest)) = symbols.split_first() else { return Some(Vec::new()) };
    for (state, entry) in table.states.iter().enumerate() {
        if entry.symbol != *first {
            continue;
        }
        if let Some(before) = from {
            let (base, reach) = (usize::from(table.states[before].base), 1usize << table.states[before].bits);
            if state < base || state >= base + reach {
                continue;
            }
        }
        if let Some(mut tail) = chain(table, rest, Some(state)) {
            tail.insert(0, state);
            return Some(tail);
        }
    }
    None
}

/// One sequence by its codes: the literal length code, the offset code and the value of its extra bits, the match length code (its extra bits are all zero here).
type Wanted = (u8, u8, u64, u8);

/// The sequences section of a block that uses the predefined tables, for `wanted`; `spare` is one bit that nothing reads, after the last.
fn sequences(wanted: &[Wanted], spare: Option<bool>) -> Vec<u8> {
    let (lengths, offsets, matches) = (fse::default_literal_lengths().unwrap(), fse::default_offsets().unwrap(), fse::default_match_lengths().unwrap());
    let states = |table: &Table, pick: fn(&Wanted) -> u8| chain(table, &wanted.iter().map(pick).collect::<Vec<_>>(), None).expect("states for these codes");
    let (length_states, offset_states, match_states) = (states(&lengths, |w| w.0), states(&offsets, |w| w.1), states(&matches, |w| w.3));
    let mut read = vec![(length_states[0] as u64, lengths.log), (offset_states[0] as u64, offsets.log), (match_states[0] as u64, matches.log)];
    for (index, (literals, offset, extra, matched)) in wanted.iter().enumerate() {
        read.push((*extra, u32::from(*offset)));
        read.push((0, MATCH_BITS[usize::from(*matched)]));
        read.push((0, LITERAL_BITS[usize::from(*literals)]));
        if index + 1 < wanted.len() {
            for (table, chosen) in [(&lengths, &length_states), (&matches, &match_states), (&offsets, &offset_states)] {
                let entry = table.states[chosen[index]];
                read.push(((chosen[index + 1] - usize::from(entry.base)) as u64, u32::from(entry.bits)));
            }
        }
    }
    if let Some(bit) = spare {
        read.push((u64::from(bit), 1));
    }
    let mut out = vec![wanted.len() as u8, 0x00];
    out.extend(stream(&read));
    out
}

/// A raw literals section of at most 31 bytes.
fn raw_literals(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![(bytes.len() as u8) << 3];
    out.extend(bytes);
    out
}

#[test]
fn a_repeat_offset_after_a_sequence_with_no_literals_is_the_first_one_less_one() {
    // "abcd", a match of 3 at offset 2 (the offsets are now 2, 1, 4), then a sequence with no literals whose offset value 3 means the first offset less one: 1
    let mut body = raw_literals(b"abcd");
    body.extend(sequences(&[(4, 2, 1, 0), (0, 1, 1, 0)], None));
    let (out, why) = decode(&frame_of(&[(true, 2, body)]));
    assert_eq!((out.unwrap(), why), (b"abcdcdcccc".to_vec(), None));
}

#[test]
fn a_sequence_stream_with_a_bit_that_nothing_reads_is_not_a_block_that_adds_up() {
    for spare in [false, true] {
        let mut body = raw_literals(b"abcd");
        body.extend(sequences(&[(4, 2, 1, 0), (0, 1, 1, 0)], Some(spare)));
        let (out, why) = decode(&frame_of(&[(true, 2, body)]));
        assert!(out.is_err() && why == Some(Refusal::Unreadable), "spare bit {spare}");
    }
}

#[test]
fn a_huffman_stream_with_a_bit_that_nothing_reads_is_not_a_block_that_adds_up() {
    // two symbols of one bit each (weights 1 and the implied 1), the stream 0 1 1 0 under its end mark, no sequences
    let block = |regenerated: u32| {
        let raw = 2 | (regenerated << 4) | (3 << 14); // compressed literals, one stream, the table of 2 bytes and the stream of 1 byte
        let mut body = raw.to_le_bytes()[..3].to_vec();
        body.extend([0x80, 0x10, 0x16, 0x00]);
        frame_of(&[(true, 2, body)])
    };
    let (out, why) = decode(&block(4));
    assert_eq!((out.unwrap(), why), (vec![0, 1, 1, 0], None));
    let (short, why) = decode(&block(3));
    assert!(short.is_err() && why == Some(Refusal::Unreadable), "three symbols out of a stream of four leave a bit");
}

#[test]
fn a_match_that_reaches_back_over_the_window_is_refused_and_one_inside_it_is_copied() {
    let history: Vec<u8> = (0..1024u32).map(|i| (i % 251) as u8).collect();
    let frame = |back: u64| {
        let value = back + 3; // an offset value over 3 is the offset plus three
        let code = 63 - value.leading_zeros() as u8;
        let mut body = raw_literals(b"");
        body.extend(sequences(&[(0, code, value - (1 << code), 0)], None));
        frame_of(&[(false, 0, history.clone()), (false, 0, history.clone()), (true, 2, body)])
    };
    let (inside, why) = decode(&frame(1000));
    let inside = inside.unwrap();
    assert!(why.is_none() && inside.len() == 2051 && inside[2048..] == inside[1048..1051], "the window is 1024 and the offset 1000");
    let (over, why) = decode(&frame(1500));
    assert!(over.is_err() && why == Some(Refusal::Unreadable), "the window is 1024 and the offset 1500, with the bytes there");
}

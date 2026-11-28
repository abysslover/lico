//! The tests of the reader of compressed records (`M25-P20`, `zstd.rs` and the choice of the file in `codex.rs`): records are compressed here by the encoder of the decoder's own crate (real
//! blocks) or written by hand as the format says (raw blocks, a skippable frame, a frame that wants a dictionary or a window that is too big, a checksum made by the system program once
//! and written down); never a file of the owner's.

use std::io::Read;
use std::path::PathBuf;

use ruzstd::encoding::{compress_to_vec, CompressionLevel};

use super::tests::{message, meta, put, said, ID};
use super::zstd::Frames;
use super::*;
use crate::handoff::Scratch;

/// `{"a":1}\n{"b":2}\n` as the system program writes it with `zstd -3 -C`: one frame with a checksum, the checksum being the last four bytes.
const WITH_CHECKSUM: [u8; 29] = [
    0x28, 0xb5, 0x2f, 0xfd, 0x04, 0x58, 0x81, 0x00, 0x00, 0x7b, 0x22, 0x61, 0x22, 0x3a, 0x31, 0x7d, 0x0a, 0x7b, 0x22, 0x62, 0x22, 0x3a, 0x32, 0x7d, 0x0a, 0x13, 0x47, 0x4c, 0x48,
];

/// The data as one frame of raw blocks: a single segment whose window is the content, no checksum.
pub(super) fn raw_frame(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0xa0];
    out.extend((data.len() as u32).to_le_bytes());
    let mut chunks = data.chunks(128 * 1024).peekable();
    if chunks.peek().is_none() {
        out.extend([1, 0, 0]);
    }
    while let Some(chunk) = chunks.next() {
        let header = ((chunk.len() as u32) << 3) | u32::from(chunks.peek().is_none());
        out.extend(&header.to_le_bytes()[..3]);
        out.extend(chunk);
    }
    out
}

/// A frame of real compressed blocks, as a record that Codex compressed is made of.
pub(super) fn real_frame(data: &[u8]) -> Vec<u8> {
    compress_to_vec(data, CompressionLevel::Fastest)
}

/// A skippable frame (magic `0x184D2A50`) that holds `payload`.
fn skippable(payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x50, 0x2a, 0x4d, 0x18];
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend(payload);
    out
}

/// A frame whose header names a dictionary (id 7), which the reader was not given.
pub(super) fn needs_a_dictionary() -> Vec<u8> {
    vec![0x28, 0xb5, 0x2f, 0xfd, 0x21, 0x07, 0x00, 0x01, 0x00, 0x00]
}

fn body(pairs: usize) -> Vec<u8> {
    let mut docs = vec![meta("0.167.0")];
    for k in 0..pairs {
        docs.push(message("user", "input_text", &format!("question number {k} about the old build"), "2026-11-01T10:00:00Z"));
        docs.push(message("assistant", "output_text", &format!("answer number {k} about the old build"), "2026-11-01T10:00:05Z"));
    }
    docs.iter().map(|d| format!("{d}\n")).collect::<String>().into_bytes()
}

fn packed_home(bytes: &[u8]) -> (Scratch, PathBuf) {
    let scratch = Scratch::new("records-zstd");
    put(&scratch.0, &format!("sessions/2026/09/01/rollout-2026-09-01T10-00-00-{ID}.jsonl.zst"), bytes);
    let home = scratch.0.clone();
    (scratch, home)
}

fn decoded(bytes: &[u8], limit: u64) -> (std::io::Result<Vec<u8>>, Option<Refusal>) {
    let mut frames = Frames::new(bytes, limit);
    let mut out = Vec::new();
    let outcome = frames.read_to_end(&mut out).map(|_| out);
    (outcome, frames.refusal())
}

#[test]
fn a_compressed_record_gives_the_same_conversation_as_the_plain_one_with_real_compressed_blocks() {
    let plain = body(2000);
    let packed = real_frame(&plain);
    assert!(packed.len() * 3 < plain.len(), "the blocks are really compressed: {} of {}", packed.len(), plain.len());
    let plain_home = Scratch::new("records-zstd-plain");
    put(&plain_home.0, &format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl"), &plain);
    let (_scratch, home) = packed_home(&packed);
    let (a, b) = (read("codex", &plain_home.0, ID, 1 << 20).unwrap(), read("codex", &home, ID, 1 << 20).unwrap());
    assert_eq!(a.said.len(), 4000);
    assert_eq!((&a.said, &a.versions, &a.folder, a.left_out, a.skipped), (&b.said, &b.versions, &b.folder, b.left_out, b.skipped));
    assert_eq!(said(&b)[0], (true, "question number 0 about the old build"));
    let raw = read("codex", &packed_home(&raw_frame(&plain)).1, ID, 1 << 20).unwrap();
    assert_eq!(raw.said, a.said, "a frame of raw blocks of 128 KiB each is read the same");
}

#[test]
fn every_frame_to_the_end_of_the_file_is_read_and_a_skippable_frame_is_passed() {
    let all = body(2);
    let cut = all.iter().position(|b| *b == b'\n').unwrap() + 1;
    let first_pair = all.iter().enumerate().filter(|(_, b)| **b == b'\n').nth(2).unwrap().0 + 1;
    let (head, middle, tail) = (&all[..cut], &all[cut..first_pair], &all[first_pair..]);
    let mut file = raw_frame(head);
    file.extend(skippable(b"not a part of the record"));
    file.extend(real_frame(middle));
    file.extend(skippable(&[]));
    file.extend(raw_frame(tail));
    assert_eq!(decoded(&file, 1 << 20).0.unwrap(), all, "the frames are joined as they are, with nothing between them");
    let found = read("codex", &packed_home(&file).1, ID, 1 << 20).unwrap();
    assert_eq!(said(&found).len(), 4, "the sayings of the later frames are not lost");
    assert_eq!(said(&found)[3], (false, "answer number 1 about the old build"));
    let mut skipped_only = skippable(b"abc");
    skipped_only.extend(skippable(b"def"));
    assert_eq!(decoded(&skipped_only, 1 << 20).1, Some(Refusal::Unreadable), "a file of skippable frames only holds no record");
    let mut cut_skip = raw_frame(&all);
    cut_skip.extend(&skippable(b"0123456789")[..12]);
    assert_eq!(decoded(&cut_skip, 1 << 20).1, Some(Refusal::Unreadable), "a skippable frame that is cut off is not the end");
}

#[test]
fn a_window_over_the_bound_and_a_dictionary_are_a_compressed_record_that_lico_does_not_decode() {
    let big = vec![b' '; 9 << 20];
    let refused = read("codex", &packed_home(&raw_frame(&big)).1, ID, 1 << 20).unwrap_err();
    assert_eq!((&refused, refused.code()), (&Refusal::Compressed, "record_compressed"), "a window of 9 MiB");
    let exact = vec![b' '; 8 << 20];
    assert!(matches!(read("codex", &packed_home(&raw_frame(&exact)).1, ID, 1 << 20), Err(Refusal::UnknownVersion { .. })), "a window of exactly 8 MiB is decoded (and holds no record)");
    assert_eq!(read("codex", &packed_home(&needs_a_dictionary()).1, ID, 1 << 20).unwrap_err(), Refusal::Compressed);
    assert_eq!(Refusal::Compressed.words(), "a compressed record that Lico does not decode");
}

#[test]
fn a_file_that_is_not_one_whole_compressed_record_is_unreadable_and_never_a_shorter_record() {
    let packed = real_frame(&body(300));
    let home = |bytes: &[u8]| packed_home(bytes);
    assert_eq!(read("codex", &home(&packed).1, ID, 1 << 20).unwrap().said.len(), 600);
    for (what, bytes) in [
        ("plain text", b"this is not a compressed record at all".to_vec()),
        ("empty", Vec::new()),
        ("cut in the middle", packed[..packed.len() / 2].to_vec()),
        ("cut in the header", packed[..3].to_vec()),
        ("bytes after the last frame", [packed.clone(), b"trailing bytes".to_vec()].concat()),
    ] {
        assert_eq!(read("codex", &home(&bytes).1, ID, 1 << 20).unwrap_err(), Refusal::Unreadable, "{what}");
    }
    let (good, why) = decoded(&WITH_CHECKSUM, 1 << 20);
    assert_eq!((good.unwrap(), why), (b"{\"a\":1}\n{\"b\":2}\n".to_vec(), None), "a checksum that is right");
    let mut wrong = WITH_CHECKSUM;
    wrong[28] ^= 1;
    let (bad, why) = decoded(&wrong, 1 << 20);
    assert!(bad.is_err() && why == Some(Refusal::Unreadable), "a checksum that is wrong is not read as if it were right");
    let mut again = Frames::new(&wrong[..], 1 << 20);
    let (mut sink, mut more) = (Vec::new(), [0u8; 4]);
    assert!(again.read_to_end(&mut sink).is_err() && again.read(&mut more).is_err(), "after a failure the stream does not end quietly");
}

#[test]
fn the_decoded_bytes_are_bounded_at_the_byte_and_not_only_the_compressed_ones() {
    let plain = body(400);
    let packed = real_frame(&plain);
    let size = plain.len() as u64;
    assert!((packed.len() as u64) < size / 3);
    let (out, why) = decoded(&packed, size);
    assert_eq!((out.unwrap().len() as u64, why), (size, None), "a record of exactly the bound is read whole");
    let (out, why) = decoded(&packed, size - 1);
    assert!(out.is_err() && why == Some(Refusal::TooLarge), "one byte over is not an end");
    let (_scratch, home) = packed_home(&packed);
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, size).unwrap().said.len(), 800);
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, size - 1).unwrap_err(), Refusal::TooLarge, "decoded longer than the bound, though the file is short");
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, packed.len() as u64 - 1).unwrap_err(), Refusal::TooLarge, "the file itself longer than the bound");
}

#[test]
fn a_plain_file_and_the_compressed_one_of_the_same_name_are_one_record_and_the_plain_one_is_it() {
    let scratch = Scratch::new("records-zstd-pair");
    let name = format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl");
    put(&scratch.0, &name, &body(1));
    put(&scratch.0, &format!("{name}.zst"), b"not even a frame: the plain file is the record");
    let found = read("codex", &scratch.0, ID, 1 << 20).unwrap();
    assert_eq!(said(&found)[0], (true, "question number 0 about the old build"));
    let elsewhere = Scratch::new("records-zstd-two-places");
    put(&elsewhere.0, &name, &body(1));
    put(&elsewhere.0, &format!("sessions/2026/09/01/rollout-2026-09-01T10-00-00-{ID}.jsonl.zst"), &real_frame(&body(1)));
    assert_eq!(read("codex", &elsewhere.0, ID, 1 << 20).unwrap_err(), Refusal::Ambiguous, "two places are not one record");
    let two = Scratch::new("records-zstd-two-packed");
    put(&two.0, &format!("{name}.zst"), &real_frame(&body(1)));
    put(&two.0, &format!("sessions/2026/09/01/rollout-2026-09-01T10-00-00-{ID}.jsonl.zst"), &real_frame(&body(1)));
    assert_eq!(read("codex", &two.0, ID, 1 << 20).unwrap_err(), Refusal::Ambiguous);
}

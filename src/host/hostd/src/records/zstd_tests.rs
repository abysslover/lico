//! The tests of the reading of compressed records that are about the records (`M25-P20`; the decoder alone is tested in the component `lico-zstd`, which holds the frames of the real `zstd` program).
//! What stays here: the record read from a compressed file is the conversation of the plain one, the choice of the file in `codex.rs`, what a refusal of the decoder becomes for a record, and the
//! SHA-256 of what each frame decodes to (the hash lives in `conv_archive` until it is a component). Never a file of the owner's.

use std::io::Read;
use std::path::PathBuf;

use lico_zstd::testing::{fixture, made_of, needs_a_dictionary, raw_frame, skippable, FIXTURES, MANIFEST};
use lico_zstd::Frames;

use super::tests::{message, meta, put, said, ID};
use super::*;
use crate::conv_archive::sha256::hex_of;
use crate::handoff::Scratch;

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

fn decoded(bytes: &[u8], limit: u64) -> (std::io::Result<Vec<u8>>, Option<lico_zstd::Fault>) {
    let mut frames = Frames::new(bytes, limit);
    let mut out = Vec::new();
    let outcome = frames.read_to_end(&mut out).map(|_| out);
    (outcome, frames.fault())
}

#[test]
fn every_frame_that_the_real_program_made_decodes_to_the_sha256_it_was_made_from() {
    let mut checked = 0;
    for line in MANIFEST.lines() {
        let name = line.split(' ').next().unwrap();
        if matches!(name, "window_16m" | "window_128m" | "with_dictionary") {
            continue;
        }
        let (len, sha) = made_of(name);
        let out = decoded(fixture(name), 64 << 20).0.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!((out.len(), hex_of(&out)), (len, sha), "{name}");
        checked += 1;
    }
    assert_eq!(checked, 22, "a fixture that is not decoded here is not tested");
    assert_eq!(FIXTURES.len(), MANIFEST.lines().count(), "the files and the manifest agree");
}

#[test]
fn a_record_that_the_real_program_compressed_gives_the_same_conversation_as_the_plain_one() {
    let plain = body(2000);
    let packed = fixture("codex_2000");
    assert!(packed.len() * 8 < plain.len(), "the blocks are really compressed: {} of {}", packed.len(), plain.len());
    let plain_home = Scratch::new("records-zstd-plain");
    put(&plain_home.0, &format!("sessions/2026/11/01/rollout-2026-11-01T10-00-00-{ID}.jsonl"), &plain);
    let (_scratch, home) = packed_home(packed);
    let (a, b) = (read("codex", &plain_home.0, ID, 1 << 20).unwrap(), read("codex", &home, ID, 1 << 20).unwrap());
    assert_eq!(a.said.len(), 4000);
    assert_eq!((&a.said, &a.versions, &a.folder, a.left_out, a.skipped), (&b.said, &b.versions, &b.folder, b.left_out, b.skipped));
    assert_eq!(said(&b)[0], (true, "question number 0 about the old build"));
    let raw = read("codex", &packed_home(&raw_frame(&plain)).1, ID, 1 << 20).unwrap();
    assert_eq!(raw.said, a.said, "a frame of raw blocks of 128 KiB each is read the same");
}

#[test]
fn a_record_of_several_frames_with_skippable_frames_between_keeps_the_sayings_of_every_frame() {
    let (a, b, c) = (fixture("codex_part_a"), fixture("codex_part_b"), fixture("codex_part_c"));
    let mut file = a.to_vec();
    file.extend(skippable(b"not a part of the record"));
    file.extend(b);
    file.extend(skippable(&[]));
    file.extend(c);
    let found = read("codex", &packed_home(&file).1, ID, 1 << 20).unwrap();
    assert_eq!(said(&found).len(), 4, "the sayings of the later frames are not lost");
    assert_eq!(said(&found)[3], (false, "answer number 1 about the old build"));
}

#[test]
fn a_window_over_the_bound_and_a_dictionary_are_a_compressed_record_that_lico_does_not_decode() {
    let big = vec![b' '; 9 << 20];
    let refused = read("codex", &packed_home(&raw_frame(&big)).1, ID, 1 << 20).unwrap_err();
    assert_eq!((&refused, refused.code()), (&Refusal::Compressed, "record_compressed"), "a window of 9 MiB");
    let exact = vec![b' '; 8 << 20];
    assert!(matches!(read("codex", &packed_home(&raw_frame(&exact)).1, ID, 1 << 20), Err(Refusal::UnknownVersion { .. })), "a window of exactly 8 MiB is decoded (and holds no record)");
    assert_eq!(read("codex", &packed_home(&needs_a_dictionary()).1, ID, 1 << 20).unwrap_err(), Refusal::Compressed);
    for (name, what) in [("window_16m", "12 MiB in one segment"), ("window_128m", "a window of 128 MiB"), ("with_dictionary", "a dictionary made by the real program")] {
        assert_eq!(read("codex", &packed_home(fixture(name)).1, ID, 1 << 20).unwrap_err(), Refusal::Compressed, "{what}");
    }
    assert_eq!(Refusal::Compressed.words(), "a compressed record that Lico does not decode");
}

#[test]
fn a_file_that_is_not_one_whole_compressed_record_is_unreadable_and_never_a_shorter_record() {
    let packed = fixture("codex_400");
    let home = |bytes: &[u8]| packed_home(bytes);
    assert_eq!(read("codex", &home(packed).1, ID, 1 << 20).unwrap().said.len(), 800);
    for (what, bytes) in [
        ("plain text", b"this is not a compressed record at all".to_vec()),
        ("empty", Vec::new()),
        ("cut in the middle", packed[..packed.len() / 2].to_vec()),
        ("cut in the header", packed[..3].to_vec()),
        ("cut in the checksum", packed[..packed.len() - 2].to_vec()),
        ("bytes after the last frame", [packed.to_vec(), b"trailing bytes".to_vec()].concat()),
    ] {
        assert_eq!(read("codex", &home(&bytes).1, ID, 1 << 20).unwrap_err(), Refusal::Unreadable, "{what}");
    }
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
    put(&elsewhere.0, &format!("sessions/2026/09/01/rollout-2026-09-01T10-00-00-{ID}.jsonl.zst"), fixture("codex_one"));
    assert_eq!(read("codex", &elsewhere.0, ID, 1 << 20).unwrap_err(), Refusal::Ambiguous, "two places are not one record");
    let two = Scratch::new("records-zstd-two-packed");
    put(&two.0, &format!("{name}.zst"), fixture("codex_one"));
    put(&two.0, &format!("sessions/2026/09/01/rollout-2026-09-01T10-00-00-{ID}.jsonl.zst"), fixture("codex_one"));
    assert_eq!(read("codex", &two.0, ID, 1 << 20).unwrap_err(), Refusal::Ambiguous);
}

#[test]
fn a_record_that_decodes_longer_than_the_bound_is_too_large_though_the_file_is_short() {
    let packed = fixture("codex_400");
    let size = made_of("codex_400").0 as u64;
    let (_scratch, home) = packed_home(packed);
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, size).unwrap().said.len(), 800);
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, size - 1).unwrap_err(), Refusal::TooLarge, "decoded longer than the bound, though the file is short");
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, packed.len() as u64 - 1).unwrap_err(), Refusal::TooLarge, "the file itself longer than the bound");
}

#[test]
fn the_adapter_that_opens_a_tab_bounds_the_decoded_bytes_of_a_compressed_record_and_refuses_the_rest_by_name() {
    let (scratch, _) = packed_home(fixture("codex_400"));
    assert_eq!(read_codex_bounded(&scratch.0, ID, 1 << 20, 150_362).unwrap_err(), Refusal::TooLarge, "the record decodes to 150,363 bytes: one more than the bound");
    let found = read_codex_bounded(&scratch.0, ID, 1 << 20, 150_363).unwrap();
    assert_eq!(found.said.len(), 800, "and the bound itself is read whole");
    assert_eq!(read_codex_bounded(&scratch.0, "not an id", 1 << 20, 1 << 20).unwrap_err(), Refusal::NotFound);
}

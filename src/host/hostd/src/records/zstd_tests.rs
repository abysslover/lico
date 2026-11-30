//! The tests of the reader of compressed records (`M25-P20`, `zstd/` and the choice of the file in `codex.rs`). The frames are made by the real `zstd` program (`tests/fixtures/zstd/make.py`,
//! at several levels, with and without a checksum, with the size known and not known), and each is decoded here and compared with the bytes it was made from by their length and their SHA-256,
//! which the generator computed on its own side; a few frames are written by hand as the format says (raw blocks, a skippable frame, a window that is too big). Never a file of the owner's.

use std::io::Read;
use std::path::PathBuf;

use super::tests::{message, meta, put, said, ID};
use super::zstd::Frames;
use super::*;
use crate::conv_archive::sha256::hex_of;
use crate::handoff::Scratch;

macro_rules! fixtures {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../../../../tests/fixtures/zstd/", $name, ".zst")) as &[u8])),*]
    };
}

const FIXTURES: &[(&str, &[u8])] = fixtures![
    "codex_2000", "codex_400", "codex_one", "codex_part_a", "codex_part_b", "codex_part_c", "lines_1", "lines_19", "lines_3", "lines_3_nocheck", "lines_3_stream", "lines_9", "lines_fast5", "mixed_3",
    "noise_20k", "period7_210k", "run_300k", "tiny_10", "tiny_100", "tiny_1000", "trim_6m", "window_128m", "window_16m", "window_8m", "with_dictionary",
];
const MANIFEST: &str = include_str!("../../../../../tests/fixtures/zstd/manifest.txt");

/// `{"a":1}\n{"b":2}\n` as the system program writes it with `zstd -3 -C`: one frame with a checksum, the checksum being the last four bytes.
const WITH_CHECKSUM: [u8; 29] = [
    0x28, 0xb5, 0x2f, 0xfd, 0x04, 0x58, 0x81, 0x00, 0x00, 0x7b, 0x22, 0x61, 0x22, 0x3a, 0x31, 0x7d, 0x0a, 0x7b, 0x22, 0x62, 0x22, 0x3a, 0x32, 0x7d, 0x0a, 0x13, 0x47, 0x4c, 0x48,
];

/// The frames of the real program with this name.
pub(super) fn fixture(name: &str) -> &'static [u8] {
    FIXTURES.iter().find(|(known, _)| *known == name).map(|(_, bytes)| *bytes).unwrap_or_else(|| panic!("no fixture {name}"))
}

/// What the generator says the frames of `name` decode to: the length and the SHA-256 in hexadecimal.
fn made_of(name: &str) -> (usize, String) {
    let line = MANIFEST.lines().find(|line| line.split(' ').next() == Some(name)).unwrap_or_else(|| panic!("no line for {name}"));
    let mut parts = line.split(' ').skip(1);
    (parts.next().unwrap().parse().unwrap(), parts.next().unwrap().to_string())
}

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
fn every_frame_that_the_real_program_made_decodes_to_the_bytes_it_was_made_from() {
    let mut checked = 0;
    for line in MANIFEST.lines() {
        let name = line.split(' ').next().unwrap();
        if matches!(name, "window_16m" | "window_128m" | "with_dictionary") {
            continue;
        }
        let (len, sha) = made_of(name);
        let (out, why) = decoded(fixture(name), 64 << 20);
        let out = out.unwrap_or_else(|error| panic!("{name}: {error} ({why:?})"));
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
fn every_frame_to_the_end_of_the_file_is_read_and_a_skippable_frame_is_passed() {
    let (a, b, c) = (fixture("codex_part_a"), fixture("codex_part_b"), fixture("codex_part_c"));
    let mut file = a.to_vec();
    file.extend(skippable(b"not a part of the record"));
    file.extend(b);
    file.extend(skippable(&[]));
    file.extend(c);
    let joined = decoded(&file, 1 << 20).0.unwrap();
    assert_eq!(joined.len(), made_of("codex_part_a").0 + made_of("codex_part_b").0 + made_of("codex_part_c").0, "the frames are joined as they are, with nothing between them");
    assert_eq!(joined.split(|b| *b == b'\n').filter(|line| !line.is_empty()).count(), 5);
    let found = read("codex", &packed_home(&file).1, ID, 1 << 20).unwrap();
    assert_eq!(said(&found).len(), 4, "the sayings of the later frames are not lost");
    assert_eq!(said(&found)[3], (false, "answer number 1 about the old build"));
    let mut skipped_only = skippable(b"abc");
    skipped_only.extend(skippable(b"def"));
    assert_eq!(decoded(&skipped_only, 1 << 20).1, Some(Refusal::Unreadable), "a file of skippable frames only holds no record");
    let mut cut_skip = raw_frame(&body(2));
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
    // a frame that says another size than it decodes to (no checksum in it, so the size is all that tells): never read as if it were whole
    for (what, delta) in [("a size over what it holds", 1i64), ("a size under what it holds", -1)] {
        let mut frame = raw_frame(b"{\"a\":1}\n{\"b\":2}\n");
        let said = i64::from(u32::from_le_bytes(frame[5..9].try_into().unwrap())) + delta;
        frame[5..9].copy_from_slice(&u32::try_from(said).unwrap().to_le_bytes());
        let (read_back, why) = decoded(&frame, 1 << 20);
        assert!(read_back.is_err() && why == Some(Refusal::Unreadable), "{what}");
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
fn a_frame_cut_anywhere_is_an_error_and_a_byte_changed_anywhere_is_an_error_or_the_same_bytes() {
    let name = "lines_3";
    let (frame, (len, sha)) = (fixture(name), made_of(name));
    for cut in (0..frame.len()).step_by(frame.len() / 80 + 1) {
        let (out, why) = decoded(&frame[..cut], 1 << 20);
        assert!(out.is_err() && why == Some(Refusal::Unreadable), "cut at {cut} of {}", frame.len());
    }
    for at in (0..frame.len()).step_by(frame.len() / 150 + 1) {
        let mut changed = frame.to_vec();
        changed[at] ^= 0x10;
        if let (Ok(out), _) = decoded(&changed, 1 << 20) {
            assert_eq!((out.len(), hex_of(&out)), (len, sha.clone()), "a change at {at} gave other bytes and no error");
        }
    }
}

#[test]
fn what_is_not_a_frame_that_makes_sense_is_refused_and_never_a_panic_or_a_hang() {
    for name in ["lines_3_nocheck", "mixed_3", "lines_19", "lines_fast5", "tiny_1000", "codex_one"] {
        let frame = fixture(name);
        for at in (0..frame.len()).step_by(frame.len() / 120 + 1) {
            for flip in [0x01u8, 0x80, 0xFF] {
                let mut changed = frame.to_vec();
                changed[at] ^= flip;
                let (out, why) = decoded(&changed, 1 << 20);
                if out.is_err() {
                    assert!(matches!(why, Some(Refusal::Unreadable | Refusal::Compressed | Refusal::TooLarge)) || why.is_none(), "{name} {at}");
                }
            }
        }
    }
}

#[test]
fn the_decoded_bytes_are_bounded_at_the_byte_and_not_only_the_compressed_ones() {
    let packed = fixture("codex_400");
    let size = made_of("codex_400").0 as u64;
    assert!((packed.len() as u64) < size / 3);
    let (out, why) = decoded(packed, size);
    assert_eq!((out.unwrap().len() as u64, why), (size, None), "a record of exactly the bound is read whole");
    let (out, why) = decoded(packed, size - 1);
    assert!(out.is_err() && why == Some(Refusal::TooLarge), "one byte over is not an end");
    let (_scratch, home) = packed_home(packed);
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, size).unwrap().said.len(), 800);
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, size - 1).unwrap_err(), Refusal::TooLarge, "decoded longer than the bound, though the file is short");
    assert_eq!(codex::read_bounded(&home, ID, 1 << 20, packed.len() as u64 - 1).unwrap_err(), Refusal::TooLarge, "the file itself longer than the bound");
}

#[test]
fn the_memory_is_the_window_and_a_little_more_whatever_the_size_of_the_record() {
    let mut frames = Frames::new(fixture("trim_6m"), 64 << 20);
    let mut buffer = vec![0u8; 64 << 10];
    let (mut total, mut most) = (0usize, 0usize);
    loop {
        let n = frames.read(&mut buffer).unwrap();
        if n == 0 {
            break;
        }
        total += n;
        most = most.max(frames.held());
    }
    assert_eq!(total, 6_000_000);
    assert!(most < 3 << 20, "6 MB decoded in a window of 128 KiB held {most} bytes");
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
fn the_adapter_that_opens_a_tab_bounds_the_decoded_bytes_of_a_compressed_record_and_refuses_the_rest_by_name() {
    let (scratch, _) = packed_home(fixture("codex_400"));
    assert_eq!(read_codex_bounded(&scratch.0, ID, 1 << 20, 150_362).unwrap_err(), Refusal::TooLarge, "the record decodes to 150,363 bytes: one more than the bound");
    let found = read_codex_bounded(&scratch.0, ID, 1 << 20, 150_363).unwrap();
    assert_eq!(found.said.len(), 800, "and the bound itself is read whole");
    assert_eq!(read_codex_bounded(&scratch.0, "not an id", 1 << 20, 1 << 20).unwrap_err(), Refusal::NotFound);
}

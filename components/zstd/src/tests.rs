//! The tests of the decoder alone (`M25-P20`, moved here with the component): the frames are made by the real `zstd` program (`make-zstd-fixtures`, at several levels, with and without a checksum, with
//! the size known and not known) and decoded here; the length of what comes out is the manifest's, and the bytes are held against the frame's own checksum and against the plain decode of the
//! same frame. The SHA-256 of each is checked by the host's test (`records/zstd_tests.rs`), where the hash lives until it is a component. A few frames are written by hand as the format says.

use std::io::Read;

use crate::testing::{fixture, made_of, needs_a_dictionary, raw_frame, skippable, FIXTURES, MANIFEST, WITH_CHECKSUM};
use crate::{Fault, Frames};

fn decoded(bytes: &[u8], limit: u64) -> (std::io::Result<Vec<u8>>, Option<Fault>) {
    let mut frames = Frames::new(bytes, limit);
    let mut out = Vec::new();
    let outcome = frames.read_to_end(&mut out).map(|_| out);
    (outcome, frames.fault())
}

#[test]
fn every_frame_that_the_real_program_made_decodes_to_the_length_it_was_made_from() {
    let mut checked = 0;
    for line in MANIFEST.lines() {
        let name = line.split(' ').next().unwrap();
        if matches!(name, "window_16m" | "window_128m" | "with_dictionary") {
            continue;
        }
        let (out, why) = decoded(fixture(name), 64 << 20);
        let out = out.unwrap_or_else(|error| panic!("{name}: {error} ({why:?})"));
        assert_eq!(out.len(), made_of(name).0, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 22, "a fixture that is not decoded here is not tested");
    assert_eq!(FIXTURES.len(), MANIFEST.lines().count(), "the files and the manifest agree");
}

#[test]
fn every_frame_to_the_end_of_the_stream_is_read_and_a_skippable_frame_is_passed() {
    let (a, b, c) = (fixture("codex_part_a"), fixture("codex_part_b"), fixture("codex_part_c"));
    let mut file = a.to_vec();
    file.extend(skippable(b"not a part of the record"));
    file.extend(b);
    file.extend(skippable(&[]));
    file.extend(c);
    let joined = decoded(&file, 1 << 20).0.unwrap();
    assert_eq!(joined.len(), made_of("codex_part_a").0 + made_of("codex_part_b").0 + made_of("codex_part_c").0, "the frames are joined as they are, with nothing between them");
    assert_eq!(joined.split(|b| *b == b'\n').filter(|line| !line.is_empty()).count(), 5);
    let mut skipped_only = skippable(b"abc");
    skipped_only.extend(skippable(b"def"));
    assert_eq!(decoded(&skipped_only, 1 << 20).1, Some(Fault::Unreadable), "a file of skippable frames only holds no record");
    let mut cut_skip = raw_frame(b"{\"a\":1}\n");
    cut_skip.extend(&skippable(b"0123456789")[..12]);
    assert_eq!(decoded(&cut_skip, 1 << 20).1, Some(Fault::Unreadable), "a skippable frame that is cut off is not the end");
}

#[test]
fn a_window_over_the_bound_and_a_dictionary_are_unsupported_and_a_window_of_exactly_the_bound_is_decoded() {
    let big = vec![b' '; 9 << 20];
    assert_eq!(decoded(&raw_frame(&big), 64 << 20).1, Some(Fault::Unsupported), "a window of 9 MiB");
    let exact = vec![b' '; 8 << 20];
    assert!(decoded(&raw_frame(&exact), 64 << 20).0.is_ok(), "a window of exactly 8 MiB is decoded");
    assert_eq!(decoded(&needs_a_dictionary(), 1 << 20).1, Some(Fault::Unsupported));
    for (name, what) in [("window_16m", "12 MiB in one segment"), ("window_128m", "a window of 128 MiB"), ("with_dictionary", "a dictionary made by the real program")] {
        assert_eq!(decoded(fixture(name), 1 << 20).1, Some(Fault::Unsupported), "{what}");
    }
    assert_eq!(Fault::Unsupported.words(), "a compressed record that Lico does not decode");
}

#[test]
fn a_stream_that_is_not_one_whole_frame_sequence_is_unreadable_and_never_a_shorter_one() {
    let packed = fixture("codex_400");
    assert_eq!(decoded(packed, 1 << 20).0.unwrap().len(), made_of("codex_400").0);
    for (what, bytes) in [
        ("plain text", b"this is not a compressed record at all".to_vec()),
        ("empty", Vec::new()),
        ("cut in the middle", packed[..packed.len() / 2].to_vec()),
        ("cut in the header", packed[..3].to_vec()),
        ("cut in the checksum", packed[..packed.len() - 2].to_vec()),
        ("bytes after the last frame", [packed.to_vec(), b"trailing bytes".to_vec()].concat()),
    ] {
        assert_eq!(decoded(&bytes, 1 << 20).1, Some(Fault::Unreadable), "{what}");
    }
    // a frame that says another size than it decodes to (no checksum in it, so the size is all that tells): never read as if it were whole
    for (what, delta) in [("a size over what it holds", 1i64), ("a size under what it holds", -1)] {
        let mut frame = raw_frame(b"{\"a\":1}\n{\"b\":2}\n");
        let said = i64::from(u32::from_le_bytes(frame[5..9].try_into().unwrap())) + delta;
        frame[5..9].copy_from_slice(&u32::try_from(said).unwrap().to_le_bytes());
        let (read_back, why) = decoded(&frame, 1 << 20);
        assert!(read_back.is_err() && why == Some(Fault::Unreadable), "{what}");
    }
    let (good, why) = decoded(&WITH_CHECKSUM, 1 << 20);
    assert_eq!((good.unwrap(), why), (b"{\"a\":1}\n{\"b\":2}\n".to_vec(), None), "a checksum that is right");
    let mut wrong = WITH_CHECKSUM;
    wrong[28] ^= 1;
    let (bad, why) = decoded(&wrong, 1 << 20);
    assert!(bad.is_err() && why == Some(Fault::Unreadable), "a checksum that is wrong is not read as if it were right");
    let mut again = Frames::new(&wrong[..], 1 << 20);
    let (mut sink, mut more) = (Vec::new(), [0u8; 4]);
    assert!(again.read_to_end(&mut sink).is_err() && again.read(&mut more).is_err(), "after a failure the stream does not end quietly");
}

#[test]
fn a_frame_cut_anywhere_is_an_error_and_a_byte_changed_anywhere_is_an_error_or_the_same_bytes() {
    let frame = fixture("lines_3");
    let plain = decoded(frame, 1 << 20).0.unwrap();
    assert_eq!(plain.len(), made_of("lines_3").0);
    for cut in (0..frame.len()).step_by(frame.len() / 80 + 1) {
        let (out, why) = decoded(&frame[..cut], 1 << 20);
        assert!(out.is_err() && why == Some(Fault::Unreadable), "cut at {cut} of {}", frame.len());
    }
    for at in (0..frame.len()).step_by(frame.len() / 150 + 1) {
        let mut changed = frame.to_vec();
        changed[at] ^= 0x10;
        if let (Ok(out), _) = decoded(&changed, 1 << 20) {
            assert_eq!(out, plain, "a change at {at} gave other bytes and no error");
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
                    assert!(matches!(why, Some(Fault::Unreadable | Fault::Unsupported | Fault::TooLarge)) || why.is_none(), "{name} {at}");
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
    assert!(out.is_err() && why == Some(Fault::TooLarge), "one byte over is not an end");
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

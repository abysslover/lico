//! The contract of `lico-zstd` (SPEC.md): what a user of the component may rely on, through the public names only.

use std::io::Read;

use lico_zstd::testing::{fixture, made_of, raw_frame};
use lico_zstd::{Fault, Frames};

fn read_all(bytes: &[u8], limit: u64) -> (std::io::Result<Vec<u8>>, Option<Fault>) {
    let mut frames = Frames::new(bytes, limit);
    let mut out = Vec::new();
    let outcome = frames.read_to_end(&mut out).map(|_| out);
    (outcome, frames.fault())
}

#[test]
fn a_stream_ends_in_one_of_three_ways_and_the_fault_names_the_failure() {
    let (ok, none) = read_all(fixture("codex_400"), 1 << 20);
    assert_eq!((ok.unwrap().len(), none), (made_of("codex_400").0, None));
    assert_eq!(read_all(b"not zstd", 1 << 20).1, Some(Fault::Unreadable));
    assert_eq!(read_all(fixture("with_dictionary"), 1 << 20).1, Some(Fault::Unsupported));
    assert_eq!(read_all(&raw_frame(b"0123456789"), 5).1, Some(Fault::TooLarge));
}

#[test]
fn the_error_of_a_failed_stream_is_invalid_data_with_the_words_of_the_fault() {
    for (bytes, fault) in [(b"not zstd".to_vec(), Fault::Unreadable), (fixture("with_dictionary").to_vec(), Fault::Unsupported), (raw_frame(b"0123456789"), Fault::TooLarge)] {
        let (outcome, why) = read_all(&bytes, if fault == Fault::TooLarge { 5 } else { 1 << 20 });
        let error = outcome.unwrap_err();
        assert_eq!((error.kind(), error.to_string(), why), (std::io::ErrorKind::InvalidData, fault.words().to_string(), Some(fault)));
    }
}

#[test]
fn the_helpers_for_tests_agree_with_the_manifest() {
    assert_eq!(lico_zstd::testing::FIXTURES.len(), lico_zstd::testing::MANIFEST.lines().count());
    assert_eq!(read_all(&raw_frame(b"abc"), 10).0.unwrap(), b"abc");
}

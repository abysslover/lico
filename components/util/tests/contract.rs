//! The contract of `lico-util`: one test per public name and per invariant of `SPEC.md`. It uses the public names only.

use lico_util::base64::{base64_decode, base64_encode};
use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};
use lico_util::heap::trim_heap;
use lico_util::hex::{hex, unhex};
use lico_util::knob::{millis_from, shortened};
use lico_util::random::random_hex;
use lico_util::sha256::{hex_of, Sha256};
use lico_util::shape::{dropped, refused_char, valid_path_shape, valid_provider_session, MAX_PATH};
use lico_util::size::size_text;
use lico_util::synthetic::{payload, realistic_line, text_line};
use lico_util::time::{civil, parse_iso8601_ts, utc_offset};
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

fn bytes_of(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 131 + 7) as u8).collect()
}

#[test]
fn base64_matches_the_vectors_of_rfc_4648() {
    for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
        assert_eq!(base64_encode(plain.as_bytes()), coded);
        assert_eq!(base64_decode(coded).as_deref(), Some(plain.as_bytes()));
    }
}

#[test]
fn base64_round_trips_every_length_and_refuses_what_is_not_base64() {
    for n in 0..=300 {
        let b = bytes_of(n);
        assert_eq!(base64_decode(&base64_encode(&b)), Some(b), "length {n}");
    }
    let all: Vec<u8> = (0..=255).collect();
    assert_eq!(base64_decode(&base64_encode(&all)), Some(all));
    for refused in ["Zg", "Zg=", "Z!==", "====", "Zh==", "Zm9v\n", "Zm9 v", "Zm9vYg=a"] {
        assert_eq!(base64_decode(refused), None, "{refused:?}");
    }
}

#[test]
fn hex_is_lower_case_and_round_trips_every_byte() {
    let all: Vec<u8> = (0..=255).collect();
    let text = hex(&all);
    assert_eq!(text.len(), 512);
    assert!(text.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    assert_eq!(unhex(&text), Some(all));
    assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    assert_eq!(unhex(""), Some(Vec::new()));
}

#[test]
fn unhex_refuses_an_odd_length_upper_case_and_anything_else() {
    for refused in ["a", "abc", "AB", "0g", "zz", " 0", "0x"] {
        assert_eq!(unhex(refused), None, "{refused:?}");
    }
}

#[test]
fn the_knob_only_shortens() {
    assert_eq!(millis_from(Some("300"), 100, 2_000), 300);
    assert_eq!(millis_from(Some(" 300 "), 100, 2_000), 300);
    for raw in [None, Some(""), Some("fast"), Some("-5"), Some("1.5"), Some("99"), Some("2001")] {
        assert_eq!(millis_from(raw, 100, 2_000), 2_000, "{raw:?}");
    }
    assert_eq!(shortened("LICO_UTIL_CONTRACT_NOBODY_SETS_THIS", Duration::from_millis(100), Duration::from_secs(2)), Duration::from_secs(2));
}

#[test]
fn random_hex_is_twice_as_long_as_its_bytes_in_lower_case_hex_and_differs_between_calls() {
    for n in [0usize, 1, 8, 16, 32] {
        let a = random_hex(n);
        assert_eq!(a.len(), 2 * n);
        assert!(a.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)), "{a}");
    }
    assert_ne!(random_hex(16), random_hex(16), "2^-128 of a coincidence");
}

#[test]
fn the_size_text_has_a_tenth_of_a_unit_rounded_half_up() {
    for (bytes, text) in [(0, "0 B"), (1, "1 B"), (1023, "1023 B"), (1024, "1.0 KiB"), (1536, "1.5 KiB"), (1_000_000, "976.6 KiB"), (1_048_064, "1023.5 KiB"), (1_048_575, "1.0 MiB"), (1_048_576, "1.0 MiB"), (5 << 20, "5.0 MiB"), (1_610_612_736, "1536.0 MiB")] {
        assert_eq!(size_text(bytes), text, "{bytes}");
    }
}

#[test]
fn a_path_shape_is_refused_when_empty_too_long_or_hiding_something() {
    assert!(valid_path_shape("/work/a b/한글"));
    assert!(valid_path_shape(&"a".repeat(MAX_PATH)));
    assert!(!valid_path_shape(&"a".repeat(MAX_PATH + 1)));
    assert!(valid_path_shape(&"한".repeat(MAX_PATH)), "characters are counted, not bytes");
    assert!(!valid_path_shape(""));
    for hidden in ["a\nb", "a\tb", "a\u{0}b", "a\u{202e}b", "a\u{200b}b", "a\u{feff}b", "a\u{2028}b", "a\u{e0041}b", "a\u{7f}b"] {
        assert!(!valid_path_shape(hidden), "{hidden:?}");
    }
    assert!(valid_path_shape("a\u{200d}b") && valid_path_shape("a\u{200c}b"), "the joiner and the non-joiner stay");
}

#[test]
fn a_session_id_is_a_plain_name_and_never_a_path() {
    for id in ["", "..", "../secret", "-work-api/../../secret", "a/b", "a\\b", "-leading", ".", "a.b", "a b", "a\nb", "\u{e9}", &"a".repeat(65)] {
        assert!(!valid_provider_session(id), "{id:?}");
    }
    for id in ["a", "A-b_9", "0f8f6a1e-5c2b-4d3a-9e7f-123456789abc", &"a".repeat(64)] {
        assert!(valid_provider_session(id), "{id:?}");
    }
}

#[test]
fn the_dropped_list_has_the_edges_it_always_had() {
    for code in [0u32, 8, 0x0b, 0x0c, 0x0e, 0x1f, 0x7f, 0x9f, 0x061c, 0x200b, 0x200e, 0x200f, 0x2028, 0x2029, 0x202a, 0x202e, 0x2060, 0x2064, 0x2066, 0x2069, 0xfeff, 0xe0000, 0xe007f] {
        assert!(dropped(code), "{code:#x}");
    }
    for code in [9u32, 10, 13, 0x20, 0x7e, 0xa0, 0x200c, 0x200d, 0x2065, 0xe0080, 0x41] {
        assert!(!dropped(code), "{code:#x}");
    }
    assert!(refused_char('\t') && refused_char('\n'), "a tab and a line feed are controls: refused in a name though not dropped from text");
}

#[test]
fn the_synthetic_makers_are_deterministic_and_of_the_asked_size() {
    assert_eq!(payload(5, 100), payload(5, 100));
    assert_ne!(payload(5, 100), payload(6, 100));
    assert_eq!(payload(5, 100).len(), 100);
    assert_eq!(payload(5, 0).len(), 0);
    assert_eq!(text_line(3, 80), text_line(3, 80));
    assert!(text_line(3, 80).len() <= 80 && realistic_line(3, 80).len() <= 80);
}

#[test]
fn trimming_the_heap_changes_no_data() {
    let kept = bytes_of(1 << 20);
    let copy = kept.clone();
    trim_heap();
    assert_eq!(kept, copy);
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lico-util-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_link_is_not_followed_at_the_last_name_and_a_pipe_with_no_writer_is_not_waited_for() {
    assert_eq!(O_NONBLOCK, 0o4000);
    assert_eq!(O_NOFOLLOW, if cfg!(target_arch = "x86_64") { 0o400000 } else { 0o100000 }, "the value of this architecture");
    let dir = scratch("flags");
    let (file, link, pipe) = (dir.join("file"), dir.join("link"), dir.join("pipe"));
    std::fs::write(&file, b"x").unwrap();
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert!(std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(&file).is_ok(), "a file opens as before");
    let refused = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(&link).unwrap_err();
    assert_eq!(refused.raw_os_error(), Some(40), "a link is refused with ELOOP: {refused}");
    assert!(std::fs::OpenOptions::new().read(true).open(&link).is_ok(), "the same link opens without the flag");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    // a read open of a pipe that has no writer would wait for one; with the flag it returns at once
    assert!(std::fs::OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(&pipe).is_ok());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn one_instant_has_one_second_whatever_way_the_text_writes_it() {
    assert_eq!(parse_iso8601_ts("1970-01-01T00:00:01Z"), Some(1));
    assert_eq!(parse_iso8601_ts("2026-11-12T00:00:00.000000+00:00"), Some(1_794_441_600));
    assert_eq!(parse_iso8601_ts("2026-11-12T09:00:00+09:00"), Some(1_794_441_600), "an offset moves the time of day back to UTC");
    for same in ["2026-11-12T00:00:00Z", "2026-11-12T00:00:00z", "2026-11-12t00:00:00Z", "2026-11-12 00:00:00Z", "2026-11-12T00:00:00", "  2026-11-12T00:00:00Z \n", "2026-11-12T00:00:00.999Z", "2026-11-12T09:00:00+0900", "2026-11-12T09:00:00+09", "2026-11-11T15:00:00-09:00", "2026-11-12T00:00:00.5+00:00"] {
        assert_eq!(parse_iso8601_ts(same), Some(1_794_441_600), "{same:?}");
    }
    assert_eq!(parse_iso8601_ts("2026-11-12T00:00:60Z"), Some(1_794_441_660), "a leap second is read as it is");
    assert_eq!(parse_iso8601_ts("2024-02-29T12:00:00Z"), Some(1_709_208_000), "a leap day");
    assert_eq!(parse_iso8601_ts("2000-03-01T00:00:00Z"), Some(951_868_800), "the century that is a leap year");
}

#[test]
fn a_text_that_is_no_time_or_not_after_1970_has_none() {
    for refused in [
        "", "2026-11-12", "2026-11-12T00:00", "not a time", "2026/11/12T00:00:00Z", "2026-11-12X00:00:00Z", "2026-11-12T00-00-00Z",
        "2026-13-12T00:00:00Z", "2026-00-12T00:00:00Z", "2026-11-32T00:00:00Z", "2026-11-00T00:00:00Z",
        "2026-11-12T24:00:00Z", "2026-11-12T00:60:00Z", "2026-11-12T00:00:61Z",
        "2026-11-12T00:00:00+24:00", "2026-11-12T00:00:00+09:60", "2026-11-12T00:00:00+9", "2026-11-12T00:00:00+09000", "2026-11-12T00:00:00X", "2026-11-12T00:00:00 Z",
        "1970-01-01T00:00:00Z", "1969-12-31T23:59:59Z", "1970-01-01T09:00:00+09:00",
    ] {
        assert_eq!(parse_iso8601_ts(refused), None, "{refused:?}");
    }
}

#[test]
fn a_unix_time_is_a_calendar_time_with_the_offset_the_system_gave_and_before_1970_as_well() {
    let at = |secs, offset| {
        let c = civil(secs, offset);
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute, c.second)
    };
    assert_eq!(at(0, 0), "1970-01-01 00:00:00");
    assert_eq!(at(-1, 0), "1969-12-31 23:59:59");
    assert_eq!(at(1_000_000_000, 0), "2001-09-09 01:46:40");
    assert_eq!(at(951_782_400, 0), "2000-02-29 00:00:00", "a leap day in a century year that is one");
    assert_eq!(at(951_868_800, 0), "2000-03-01 00:00:00");
    assert_eq!(at(4_107_542_400, 0), "2100-03-01 00:00:00", "and 2100 has none");
    assert_eq!(at(0, 9 * 3600), "1970-01-01 09:00:00");
    assert_eq!(at(86_399, 1), "1970-01-02 00:00:00");
    assert_eq!(at(0, -(5 * 3600 + 1800)), "1969-12-31 18:30:00");
}

#[test]
fn the_calendar_of_a_time_read_back_as_text_is_the_same_time() {
    // `civil` and `parse_iso8601_ts` are written apart: a time shown as text with its offset must be read as the very second it came from
    let offsets = [(0, "+00:00"), (9 * 3600, "+09:00"), (-(5 * 3600 + 1800), "-05:30")];
    let mut times: Vec<i64> = (0..400).map(|i| 1 + i * 10_268_857).collect();
    times.extend([86_399, 86_400, 86_401, 951_782_399, 951_782_400, 951_868_799, 951_868_800, 4_107_542_399, 4_107_542_400]);
    for secs in times {
        for (offset, text) in offsets {
            let c = civil(secs, offset);
            let shown = format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{text}", c.year, c.month, c.day, c.hour, c.minute, c.second);
            assert_eq!(parse_iso8601_ts(&shown), Some(secs as u64), "{secs} shown as {shown}");
        }
    }
}

#[test]
fn the_offset_the_system_has_is_a_number_of_seconds_within_a_day_of_utc_and_the_same_on_a_second_ask() {
    // the zone of the machine is not asserted: only that the answer is a usable offset
    for secs in [0, 1_000_000_000, 1_794_441_600, 4_107_542_400] {
        let offset = utc_offset(secs);
        assert!(offset.abs() < 86_400, "{secs}: {offset}");
        assert_eq!(utc_offset(secs), offset, "{secs}: a second ask gives the same offset");
    }
}

#[test]
fn the_sha256_is_the_published_vectors_and_the_same_in_any_pieces() {
    assert_eq!(hex_of(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hex_of(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    let whole = vec![b'a'; 1_000_000];
    for cut in [1, 63, 64, 65, 4096, 999_999] {
        let mut hash = Sha256::new();
        whole.chunks(cut).for_each(|piece| hash.update(piece));
        assert_eq!(hash.finish_hex(), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0", "pieces of {cut}");
    }
}

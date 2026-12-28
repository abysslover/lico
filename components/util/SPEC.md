# lico-util 0.0.6 - specification

Written in M28-P01 (the small shared leaves; the plan is `doc/plans/202612/20261210/20261210_09_M28-P01_shared_leaves_plan.md`) from the code as it stood in the host: every function here is the host's own, moved without a change of behaviour. The `#[allow(dead_code)]` lines the host kept on four of them are gone (a public function of a library needs none).

## Purpose

Small pure functions that several parts of Lico share and that need nothing of the host. It owns no state, no file, no socket and no policy. It is the place the later cuts (the search cluster, the board family, the bots tree, the records) take these from, so that none of them copies one or depends on the host for it.

## API

| Name | Meaning |
|---|---|
| `base64::base64_encode(&[u8]) -> String`, `base64::base64_decode(&str) -> Option<Vec<u8>>` | standard base64 with `=` padding; the decoder refuses anything that is not canonical |
| `hex::hex(&[u8]) -> String`, `hex::unhex(&str) -> Option<Vec<u8>>` | lower-case hexadecimal text of bytes, and back (upper case, an odd length or another character is `None`) |
| `knob::millis_from(Option<&str>, floor, default) -> u64`, `knob::shortened(name, floor, default) -> Duration` | a cadence a test may shorten through an environment variable: a value outside `floor..=default` is ignored |
| `random::random_hex(bytes) -> String` | `2 * bytes` lower-case hex characters read from `/dev/urandom` |
| `sha256::Sha256::{new, update, finish_hex}`, `sha256::hex_of(&[u8]) -> String` | a SHA-256 (FIPS 180-4) of bytes given in pieces of any size, as 64 lower-case hex characters (added in 0.0.6, M33-P44, moved down from `lico-archive`, because the program that works on other computers needs it too) |
| `size::size_text(bytes) -> String` | `4 B`, `4.0 KiB`, `1.5 MiB` |
| `shape::MAX_PATH`, `shape::dropped(u32) -> bool`, `shape::refused_char(char) -> bool`, `shape::valid_path_shape(&str) -> bool` | the shape of a name or folder path and the list of code points removed from provider text |
| `shape::valid_provider_session(&str) -> bool` | the shape of the id a program (Claude, Codex, agy) gave its session: letters, digits, `-` and `_`, 1 to 64 bytes, no leading `-` (added in 0.0.2, M28-P05c, moved down from the host's `provider_record`) |
| `flags::{O_NOFOLLOW, O_NONBLOCK}` | the two `open` flags of Linux that the readers of files use to refuse a link at the last name and not to wait for a pipe; the value of `O_NOFOLLOW` is different on x86_64 and aarch64 and any other architecture is a compile error (added in 0.0.3, M28-P05d, moved down from the host's `provider_record`, where twelve modules that had nothing to do with Claude's record took them from) |
| `time::parse_iso8601_ts(&str) -> Option<u64>` | the time of an ISO 8601 text (`Z`, `+hh:mm`, `+hhmm`, `+hh`, an optional fraction, `T`, `t` or a space between date and time) as seconds since the epoch; `None` for what is not one and for a time not after 1970 (added in 0.0.4, M28-P05e, moved down from the host's `quota`, which the reader of what was said also needs) |
| `time::civil(i64, i64) -> time::Civil` | the calendar date and time (`year`, `month`, `day`, `hour`, `minute`, `second`) of a unix time shown with an offset east of UTC, for any time the arithmetic holds, before 1970 too (added in 0.0.5, M28-P06b, moved down from the host's `transfer`, where nine places of the host and five files of the window took it) |
| `time::utc_offset(i64) -> i64` | the seconds east of UTC the system's local time has at that moment; 0 when the system cannot say (the one C function of the crate, `localtime_r`, with the glibc `struct tm` private to it; added in 0.0.5 with `civil`) |
| `heap::trim_heap()` | asks the C allocator to give free pages back |
| `synthetic::{payload, text_line, realistic_line}` | deterministic makers of test data from a sequence number; production code does not import them |

The public names are exactly these.

## Invariants

- **I1** `base64_decode(base64_encode(b)) == Some(b)` for every byte string; `base64_decode` is `None` for a text that is not canonical base64 (wrong length, a character outside the alphabet, bits left over in the last group).
- **I2** `unhex(hex(b)) == Some(b)`; `hex` writes lower case only and `unhex` reads lower case only.
- **I3** `millis_from` never returns a value above `default` or below `floor` unless it is `default`; an unreadable value is `default`.
- **I4** `random_hex(n)` is `2n` hex characters from the system source, and panics only if the source cannot be read.
- **I4b** `Sha256` gives the published vectors, and the same digest however the bytes are cut into pieces.
- **I5** `size_text` rounds half up to one decimal and writes MiB from 1,024 KiB (a value that rounds to 1,024.0 KiB is written as MiB).
- **I6** `valid_path_shape` is false for the empty text, for more than `MAX_PATH` characters (characters, not bytes), and for any control character or character `dropped` names; U+200C and U+200D stay.
- **I6b** `valid_provider_session` is false for the empty text, for more than 64 bytes, for a leading `-`, and for any byte that is not an ASCII letter, digit, `-` or `_` (so `..`, a slash, a dot, a space, a line break and every non-ASCII character are refused: an id is never a path).
- **I6c** `O_NOFOLLOW` makes the open of a link fail with `ELOOP` and leaves the open of a file alone; `O_NONBLOCK` makes the open of a pipe with no writer return at once.
- **I6d** `parse_iso8601_ts` gives the same second for the same instant written with `Z`, with an offset of any of the three forms or with a fraction (the fraction is dropped, not rounded); it is `None` for a text of another shape, a month outside 1..12, a day outside 1..31, an hour over 23, a minute over 59, a second over 60, an offset of 24 hours or more or with a minute over 59, and for an instant at or before 1970-01-01T00:00:00Z. A second of 60 is read as it is. A day is not checked against its month.
- **I6e** `civil(secs, offset)` is the calendar of `secs + offset` (2000 is a leap year, 2100 is not; one second before the epoch is 1969-12-31 23:59:59) and is the inverse of `parse_iso8601_ts`: a time shown as text with its offset is read back as the same second; `utc_offset` is the system's offset at that moment, a whole number of seconds of less than a day, and 0 when `localtime_r` gives none; neither reads a file or the environment of Lico (the zone of the process is the system's).
- **I7** `trim_heap` changes no data and does nothing off Linux with glibc.
- **I8** the synthetic makers are a pure function of their arguments; the standard text workload is the one every earlier measurement used (its three test lines pin it).

## Errors

None cross the boundary: `Option` for the decoders, a panic only for an unreadable system source.

## Dependencies

The standard library only (`depends = []`, `external = []`).

## Versioning

Adding a function or a constant is a patch (0.0.2 added `valid_provider_session`, 0.0.3 the `flags`, 0.0.4 the `time` parser, 0.0.5 `civil` and `utc_offset`, 0.0.6 `sha256`). Changing what a function returns for an input it already accepted is a minor and needs the owner's word. The host pins the version in its manifest.

## Contract tests

`tests/contract.rs`, one per public name and per invariant above, using the public names only; the two tests of the knob and the two of the synthetic workload moved here with their code (`src/knob.rs`, `src/synthetic.rs`).

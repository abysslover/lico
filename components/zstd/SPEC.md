# lico-zstd 0.0.1: the specification

**Purpose.** Decode the zstd frames (RFC 8878) of a byte stream, one after the other, to the end, bounded in decoded bytes and in memory, and name by a `Fault` what it cannot or will not decode. It owns no file, no path, no record format and no type of the host. Written for the compressed records of Codex (`.jsonl.zst`); the owner's answer to card OD-177 was a decoder of our own with no new dependency.

## Public API

| Name | Meaning |
|---|---|
| `Frames::new(source: impl Read, limit: u64)` | A `Read` of the decoded bytes of every frame of `source`; the byte after `limit` decoded bytes is a failure, never a quiet end. |
| `Frames::fault(&self) -> Option<Fault>` | Why the stream failed, when the reason has a name (the `io::Error` is `InvalidData` with the words of the fault). |
| `Fault::{Unreadable, Unsupported, TooLarge}` | `Unreadable`: no zstd, cut off, a size or a checksum that is not right, a block that does not add up, bytes after the last frame that are no frame, a file with no frame or with skippable frames only. `Unsupported`: a frame that needs a dictionary or a window over 8 MiB. `TooLarge`: more decoded bytes than the limit. |
| `Fault::words()` | The fault in words (the text of the `io::Error`). |
| feature `testing`: `fixture`, `made_of`, `FIXTURES`, `MANIFEST`, `raw_frame`, `skippable`, `needs_a_dictionary`, `WITH_CHECKSUM` | The frames of the real `zstd` program (`fixtures/`, made by `make-zstd-fixtures`) and builders of frames by hand. Never in the production build. |

## Invariants

- Every frame to the end of the stream is read; a skippable frame is passed; stopping at the first frame would lose history silently.
- A frame cut anywhere, a byte changed anywhere, or a size/checksum that is wrong is an error or the same bytes, never a panic, a hang or a shorter record. After a failure the stream stays failed.
- Decoded bytes are counted as they come: a stream of exactly `limit` bytes is read whole, one byte more is `TooLarge`.
- Memory is the window (at most 8 MiB; the largest measured is 2 MiB) and a megabyte beyond it, whatever the size of the stream.

## Dependencies

None (std only). The host maps `Fault` to its own `Refusal` in one place.

## Versioning

A change of what decodes, of a bound, or of a name is a new version; the host pins `=0.0.1`.

## Tests

`src/tests.rs` (the decoder against the real program's frames and by-hand frames), `src/hand_tests.rs` and `src/parts_tests.rs` (blocks written by hand as the format says; the bit readers, the codes and the checksum), `tests/contract.rs` (the three ways a stream ends, the error, the helpers). The SHA-256 of each fixture is checked by the host's test until the hash is a component.

# M28-P05 Plan: The Zstd Decoder Of The Records Becomes A Component (`lico-zstd`); The Rest Of `records` Is Surveyed

- Status: done (2026-12-11, report 1.0.0; the milestone is approved by the owner's words of 2026-12-10; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (1.0.1: all steps done; 1.0.0: the first plan)
- Branch: `phase/M28-P05-zstd-component`, stacked on `phase/M28-P04a-drift-check`
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P04 (`lico-bots 0.0.1`), M28-P04a (the drift check)
- Version of the program: raised by one patch (0.9.48) in the last step; the component starts at `lico-zstd 0.0.1`

## What this phase is for

The milestone row says "the records (the first cut that needs ports)". The survey below shows that `records` is two things of very different shape: a self-contained decoder (`records/zstd/`, 1,371 lines with its tests) and the readers of the three programs' records (`mod.rs`, `claude.rs`, `codex.rs`, `agy.rs`, `window.rs`, `until.rs`, `versions.rs`, `check.rs`), which reach into five other host modules. This phase cuts the first, whose only edge is a three-value error, and leaves the second to the survey's findings for P05b. One component per phase, smallest and lowest first.

## SEEN IN CODE (2026-12-11)

- `records/zstd/` (`mod.rs`, `frame.rs`, `block.rs`, `fse.rs`, `huffman.rs`, `bits.rs`, `codes.rs`, `xxh64.rs`, `hand_tests.rs`, `parts_tests.rs`) imports from the host exactly one thing: `crate::records::Refusal`, and uses three of its values: `Unreadable`, `Compressed` (a window over the bound, a dictionary) and `TooLarge`. No other `crate::` edge, no thread, no file, no socket.
- Its users: `records/codex.rs` (`Frames`, to choose and read `.jsonl.zst`), `records/mod.rs` (`compressed_stream`, which `chats/index.rs`, `chats/turns.rs` and `chats/seed.rs` call), and the tests that read the frames of the real `zstd` program (`records::fixture` 12 uses, `records::raw_frame` 2).
- `records/zstd_tests.rs` (290 lines) mixes decoder tests (the real program's frames decode to the bytes they were made from, skippable frames, a cut frame is an error, a changed byte is an error or the same bytes, the decoded bytes are bounded, the memory is the window) with record tests (`packed_home`, a plain and a compressed file of one name are one record, the adapter bounds a tab).
- The fixtures live in `tests/fixtures/zstd/` (made by `make.py` from the real `zstd` program; `tests/testmap.toml` declares the glob; `tests/test_chats_compressed_codex.py` reads them too).
- The rest of `records` (production edges): `agy_store` (layout, read_page, store_path, Limits, Refused), `provider_record` (locate, next_line_at, Fault, Line, valid_provider_session, MAX_LINE, O_NOFOLLOW, O_NONBLOCK), `chats` (Sayings, list_size, clean_title), `codex` (clip, sanitize), `leads`. Sixteen host files name `records::`.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Decode the zstd frames of a stream, one after the other, bounded in decoded bytes and in memory, and name by a `Fault` what it cannot or will not decode. It owns no file, no path, no record format and no host type. |
| Public API (PROPOSED names, bodies SEEN) | `Frames::new(source, limit)` (a `Read` of the decoded bytes; ends with an `io::Error`, never a quiet end, when the source is cut, is no zstd, needs more than the window or exceeds `limit`); `Frames::fault() -> Option<Fault>` (was `refusal()`); `enum Fault { Unreadable, Unsupported, TooLarge }` (`Unsupported` is what the host calls `Refusal::Compressed`). |
| Testing helpers (feature `testing`) | `fixture(name)` (the real program's frames), `raw_frame(data)`, so that the host tests that need a compressed record keep working. |
| Invariants and errors | Bytes out are bytes that the frames hold, never a shorter record; a frame cut anywhere or a byte changed anywhere is an error or the same bytes, never a panic or a hang; decoded bytes are bounded at the byte; memory is the window and a little more. Errors leave as `io::Error`, the reason as `Fault`. |
| Dependencies | None (std only). The host maps `Fault` to `Refusal` in one place (`Unreadable` to `Unreadable`, `Unsupported` to `Compressed`, `TooLarge` to `TooLarge`). |
| Versioning | A change of what decodes or of the bounds is a minor change of the component; the host pins `=0.0.1`. |
| Contract tests | one for `Frames::new` (the three kinds of end), one for `fault()` on each of the three values, one for the bound, one for the `testing` helpers. |
| Pattern | A value enum instead of the host's `Refusal`: the component names its own faults and the host translates (an error mapping at the boundary, no trait needed). |

## Steps

1. [x] S1 Create `components/zstd/` (`Cargo.toml` with `[package.metadata.lico]`, `SPEC.md` from the table above); move `records/zstd/*` verbatim with the decoder-only tests (`hand_tests`, `parts_tests`, and the decoder tests of `zstd_tests.rs`); replace `Refusal` by `Fault` by prefix; `src/testing.rs` holds `fixture` and `raw_frame`.
2. [x] S2 The host: `records/mod.rs` drops `mod zstd`, maps `Fault` to `Refusal` once; `codex.rs`, `compressed_stream`, and the chats tests call `lico_zstd::...`; `tests/testmap.toml` lines of the moved module deleted; `tests/test_selection.py` gets the component in the `Cargo.lock` set.
3. [x] S3 Record the receipt (`cargo xtask test lico-zstd --record`), check, graph, verify.
4. [x] S4 Measure as in P01 to P04 (cold host test build, host edit, tests with none lost, release size) and survey the rest of `records` for P05b: which edges are ports, which are moves of the lower module first (`provider_record` and `agy_store` are candidates to become components before `records` can).
5. [x] S5 Raise the patch (0.9.48) in the three Cargo.toml files, `Cargo.lock`, `README.md`, the two tests that pin it, `spec/versioning.md`, `spec/host-gui.md`; CHANGELOG with the measure; the report; the milestone row.

## Acceptance

- The component builds and tests alone; its tests are the decoder tests moved, none lost (the count before and after is in the report).
- The host's tests, including `tests/test_chats_compressed_codex.py`, are green; the number of tests in the whole suite is the same or higher.
- Cold host test build is not larger than before (1,286 MiB); the release program is built and linked at 0.9.48.
- `drift check` was run and its lines are in the report.

## Personal data and security

The decoder reads untrusted bytes (the programs' own files). Its bounds (decoded bytes, window, memory) are the security property; they are pinned by the moved tests and the contract tests. No secret, no network, no path.

## Manual inspection

No screen changes. The check is the real run: a Chats list over the compressed Codex records of this machine (`lico records chats`, before and after, the same numbers).

## Risks, said to the owner

- The mapping `Fault` to `Refusal` is the only behaviour-adjacent line; it is one function with a test for each value.
- The survey in S4 may show that the readers of `records` need `provider_record` and `agy_store` to be components first; then P05b is those, and the order of P05 to P07 changes (reported, not decided silently).

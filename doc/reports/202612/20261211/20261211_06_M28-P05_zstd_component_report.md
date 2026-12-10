# M28-P05 Report: The Zstd Decoder Of The Records Is A Component (`lico-zstd`), The Readers Are Surveyed

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_06_M28-P05_zstd_component_plan.md](../../../plans/202612/20261211/20261211_06_M28-P05_zstd_component_plan.md) (1.0.1)
- Branch: `phase/M28-P05-zstd-component`, stacked on `phase/M28-P04a-drift-check`
- Program version: 0.9.48

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/zstd/` (`lico-zstd 0.0.1`, std only): `Frames`, `Fault`, the decoder files moved verbatim, `SPEC.md`, `src/testing.rs` (feature `testing`), `src/tests.rs` (the decoder tests), `tests/contract.rs` (3 tests). The 25 fixtures of the real `zstd` program moved to `components/zstd/fixtures/` (the references in tests, the testmap and `make.py` were updated). |
| S2 the host | `records/codex.rs`, `records/window.rs` and `compressed_stream` name `lico_zstd::...`; one `impl From<lico_zstd::Fault> for Refusal` is the only meeting point (`Unreadable`, `Unsupported` is `Compressed`, `TooLarge`). `records/zstd_tests.rs` keeps the tests about records. |
| S3 receipt | `cargo xtask test lico-zstd --record`: 19 passed; `check`, `graph`, `verify` clean. |
| S4 measure and survey | Below. |
| S5 version | 0.9.48 in the three packages, `Cargo.lock`, README, the two tests that pin it, `spec/versioning.md`, `spec/host-gui.md`, CHANGELOG. |

## Measured (one run each, said as it is)

| | Before (P04) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,286 MiB | 1,259 MiB (277 MiB under the bound of 1,536) |
| Build after a host edit | about 894 MiB | about 885 MiB |
| Build after a window edit | about 727 MiB | about 726 MiB |
| Tests | 2,439 | 2,447 (926 + 1,209 + 117 + 106 + 55 + 15 + 19) |
| Release program | 15,429,648 bytes | 15,439,280 bytes (+0.06 percent), 8 warnings as before |
| `lico-zstd` alone | | build and tests 0.6 s warm, 169 MiB |

None lost: 8 tests (hand-written blocks, bit readers, codes, checksum) moved whole; 4 decoder-only tests moved whole (one of them left its record half in the host); 3 tests that mixed decoder and record were split in two; 3 contract tests are new.

## The survey of the rest of `records` (for P05b)

Production edges of `records` (not tests): `provider_record` (`locate`, `next_line_at`, `Fault`, `Line`, `valid_provider_session`, `MAX_LINE`, `O_NOFOLLOW`, `O_NONBLOCK`), `agy_store` (`layout`, `read_page`, `store_path`, `Limits`, `Refused`), `chats` (`Sayings`, `list_size`, `clean_title`), `codex` (`clip`, `sanitize`), `leads`. Sixteen host files name `records::`. So the readers cannot become a component before the lower modules do: `provider_record` (477 lines) and `agy_store` (about 1,300) are the candidates to go first, then `Sayings` (in `chats`) needs a port or a move. This is a finding for the order of P05b to P07, not decided here: the owner's final check comes after M28, and I will plan P05b (`provider_record`, then `agy_store`) as the next phases unless this changes.

## Deviations, said plainly

1. The SHA-256 oracle of the fixtures stays in the host test (`conv_archive::sha256` is not a component yet); the component's tests compare lengths, the frame's own checksum, and the plain decode of the same frame. It moves when the hash becomes a component.
2. The milestone row called P05 "the records"; only the decoder was cut, for the reason in the survey.
3. The commit gate needed a temporary `[[inert]]` entry for the old place of the fixtures in `tests/testmap.toml` (a removed file nobody names selects everything and ignores receipts); it was removed in the next commit.
4. Three timing guards (the license notice, the hidden characters) tripped on a cold file cache under the machine's load (load average 27); nothing was raised or bypassed, the caches were warmed and the chunks run again.

## Not done

P05b (the readers of the records). `drift check` before publication is still to be run.

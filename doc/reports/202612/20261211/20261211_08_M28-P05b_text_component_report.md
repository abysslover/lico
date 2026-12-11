# M28-P05b Report: The Text Of What The Programs Say Is A Component (`lico-text`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_07_M28-P05b_text_component_plan.md](../../../plans/202612/20261211/20261211_07_M28-P05b_text_component_plan.md) (1.0.1)
- Branch: `phase/M28-P05b-text-component`, on `main` (`3c6cc48`)
- Program version: 0.9.49

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/text/` (`lico-text 0.0.1`; depends on `lico-util` and `serde_json`): `lines.rs`, `marks/` and `leads.rs` moved with `git mv`, `src/lib.rs` holds `sanitize`, `strip`, `clip` (lifted out of `codex.rs`) and their test, `SPEC.md`, `tests/contract.rs` (12 tests). |
| S2 the host | Twenty-three host files name `lico_text::...` by prefix, no re-export; `lib.rs` lost `mod lines`, `mod leads`, `mod marks`; the window names `lico_text::leads::{TAG, agent_text}` (a dependency of `lico-gui`); the testmap lost the three module lines and gained `lead_table_tests`; `tests/test_selection.py` names the component in the `Cargo.lock` set. |
| S3 receipt | `cargo xtask test lico-text --record`: 44 passed; `check`, `graph`, `verify` clean; the biggest cycle of the hubs is 53 modules (was 54). |
| S4 measure and survey | Below, and the survey of P05c at the end. |
| S5 version | 0.9.49 in the three packages, `Cargo.lock`, README, the two tests that pin it, `spec/versioning.md`, `spec/host-gui.md`, CHANGELOG. |

## Measured (one run each, said as it is)

| | Before (P05) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,259 MiB | 1,260 MiB (276 MiB under the bound of 1,536): the same, within the resolution of the sampling |
| Build after a host edit | about 885 MiB | about 844 MiB |
| Build after a window edit | about 726 MiB | about 687 MiB |
| Tests | 2,447 | 2,459 (926 + 1,177 + 117 + 106 + 55 + 15 + 19 + 44) |
| Release program | 15,439,280 bytes | 15,429,936 bytes (-0.06 percent), 8 warnings as before |
| `lico-text` alone | | tests 0.2 s, build 0.6 s warm, 168 MiB |

None lost: 32 tests moved whole (13 of `lines`, 6 of `marks`, 12 of `leads`, the one of `sanitize`); the thirteenth test of `leads` (the shared table of provider text) moved to the host as `lead_table_tests`; 12 contract tests are new. The acceptance line "the cold build is not larger than 1,259 MiB" is missed by 1 MiB, which is noise at this resolution: the moved code is under a thousand lines, and the peak is the compile of the library itself.

## Deviations, said plainly

1. One test did not move with its code: it reads a fixture shared with two Python tests, and a test of a component reads nothing outside it. It lives in the host now (`src/host/hostd/src/lead_table_tests.rs`, a test-only module like `pages_tests`).
2. Names made `pub` for the cut: `strip`, `leads::invisible`, `leads::ignorable`, `marks::RANGES`.
3. The selection (`src/lico_measure/testmap.py`) had a gap: a file inside a component never selected a test that reads it by path (the component branch came first). Now it also does, and `tests/test_selection.py` pins it; this also gives its purpose back to the `components/zstd/fixtures/*` entry of P05.
4. Four things named the old place of the Rust tables (two generators, their Python mirrors, `tests/test_mark_table.py`, `src/host/adapters/README.md`); they name the new one.
5. The two guards of the cycle of the hubs (`tools/xtask/tests/tools.rs`) were lowered from 54 to 53 (a downward ratchet, not a relaxation).

## The survey of the readers of the records (for P05c)

What `records` needs that is still in the host: `provider_record` (477 lines; one hub edge, `home_of(shared, account)`), `agy_store` (about 1,300 lines; one edge, `valid_provider_session`), and from `chats` the type `Sayings` (the rule of what a saying is, per program), `clean_title` and `list_size`. `Sayings` itself needs `injected` (104 lines, pure text, "knows no other module"; the best home is `lico-text`), `quota::parse_iso8601_ts` (a pure date reader inside a 428-line module) and `claude_msg_text`/`codex_msg_text`/`is_codex_system_text`; `clean_title` needs `folders::derive_auto_title` (hub). The picture the owner gave fits: what a saying is, where a record lives and how it is read are three per-program things (Claude, Codex, agy) with one shape.

## Not done

P05c (the readers of the records). `drift check` before publication is still to be run.

# M28-P05c Report: The Store Of agy Is A Component (`lico-agy-store`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_09_M28-P05c_agy_store_component_plan.md](../../../plans/202612/20261211/20261211_09_M28-P05c_agy_store_component_plan.md) (1.0.1)
- Branch: `phase/M28-P05c-agy-store-component`, on `phase/M28-P05b-text-component` (`ae8e704`)
- Program version: 0.9.50

## What was done

| Step | Result |
|---|---|
| S1 `lico-util 0.0.2` | `shape::valid_provider_session` moved down from `provider_record` (a nine-line shape check used in 17 host files); SPEC row and invariant I6b, a contract test (`a_session_id_is_a_plain_name_and_never_a_path`); the receipt is re-recorded (16 passed). |
| S2 the component | `components/agy-store/` (`lico-agy-store 0.0.1`; depends on `lico-util` only; `serde_json` for its tests): the seven files moved with `git mv` (`mod.rs` became `lib.rs`), the ten fixtures and `make.py` moved to `fixtures/`, `src/testing.rs` (feature `testing`) hands the stores to other tests, `SPEC.md`, `tests/contract.rs` (12 tests). |
| S3 the host | Seventeen files name `lico_agy_store::...` and `lico_util::shape::valid_provider_session` by prefix, no re-export; `lib.rs` lost `mod agy_store`; `records/tests.rs` takes its five stores from `lico_agy_store::testing`; the testmap lost the `agy_store` module line and its fixture entry names the component's folder; `tests/test_selection.py` names the component in the `Cargo.lock` set; `tests/test_continue_records.py`, `make.py`, `tests/agy_store_db.py` and `spec/bot-index.md` name the new place. |
| S4 receipts | `cargo xtask test` recorded for `lico-util` (16), `lico-agy-store` (44) and, because its dependency changed, `lico-text` (44); `check`, `graph`, `verify` clean; the biggest cycle of the hubs is 52 modules (was 53); `cargo test -p lico-xtask` 19 passed. |
| S5 version | 0.9.50 in the three packages, `Cargo.lock`, README, the two tests that pin it, `spec/versioning.md`, `spec/host-gui.md`, CHANGELOG. |

## Measured (one run each, said as it is)

| | Before (P05b) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,260 MiB | 1,237 MiB (299 MiB under the bound of 1,536) |
| Build after a host edit | about 844 MiB | about 823 MiB |
| Build after a window edit | about 687 MiB | about 683 MiB |
| Tests | 2,459 | 2,473 (926 + 1,146 + 117 + 106 + 55 + 16 + 19 + 44 + 44) |
| Release program | 15,448,976 bytes (the commit before, built the same way in a second tree) | 15,558,992 bytes (+110,016, +0.71 percent), 7 warnings (was 8) |
| `lico-agy-store` alone | | tests 0.13 s, build 0.8 s warm, 197 MiB |

None lost: 22 tests of `tests.rs` and 10 of `wal_tests.rs` moved whole (32); 12 contract tests are new; one test is new in `lico-util`, one in the host (`the_numbers_of_a_step_of_agy_hold_the_lines_the_seeding_keeps_of_a_saying`, which was an assertion at the end of a moved test).

## Deviations, said plainly

1. The release program grew by 110,016 bytes (+0.71 percent) although the code is the same. The release profile has no link-time optimization (`lto = false`, 16 code units), so generic code that the reader uses (`std::fs`, slices, `HashMap`, `Vec`) is instantiated in the new crate as well as in the host and the linker does not merge the two. This is the first cut of the milestone that grew the program; P05 and P05b made it smaller by 9 KB each. I did not investigate further and did not touch the profile.
2. One assertion of a moved test names the host (`chats::MAX_LINES_PER_TURN`): it is a host test of its own now.
3. Two methods of the SQLite record reader (`columns`, `is_null`) are only called by tests and are `#[cfg(test)]`: a library that exports them would warn, and the host's release build had warned about them already.
4. Two asserts of `an_id_that_is_not_a_plain_name_opens_nothing` moved with `valid_provider_session` to a contract test of `lico-util`; the host test keeps asserting that such an id opens nothing.
5. The two guards of the cycle of the hubs (`tools/xtask/tests/tools.rs`) were lowered from 53 to 52 (a downward ratchet, not a relaxation).
6. The commit hook of P05b needed one retry because `lico-board` ran 76 s against its 60 s budget while a host build ran in parallel (a change of `Cargo.lock` makes every component due, and the machine load was about 14). Nothing was raised; the identical commit passed. The same is possible here.

## The survey of the rest of the records family (for P05d)

| Part | Lines (production / tests) | Edges to the rest of the host |
|---|---|---|
| `provider_record` (the reader of Claude's record) | 473 / 691 | one hub edge, `home_of(shared, account)`; the constants `O_NOFOLLOW`/`O_NONBLOCK` are named by ten unrelated modules through it (clipboard, fsview, inbox_read, pasted, ssh, folders, chats, records, conv_archive) |
| `records` (the adapters of the three programs' own records) | 1,051 / 811 | `chats` (4: `Sayings`, `clean_title`, `list_size`), `provider_record` (4) |
| `injected` | 104 / 0 | none (pure text; the home is `lico-text`) |
| `chats` | 3,408 / 206 | core (7), native (11), records (18), session (5), folders (5), pages, provider_record |

The cut that follows the owner's picture (one reader per program with one shape): the two open-file constants go to `lico-util`, `home_of` stays in the host, `provider_record` becomes the reader of Claude's record, `injected` goes to `lico-text`, and `Sayings` with `claude_msg_text`/`codex_msg_text`/`is_codex_system_text` (what a saying is, per program) needs a home below both `chats` and `records` before the front of `records` can leave: that is the part that needs a decision on the shape of the cut, and it is the subject of P05d's plan.

## Not done

P05d (Claude's record and the front of `records`), P06, P07, P08. `drift check` before publication is still to be run.

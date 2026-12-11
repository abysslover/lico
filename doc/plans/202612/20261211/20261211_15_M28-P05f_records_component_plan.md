# M28-P05f Plan: The Readers Of The Programs' Own Past Records Become A Component (`lico-records`)

- Status: done (local; see the report; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1 (the counts of the tests that stay in the host corrected after the code was moved: five, not four; 35 move, not 31)
- Branch: `phase/M28-P05f-records-component`, on `phase/M28-P05e-sayings-component` (`9f612dd`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P05e (`lico-sayings 0.0.1`, `lico-util 0.0.4`)
- Version of the program: raised by one patch (0.9.53) in the last step; the component starts at `lico-records 0.0.1`

## What this phase is for

The owner's picture is one part for each program: Claude Code, Codex and agy each have their own reader of their own record, and a thin registry in front of them. Four of the readers are components already (`lico-claude-record`, `lico-agy-store`, `lico-zstd`, `lico-sayings`), but the adapters that join them are still the host's `records` module: three adapters (`claude.rs`, `codex.rs`, `agy.rs`) that turn each program's record into the same `Found` (what was said, by whom and when, pinned to the versions that were measured), the registry `read(program, home, id, cap)`, the reading of a long record in pieces of 32 MiB, the deadline that bounds a read, and the lists of measured versions. This phase makes that registry the component `lico-records`, so that the three programs are three components behind one component, and the host keeps only what is the host's: naming a new session and the command `lico records check`.

After P05e the module touches the rest of the host at two places only, and both are the host's own business:

- `name_of(found)` takes `chats::clean_title`: the name a new session gets (policy of the host, through `folders::derive_auto_title` and the length of a name);
- `check.rs` (`lico records check|chats`, 248 lines) takes `chats::list_size`: a command of the program that compares what the adapters read with what the Chats list shows.

Both stay in the host, in a thin module `records` that is only `name_of` and `check`. The other direction (`chats` takes from `records`) is three names: `read_codex_bounded` (the component's), `compressed_stream` (a one-line wrapper of `lico_zstd::Frames::new`: the callers take the decoder directly) and `fixture`/`raw_frame` (test-only wrappers of `lico_zstd::testing`: the tests take them directly).

## SEEN IN CODE (2026-12-11)

- `records/` is 1,862 lines: 1,051 of code (`mod.rs` 270, `check.rs` 248, `codex.rs` 175, `window.rs` 128, `claude.rs` 101, `agy.rs` 57, `until.rs` 44, `versions.rs` 28) and 811 of tests (`tests.rs` 419, `window_tests.rs` 184, `zstd_tests.rs` 151, `until_tests.rs` 57).
- It names `crate::` at two places in code (`mod.rs:229` `chats::clean_title`, `check.rs:219` `chats::list_size`) and at two places in tests (`crate::handoff::Scratch` in three test files, `crate::conv_archive::sha256::hex_of` in `zstd_tests.rs`).
- Everything else it uses is already a component: `lico-claude-record` (`locate`, `next_line_at`, the flags), `lico-agy-store`, `lico-zstd`, `lico-sayings`, `lico-text`, `lico-util`, `serde_json`.
- Users outside it: `ipc/{continued,bots_chats,bots_pieces,bots_read}` (`read`, `read_codex_bounded`, `to_records`, `name_of`, `PROGRAMS`, `MAX_RECORD`, `piece`, `pieces`, `PIECE_BYTES`, `until`, `Found`, `Said`, `Refusal`), `chats/seed` (`read_codex_bounded`), `chats/{index,turns}` (`compressed_stream`), `src/host/lico/src/main.rs` (`records::check::run`), and the tests of `chats` and `ipc` (`fixture`, `raw_frame`, `until_now`).
- The 23 tests of `tests.rs`: 19 test the adapters alone (Claude 9, Codex 4, agy 3, the records of a session 1, the names of the refusals 1, a record over the bound 1); 1 names a new session (`name_of`) and 3 run the command `check` (`run_in`, `check`), so they are the host's.
- `spec/bot-index.md` names `records/window.rs` and `records/window_tests.rs` in its table of constants and its code map, and `ipc/bots_spec_tests.rs` holds the table to the code.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Read a conversation that began outside Lico from the program's own record (Claude's `projects/*/<id>.jsonl`, Codex's `sessions/.../rollout-*-<id>.jsonl[.zst]`, agy's `conversations/<id>.db`) into the one shape `Found`: what was said, by whom and when, with the versions seen, the folder and the title the program gave; refuse by name (`Refusal`) what was not measured. It reads, never writes, and owns no account, session, name or command. |
| Public API (names SEEN) | `PROGRAMS`, `MAX_RECORD`, `Said`, `Found`, `Refusal` (`code`, `words`, `From<lico_zstd::Fault>`), `read`, `read_codex_bounded`, `to_records`, `until` and `Until`, `piece`, `pieces`, `PIECE_BYTES`, `versions::{CLAUDE, CODEX, AGY_USER_VERSION, AGY_STEPS, known}`; behind the feature `testing`: the builders of a record line and of a home, the deadline now (`until_now`). `plain`, `folder_of`, `title_of` and `open_regular` stay private. |
| Invariants and errors | A record of a version that was not measured, a store of another layout, a link in place of a file, two files of one id, a file over `MAX_RECORD` and a compressed record that the decoder refuses are refused by name and nothing is guessed. Every file is opened once, never through a link. A line over `MAX_LINE` is read past and counted; only the newest `cap` bytes of what was said are kept and what went is counted (`left_out`). A saying is what `lico-sayings` says it is, so the Chats list, the opening of a tab, the follower and these readers agree. Piece `k` of a record is the lines that start in its 32 MiB, so no saying is cut. A read bound by a deadline fails as an unreadable record, never hangs. |
| Dependencies | `lico-claude-record`, `lico-agy-store`, `lico-zstd`, `lico-sayings`, `lico-text`, `lico-util`, `serde_json`. Nothing of the host. |
| Versioning | A version of a program added to `versions` is a patch of the component (after `lico records check` has read the conversations that carry it); a change of what a `Found` holds or of what is refused is a new version. The host pins `=0.0.1`. |
| Contract tests | one for each of: `read` of each program through its measured versions and the refusal of another, the registry (`read` of an unknown program or an odd id), `to_records` (the person marked, the program tagged, the time of a saying that has none), `read_codex_bounded`, the pieces (`piece` and `pieces` agree, the line that crosses a boundary belongs to the piece it starts in), the deadline, the names and words of every refusal, the table of versions. |
| Pattern | A move of a registry. The two edges that are the host's (`name_of`, `check`) are not cut by an inversion but left where they belong: the component is complete without them. |

## Steps

1. [x] S1 `components/records/` (manifest, `SPEC.md`, the files moved with `git mv`: `mod.rs` becomes `lib.rs` without `name_of`, `compressed_stream`, `fixture` and `raw_frame`; `agy.rs`, `claude.rs`, `codex.rs`, `until.rs`, `versions.rs`, `window.rs`; a `testing` feature with the builders the host's tests need; a local `Scratch`), the 19 + 6 + 7 + 3 = 35 unit tests that test the adapters alone go with it (`tests.rs` 19, `window_tests.rs` 6, `zstd_tests.rs` 7, `until_tests.rs` 3), `tests/contract.rs`.
2. [x] S2 The host: `records` is `mod.rs` with `name_of` and `check` and the five tests that are the host's (`records/tests.rs`: the name, the three runs of the command, and the SHA-256 of the decoded fixtures, which needs the host's hash); callers by prefix (`crate::records::` to `lico_records::`) in `ipc/*`, `chats/*` and `main.rs`; `chats` takes `lico_zstd::Frames::new` and `lico_zstd::testing::{fixture, raw_frame}` directly; `spec/bot-index.md`, `ipc/bots_spec_tests.rs`, the comments that name `records/...`, `spec/host-gui.md` if it counts them.
3. [x] S3 Testmap (the `records` line says what is left of it; the two fixtures' `cargo = ["records::"]` lines are re-read: the component's tests now take the agy-store and zstd fixtures through their `testing` features, so the component graph selects them), `tests/test_selection.py` (the set for a `Cargo.lock` change).
4. [x] S4 Receipts (`lico-records`, nothing else changes below it), `check`, `graph`, `verify`; measure.
5. [x] S5 Patch 0.9.53, CHANGELOG with the measure, the report, the milestone row.

## Acceptance

The component builds and tests alone; every moved test is still there (counts before and after in the report); the host tests are green; the cold host test build is not larger than the 1,204 MiB of P05e (sampling resolution is 1 MiB); the release program links at 0.9.53; `lico records check` still runs against the machine's own records; `drift check` is run before publication.

## Personal data and security

The adapters read what the owner said to three agents; they only read, never through a link, one file for an id, with a bound on every line and on the record. The tests write small invented records and stores made with the real SQLite library; no file of the owner's is read. `check` prints counts only (a test pins that no text, path or id is printed); it stays in the host with its test.

## Manual inspection

No screen changes. The check is the real run of the Python tests that read a past conversation through the host (`test_continue_records`, `test_follow_held`, `test_agy_store_resume`) and of `lico records check` on the machine's own records, counts only, compared with the run before.

## Risks, said to the owner

- Twelve call sites change a prefix: mechanical, compiler-checked.
- Five tests that need the host (the name, the command, the SHA-256 of the frames) stay behind and use the component's builders through its `testing` feature: if one is lost the count says so (40 before: 35 + 5).
- A real record of the owner may carry a version that is not in the table: `lico records check` is run before and after, and the two outputs must be equal.

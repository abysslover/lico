# M28-P05c Plan: The Store Of agy Becomes A Component (`lico-agy-store`)

- Status: done (built locally 2026-12-11; the owner's words of 2026-12-11 "continue until P08"; the guard holds the prefix `phase/M28-`)
- Version: 1.0.1
- Branch: `phase/M28-P05c-agy-store-component`, on `phase/M28-P05b-text-component` (`ae8e704`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P05b (`lico-text 0.0.1`) and its survey of the readers of the records
- Version of the program: raised by one patch (0.9.50) in the last step; the component starts at `lico-agy-store 0.0.1`; `lico-util` goes to 0.0.2 (one function added)

## What this phase is for

The owner's picture is that the tools of the three programs (Claude, Codex, agy) are separate, adapter-like parts. In the readers of the records that picture is already true in the code: `provider_record` is the reader of Claude's files, `records/codex.rs` that of Codex's, `agy_store` that of agy's SQLite store. `agy_store` is the one with the fewest edges: 1,885 lines with their tests, one production edge to the host (`valid_provider_session`, a nine-line check of an id's shape), and no reader of the others. It is cut first; the Claude reader and the front of `records` follow in P05d.

## SEEN IN CODE (2026-12-11)

- `agy_store/` (`mod.rs` 405, `sqlite.rs` 407, `proto.rs` 127, `wal.rs` 162, `cursor.rs` 97, tests 415 + 272): imports `std` only, and `crate::provider_record::valid_provider_session` at one place (`store_path`).
- The reader opens the real SQLite file by its own code (no library), reads the write-ahead log, pages the steps of a conversation, follows a conversation another process holds, and keeps the small cursor files of the scroll (`cursor`).
- Used by `host.rs`, `session.rs`, `records/agy.rs`, `chats/{follow,agy,agy_history,seed}.rs`, `ipc/bots_chats.rs`, `agy/conn.rs` (the note's URI and header).
- The tests read 10 fixtures made with the real SQLite library (`tests/fixtures/agy_store/`, with `make.py`) by `include_bytes!`; five Python tests, the generator and `tests/agy_store_db.py` name the same folder.
- `valid_provider_session` is used in 30 places of the host and by `agy_store`, which is why it cannot stay in `provider_record`: it is a shape check like those of `lico_util::shape`.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Purpose | Read the conversation store that `agy` keeps (a SQLite file and its write-ahead log) without the program and without a SQLite library: where the store of a session is, a page of its steps with the numbers Lico gives them, the times of steps, a follower that reads only what is new, and the small cursor files of the scroll. It owns no session, no socket and no policy; it never writes the store. |
| Public API (names SEEN, paths PROPOSED) | `lico_agy_store::{store_path, read_page, layout, times, seq_of, idx_of, Reader, Follow, Limits, Page, Said, Layout, Refused, MAX_TEXT, NOTE_URI, NOTE_HEADER, LINES}`, `lico_agy_store::cursor::{dir_for, write, read, write_pos, read_pos, forget, sweep}`; `wal`, `sqlite`, `proto` stay private. |
| Invariants and errors | The store is opened read-only and never changed; every refusal is a named `Refused`; a page holds at most the limits asked (`said`, `bytes`, `rows`); the cursor files are private (0600 in 0700) and a name that is not an id is never a path. |
| Dependencies | `lico-util` (the shape check of an id, now `shape::valid_provider_session`); `std`. Nothing of the host. |
| Versioning | A change of what is read, of a limit or of a name is a new version; the host pins `=0.0.1`. |
| Contract tests | one for each of: store path (an invalid id has none), a page of the paged fixture with its numbers, the layout, the times, the follower on the walled fixture, the cursor files, the refusals. |
| Pattern | A move; the one edge is cut by moving the shape check down to `lico-util`, not by copying it. |

## Steps

1. [x] S1 `lico-util 0.0.2`: `shape::valid_provider_session` and its test move down from `provider_record`; the SPEC and the contract test name it; the 30 callers name `lico_util::shape::valid_provider_session`.
2. [x] S2 `components/agy-store/` (manifest, `SPEC.md`, the module moved with `git mv`, the 10 fixtures and `make.py` moved to `components/agy-store/fixtures/`, `tests/contract.rs`); the Python tests, the generator, `tests/agy_store_db.py` and the testmap name the new place of the fixtures.
3. [x] S3 The host: callers by prefix (`crate::agy_store::` to `lico_agy_store::`), `lib.rs` loses `mod agy_store`, the testmap line goes, `tests/test_selection.py` names the component.
4. [x] S4 Receipts (`lico-util` and `lico-agy-store`), `check`, `graph`, `verify`; measure.
5. [x] S5 Patch 0.9.50, CHANGELOG with the measure, the report, the milestone row.

## Changes made while doing it (1.0.1)

- The fixtures are handed to the host tests by the component's `testing` feature (`lico_agy_store::testing::{PAGED, ...}`, the way `lico-zstd` hands its frames) instead of by a path out of the component: the five stores the adapter of agy's record (`records/tests.rs`) reads are not copied.
- The unit tests need a scratch folder: the component has its own (`tests.rs`), the host's `handoff::Scratch` stays in the host.
- One assertion of the old test (`LINES == chats::MAX_LINES_PER_TURN`) names the host: it is a host test now (`chats/seed.rs`).
- The two asserts of `an_id_that_is_not_a_plain_name_opens_nothing` that called `valid_provider_session` moved with the function to a contract test of `lico-util`; the test keeps asserting that such an id opens nothing.
- Two methods of the SQLite record reader (`columns`, `is_null`) are only called by tests: `#[cfg(test)]` (a library that exports them would warn).

## Acceptance

The component builds and tests alone; every moved test is still there (counts before and after in the report); the host tests are green; the cold host test build is not larger than 1,260 MiB (sampling resolution is 1 MiB); the release program links at 0.9.50; `drift check` is run before publication.

## Personal data and security

The store of a conversation holds what the owner said to an agent: the reader only reads, the fixtures are made by `make.py` and hold invented text, no secret, no network. The cursor files keep their modes (0600/0700) and the id check keeps refusing anything that is not an id (`..`, a slash, a leading dash).

## Manual inspection

No screen changes. The check is the real run of the Python tests that open and follow an agy conversation through the host (`test_agy_store_resume`, `test_follow_held`, `test_continue_records`, `test_agy_scroll_rows_window`).

## Risks, said to the owner

- Thirty callers of `valid_provider_session` change a path: mechanical, compiler-checked.
- The fixtures move: five Python tests and the generator change a path; if one is missed the test says so by name.

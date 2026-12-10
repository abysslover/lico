# M28-P03 Plan: The Decision Board Becomes One Component (`lico-board`)

- Status: built locally, all five steps ticked; the owner reading and the push are open; was in_progress (2026-12-11; the milestone is approved by the owner's chat word of 2026-12-10 and the owner's word "계속 진행"; the guard holds the prefix `phase/M28-`; written before any code, as the milestone says)
- Version: 1.0.1 (1.0.1: all steps done; 1.0.0: the first plan)
- Branch: `phase/M28-P03-board-component`, stacked on `phase/M28-P02-search-cluster` (nothing is pushed)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md), item 1 of "Done when"
- Follows: M28-P02 (`lico-search 0.0.1`)
- Version of the program: 0.9.46 when the step that changes the program is built; the component starts at `lico-board 0.0.1`

## What this phase is for

The decision board of a project (`board/`, M27-P01/P02/P04c) was written as a leaf from its first day: its header says it names no other module of the host. The tool `decision` of the agents (`tools_decision`) and the rules for telling an answer to the asker (`decision_tell`) name only the board. Together they are 3,725 lines with their tests and 112 unit tests, and no one of them needs the host. Today every edit of the host recompiles and retests them. This phase makes the three one component, `lico-board`, by a move, with the interface written first.

`board_ops` (the 16 socket operations), `board_cli` (`lico board`, `lico project`) and `ipc/decisions.rs` / `ipc/decision_tick.rs` (the host side of the tool and of the telling) name `driver`, `core::Shared`, `transfer` and the socket, so they stay in the host and call the component.

## SEEN IN CODE (2026-12-11)

| Item | Where today | Lines (code and tests) | Names of the host | Own tests |
|---|---|---|---|---|
| `board` (database, schema, cards, answers, revisions, tabs, search, project map, `Boards`) | `src/host/hostd/src/board/` (11 modules, 9 test files) | 2,533 incl. tests | none (`grep "crate::"` over `board/` finds nothing); external: `rusqlite`, `serde_json` | 84 |
| `decision_tell` | `decision_tell/` | 352 | only `board` | 15 |
| `tools_decision` | `tools_decision/` | 334 | only `board`, `serde_json` | 13 |

- Callers (all inside the host, `mod board` is private today): `board_ops/{mod,decisions,tests,list_tests}.rs`, `ipc/decisions.rs`, `ipc/decision_tick.rs`, and the tests of `decision_tell` and `tools_decision`. The window and the `lico` executable name none of it (the window reads the board through the socket operations).
- Test-only name used from outside: `board::db_tests::scratch` (three test files of the host). It moves behind the feature `testing`.
- A test of the board starts the test program itself as a child and kills it (`a_killed_writer_leaves_a_database...`), naming the test by its path `board::db_tests::...`; the path changes with the move and the string changes with it.
- Outside the Rust sources: `tests/testmap.toml` lines 225, 324, 325 (`["host"]`), `spec/` where the board is described (`spec/decision-board.md` if it names file paths), and the Python tests `test_board_cli.py` and the decision tests, which drive the real program and stay.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Name and place | `lico-board 0.0.1`, `components/board/` (PROPOSED; the modules keep their names so a caller diff is a prefix: `lico_board::{answer, cards, db, project, revise, schema, search, store, tabs, view, decision_tell, tools_decision}`, with `Board`, `Boards`, `Error`, `boards_for`, `release_all` at the root as today) |
| Purpose | Keep the shared decision board of a project: its owner-only sqlite file, the cards agents ask and the answers a person gives (append-only), the revisions, the tabs and their counts, the words search of a board, the project map; the tool `decision` and the rules of telling an answer. It owns no socket, no session and no operation of the host; nothing of it lets an agent make a person's answer. |
| Public API | what the host uses today (SEEN, about 40 names: `Board` and its verbs, `Boards::{new, with, rev, wait_change, forget, purge, aside, state, path}`, `Error::code`, `boards_for`, `release_all`, `project::{load, for_folder, get, remove, valid_id, move_to}`, `store::{Card, NewCard, MAX_*}`, `cards::{Ask, OTHER}`, `answer::{Answer, Delivery}`, `tabs::{Tab, Cursor, Row, TabCounts}`, `view::{card_json, answers_view, delivery_json}`, `tools_decision::run`, `decision_tell::{...}`); what is `pub(crate)` or `pub(super)` and is used from the host becomes `pub`, the rest stays private (the list is the compiler's, written into SPEC.md in step 1) |
| Invariants | what the 112 tests pin today, unchanged: owner-only file and folder modes, WAL with a check on open, a damaged file is set aside and never replaced silently, answers and events are append-only by database triggers, every write carries the version it read, the limits (`MAX_CARDS`, `MAX_BODY`, `MAX_TITLE`, open cards per asker), the revision number never repeats after a restart, a killed writer leaves nothing half written, an agent cannot answer for a person |
| Errors | `board::Error` with the protocol codes of `Error::code` (`stale`, `not_found`, `board_damaged`, `board_newer`, `board_failed`, `Refused(code)`); nothing new crosses the boundary |
| Dependencies | `rusqlite` (bundled, the same pin as the host) and `serde_json` (the same pin); no internal component, no host module (SEEN: the three have no `crate::` edge outward) |
| Versioning | adding a name is a patch; changing the schema version, a file the component writes, or what a verb returns for an input it already accepted is a minor and needs the owner's word; a newer schema than the program knows is refused as today (`board_newer`); the host pins the version in its manifest |
| Contract tests | the 112 unit tests move with their code under the same names; a short `tests/contract.rs` names every public name the host uses (one line each), so removing one is red in the component and not in the host, and exercises the owner-only database and the append-only refusal through the public surface only |
| Pattern | none beyond the move: the board is already a layer with a facade (`Boards`) and no edge to the host, so nothing needs a port |

## Steps

- [x] 1. (done in the move commit `9307414`; the compiler asked for one name to be made `pub`, `now_ms`) The specification `components/board/SPEC.md` and the manifest (`[package.metadata.lico]`, budget 256 MiB / 60 s, feature `testing`), written from the compiler's list of the names used outside.
- [x] 2. (done, `9307414`; `scratch` is `lico_board::testing::scratch` behind the feature `testing`; the kill-and-reopen test names `db_tests::...` and its outer test passes, so the child made progress) The move: `board/`, `decision_tell/` and `tools_decision/` go to `components/board/src/` verbatim (the tests stay beside their module; `board/mod.rs` becomes `lib.rs`); the three `mod` lines of the host library are removed; the host files above name `lico_board::...` in the same commit (a prefix rewrite, no re-export); `scratch` moves into a small module behind the feature `testing`; `pub(crate)`/`pub(super)` becomes `pub` only where the compiler asks; the self-start test names its new path.
- [x] 3. (done, `9307414`; the hook also showed that the installed agy had updated itself to 1.5.28, so the pin of `tests/test_agy_adapter.py` moved in the same commit, run against the live program) The test map and the receipts: the three `["host"]` lines of `tests/testmap.toml` are replaced by the component's entry, the component set of `tests/test_selection.py` gains `lico-board` (the lesson of P02), the spec files that name the paths are updated, the receipt is recorded (`cargo xtask test lico-board --record`), `check`, `graph` and `verify` run.
- [x] 4. (done, `private/scratch/202612/20261211/00003_m28_p01_measure/out_p03`: cold host test build 1,331 MiB, host edit 911, window edit 684, tests 2,432) Re-measure with the method of M28-P01/P02 (largest build process of the cold host test build, the builds after an edit, test counts, release size, the hub cycle size) and say the numbers as they are; tighten the cycle ratchet in `tools/xtask/tests/tools.rs` if the cycle shrank.
- [x] 5. (done: `lico 0.9.46 (commit 9307414, ...)` from the clean tree, `~/bin/lico` reads it, the report `doc/reports/202612/20261211/20261211_03_M28-P03_board_component_report.md`) The program version 0.9.46 (the one raise of this phase), CHANGELOG, the release program rebuilt and relinked (`~/bin/lico`), the report.

## Acceptance

Every test that exists today exists after, under the same name, in the component (112 plus the contract tests); the host count falls by 112, none lost or weakened; the socket operations `decision.*`, `board.*` and `project.*` and the tool `decision` answer as before (`test_board_cli.py` and the host tests of `board_ops` and `ipc/` pass unchanged); no tracked source over 800 lines; `cargo xtask check` and `verify` are clean; `lico --version` reads the new version without `-dirty`.

## Personal data and security

No endpoint and no stored user data change. The database keeps its modes (0600 file in a 0700 folder), the append-only triggers and the refusal to let an agent answer for a person; the tests that pin them move with the code and stay unchanged. The check for hidden characters and for host paths in staged text runs on the new files as on every commit (fixtures use `/work/...`).

## Manual inspection

Nothing to look at on screen: the change is a move. The report names the commands run; the Dashboard window is opened once on a copy of the board data (never the owner's host) to show that cards and answers read the same as before.

## Risks, said to the owner

- The hook compiles the whole tree in a cold test build; the first attempts may exceed the 1,536 MiB guard until the builds are warm: prewarm, then commit. The limit is not raised.
- `rusqlite` with `bundled` compiles the C engine; moving it to its own package must not compile it twice (one pin, one feature set); the lock file is checked.
- The kill-and-reopen test re-executes the test binary by test path; if the path string is wrong the test passes vacuously. Step 2 runs it by hand and shows that the child makes progress.
- `decision_tell` and `tools_decision` join the board because they name only it; if the compiler shows a hidden edge to the host the edge goes to the owner as three options, and the phase ships the board alone.

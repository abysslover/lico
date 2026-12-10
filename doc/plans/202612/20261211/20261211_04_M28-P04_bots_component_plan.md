# M28-P04 Plan: The Pinned Bots Become One Component (`lico-bots`)

- Status: built locally, all five steps ticked; the owner reading and the push are open; was in_progress (2026-12-11; the milestone is approved by the owner's chat word of 2026-12-10 and the owner's words "다음 적절한 내용 진행" and "계속 진행"; the guard holds the prefix `phase/M28-`; written before any code, as the milestone says)
- Version: 1.0.1 (1.0.1: all steps done; 1.0.0: the first plan)
- Branch: `phase/M28-P04-bots-component`, stacked on `phase/M28-P03-board-component` (nothing is pushed)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md), item 1 of "Done when"
- Follows: M28-P03 (`lico-board 0.0.1`)
- Version of the program: 0.9.47 when the step that changes the program is built; the component starts at `lico-bots 0.0.1`

## What this phase is for

The record of the pinned Bots (`bots`), the memory note of a Bot (`bot_memory`) and the request builder of `lico bot ...` (`bot_cli`) name nothing of the host: `bots` names only `bot_memory`, `bot_memory` and `bot_cli` name only `std` and `serde_json`. They are 1,546 lines with their tests and 49 unit tests, and every edit of the host recompiles and retests them. This phase makes them one component, `lico-bots`, by a move, with the interface written first. The operations that make or resume sessions (`ipc/bots_*.rs`, the keep-alive) name `core`, `driver` and the socket, so they stay in the host and call the component.

## SEEN IN CODE (2026-12-11)

| Item | Where today | Lines (code and tests) | Names of the host | Own tests |
|---|---|---|---|---|
| `bots` (the record `bots.json`, the address, the rules of a pin, the start note for Claude and agy) | `src/host/hostd/src/bots.rs` and `bots_former_tests.rs` | 773 + 170 | `bot_memory`; one test names `crate::slash` | 18 inline + 9 |
| `bot_memory` (the one-text note of a Bot, written whole, with its version) | `bot_memory.rs`, `bot_memory_tests.rs` | 157 + 271 | none | 14 |
| `bot_cli` (the request of `lico bot ...` and the printing of a reply) | `bot_cli.rs` | 175 (8 tests inline) | none | 8 |

- Callers: about a dozen names from `ipc/bots_ops.rs`, `ipc/bots_read.rs`, `ipc/bots_refresh.rs`, `ipc.rs`, `agy/*`, `claude.rs`, `core.rs`, `lifecycle.rs`, `tools.rs`, `ipc/decision_tick.rs` and the window `gui/sidebar.rs` (79 uses over 16 files). `cli.rs` calls `bot_cli::request` and `finish`.
- The one edge: a test of the start note in `bots.rs` pins that the head of a note update is the one `slash::ask_text` writes (`crate::slash`). It is split: the lines that read `slash::ask_text` become a test of the host (`slash` tests or `ipc/`), with the same assertions, and the component keeps the rest of the test; nothing is dropped.
- `bots.rs` is 773 lines; the moved file keeps its size (no new code), which is under the limit of 800.
- Outside the Rust sources: `tests/testmap.toml` lines `bots`, `bots_former_tests`, `bot_cli`, `bot_memory`, `bot_memory_tests` (`["host"]`); the Python tests of the Bots drive the real program and stay.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Name and place | `lico-bots 0.0.1`, `components/bots/` (PROPOSED; the modules keep their names `bots`, `bot_memory` and `bot_cli`, so a caller diff is a prefix: `lico_bots::bots::...`) |
| Purpose | Keep the record of the pinned Bots (one for each work directory, an address made once and never reused, the former folders of a moved Bot), the memory note of a Bot, the words of the start note, and build the request of the command line; it owns no session, no socket and no operation of the host. |
| Public API | what the host uses today (SEEN: `of_session`, `valid_text`, `unpinned`, `pinning`, `parse_memory_address`, `note_for`, `note_for_agy`, `load`, `annotate`, `bot_memory::{write, words, meta}`, `bot_cli::{request, finish}` and whatever the operations use through `use crate::bots;`); what is private and used from the host becomes `pub`, the rest stays private (the list is the compiler's, written into SPEC.md in step 1) |
| Invariants | what the 49 tests pin today, unchanged: `bots.json` is owner-only and replaced atomically, a record that cannot be read is never replaced by an empty one, an address is `lico://bot/<12 hex>`, never reused and not changed by a move, one Bot for each directory, a note is written whole with the version before it and kept within its bound, the request of a command takes only the flags it knows once each |
| Errors | what the functions return today (`Result<_, String>` or `&'static str`); nothing new crosses the boundary |
| Dependencies | `serde_json` (the same pin) and the standard library; no other component and no module of the host (SEEN) |
| Versioning | adding a name is a patch; changing the format of `bots.json` or of a note, or what a function returns for an input it already accepted, is a minor and needs the owner's word; the host pins the version in its manifest |
| Contract tests | the 49 unit tests move with their code under the same names; a short `tests/contract.rs` (six tests) names every public name the host uses and exercises the record (add, address, unpin, a damaged file refused) through the public surface only |
| Pattern | none beyond the move: the three modules already form a layer with no edge to the host, so nothing needs a port |

## Steps

- [x] 1. (done in the move commit `f868a9c`; the compiler asked for no name to be made `pub`) The specification `components/bots/SPEC.md` and the manifest (`[package.metadata.lico]`, budget 256 MiB / 60 s), written from the compiler's list of the names used outside.
- [x] 2. (done, `f868a9c`; the `slash` assertion is the test `the_head_of_a_note_update_is_the_one_the_start_note_of_a_bot_describes` in `slash_tests.rs`) The move: the three modules and the two test files go to `components/bots/src/` verbatim; the `mod` lines of the host library are removed; the host files name `lico_bots::...` in the same commit (a prefix rewrite, no re-export); the `slash` assertions go to a test of the host; `pub(crate)` becomes `pub` only where the compiler asks.
- [x] 3. (done, `f868a9c`; five testmap lines gone, receipt: 55 passed) The test map and the receipts: the five `["host"]` lines of `tests/testmap.toml` are replaced by the component's entry, the component set of `tests/test_selection.py` gains `lico-bots`, the spec files that name the paths are checked (`spec/bot-index.md` keeps its bare file names), the receipt is recorded, `check`, `graph` and `verify` run.
- [x] 4. (done, `private/scratch/202612/20261211/00003_m28_p01_measure/out_p04`: cold host test build 1,286 MiB, host edit 894, window edit 685, tests 2,439) Re-measure with the method of M28-P03 and say the numbers as they are; tighten the cycle ratchet if the cycle shrank.
- [x] 5. (done: `lico 0.9.47 (commit f868a9c, ...)` from the clean tree, `~/bin/lico` reads it, the report `doc/reports/202612/20261211/20261211_04_M28-P04_bots_component_report.md`) The program version 0.9.47 (the one raise of this phase), CHANGELOG, the release program rebuilt and relinked (`~/bin/lico`), the report.

## Acceptance

Every test that exists today exists after, under the same name, in the component (49 plus the contract tests); the one test that touches `slash` keeps all its assertions, in two tests; the host count falls by 49, none lost or weakened; the operations `bot.*` and the Python tests of the Bots (`test_bot_memory`, `test_bot_slash`, `test_bot_librarian`, `test_bot_move`, `test_bots_tab_window`) pass unchanged; no tracked source over 800 lines; `cargo xtask check` and `verify` are clean; `lico --version` reads the new version without `-dirty`.

## Personal data and security

No endpoint and no stored user data change. `bots.json` and the notes keep their modes and the atomic replace; the tests that pin them move with the code. The check for host paths in staged text runs on the new files as on every commit (fixtures use `/work/...`).

## Manual inspection

Nothing to look at on screen: the change is a move. The report names the commands run.

## Risks, said to the owner

- A cold build may exceed the 1,536 MiB guard before the builds are warm: prewarm, then commit. The limit is not raised.
- The split of the `slash` test is the only edit of a test; the report shows both halves.
- If the compiler shows a hidden edge to the host, the edge goes to the owner as three options and the phase ships what is a leaf.

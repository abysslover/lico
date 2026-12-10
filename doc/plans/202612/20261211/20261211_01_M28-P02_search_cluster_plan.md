# M28-P02 Plan: The Search Cluster Becomes One Component (`lico-search`)

- Status: built locally, all five steps ticked; the owner reading and the push are open; was in_progress (2026-12-11; the milestone is approved by the owner's chat word of 2026-12-10 and the owner's word "다음 적절한 내용 진행"; the guard holds the prefix `phase/M28-`; written before any code, as the milestone says)
- Version: 1.0.1 (1.0.1: all steps done; 1.0.0: the first plan)
- Branch: `phase/M28-P02-search-cluster`, stacked on `phase/M28-P01-shared-leaves` (nothing is pushed)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md), item 1 of "Done when"
- Follows: M28-P01 (`lico-util 0.0.1`, the host names it directly)
- Version of the program: 0.9.45 when the step that changes the program is built; the component starts at `lico-search 0.0.1`

## What this phase is for

`bot_find`, `bot_corpus`, `bot_index`, `hist_corpus` and `hist_pieces` are the words search of a Bot and of the conversations of this machine. They name nothing of the host except each other and `lico-fmindex`, and their 101 unit tests need no host either. Today they sit in the host library, so every edit of the host recompiles and retests them (4,949 lines with the tests) and the host library's cold test build carries them. As a component they are built and tested once, the host pins the version, and the host library shrinks by that much.

## SEEN IN CODE (2026-12-11)

| Item | Where today | Size (code / tests) | Names | Own tests |
|---|---|---|---|---|
| `bot_find` (words, reading rules, files, commits, `redact`, `clean`) | `src/host/hostd/src/bot_find.rs` | 661 / 665 | nothing of the crate, only `std` | 36 in `bot_find_tests.rs` |
| `bot_corpus` (the manifest and segments of a Bot's index, the narrowing by the rarest word) | `bot_corpus.rs` | 312 / 506 | `bot_find`, `lico_fmindex` | 13 |
| `bot_index` (the build of the index on a thread of its own, the search that uses it) | `bot_index.rs` | 293 / 664 | `bot_corpus`, `bot_find`, `lico_fmindex` | 20 |
| `hist_corpus` (the conversations as FM-indexes in units of a fixed size of said text) | `hist_corpus.rs` | 660 / 999 (two test files) | `hist_pieces`, `bot_find`, `bot_corpus`, `lico_fmindex` | 15 + 12 |
| `hist_pieces` (the pieces of a long record) | `hist_pieces.rs` | 106 / 83 | `hist_corpus` (a cycle of two modules; one component holds both) | 5 |

- No module of the cluster names any other module of the host (`grep "crate::"` over the five files and their test files finds only the cluster and `hist_pieces_tests` naming `hist_corpus::Stamp`).
- Used from outside: `ipc.rs` and 12 files under `ipc/` (the host operations `bots.*` and `find.words`), and the window (`gui/dashboard_ui.rs`, `gui/words_ui.rs`, both `lico_host::bot_find::clean`). The names they use are about 45 (`hist_corpus::{dir, load, doc_text, cover, opened_in, forget, warm, store, read_open_text, sweep, narrow, make_dir, handle_ok, Stamp, ...}`, `bot_find::{MAX_LIMIT, redact, clean, TIME, MAX_QUERY, FileHit, LineHit, files, DEFAULT_LIMIT}`, `bot_index::{forget, Tuning, lower_priority, building}`, `hist_pieces::{bound, Pieces, PIECES_TEXT, MAX_PIECES}`, `bot_corpus::MAX_ROWS` and the constants); step 1 reads the exact list from the compiler.
- Outside the Rust sources: `tests/testmap.toml` lines 306 to 316 (eleven entries, `["host"]`), `spec/bot-index.md` (the spec, read by `tests/test_selection.py`), `spec/host-gui.md` (the row `bot_find` | `clean`), and three Python tests (`test_bot_index.py`, `test_bot_librarian.py`, `test_bot_move.py`) that drive the real program and stay where they are.

## Specification of the component (interface first; each line SEEN IN CODE or PROPOSED)

| Part | Content |
|---|---|
| Name and place | `lico-search 0.0.1`, `components/search/` (PROPOSED; the five modules keep their names, so the diff of a caller is a prefix) |
| Purpose | Find words in the files of a folder and in the said text of the conversations of this machine, with the FM-index units, their manifests and the build of the index on a thread of its own. It owns no session, no socket and no operation of the host; the host operations call it. |
| Public API | `pub mod bot_find; bot_corpus; bot_index; hist_corpus; hist_pieces;` with exactly the names the host and the window use today (SEEN, about 45); whatever is `pub(crate)` and used from the host becomes `pub`, and the rest stays private (PROPOSED; the list is the compiler's, written into SPEC.md in step 1) |
| Invariants | what the 101 tests pin today, unchanged: the query limits and the reading caps, the redaction of what looks like a secret, the manifest and segment formats and their checksums (an old index is still read), the unit size of the conversation index, the narrowing never drops a file that holds the words, the build runs at a lower priority and one at a time per folder |
| Errors | what the functions return today (`Result<_, String>` or `Option`); nothing new crosses the boundary |
| Dependencies | `lico-fmindex` (pinned) and `lico-util` only if a moved line needs it (none does today); the standard library; `serde_json` only if the code uses it (SEEN in step 1) |
| Versioning | adding a name is a patch; changing a format of a file the component writes, or what a function returns for an input it already accepted, is a minor and needs the owner's word; the host pins the version in its manifest |
| Contract tests | the 101 existing unit tests move with their code, under the same names; a short `tests/contract.rs` pins the public names the host uses (one line each) so that removing one is red in the component, not in the host |
| Pattern | none beyond the move: the five modules already form a layer (`bot_find` at the bottom, `hist_*` on top) with no edge to the host, so nothing needs a port; `hist_corpus` and `hist_pieces` name each other and stay in one component |

## Steps

- [x] 1. (done in the move commit `87b7dfa`) The specification `components/search/SPEC.md` and the manifest (`[package.metadata.lico]`, budget), written from the compiler's list of the names used outside.
- [x] 2. (done, `87b7dfa`; the compiler listed the about twenty names made `pub`; the three test-only functions are behind the feature `testing`) The move: the five modules and their six test files go to `components/search/src/` verbatim (tests as `mod tests;` files beside their module, as they are today); the module gates in `lib.rs` of the host are removed; the callers (`ipc.rs`, `ipc/*.rs`, the two window files) name `lico_search::...` in the same commit, because the paths are module prefixes and a rewrite is mechanical; `pub(crate)` becomes `pub` only where the compiler asks.
- [x] 3. (done, `87b7dfa`; the hook also showed two leftovers of M28-P01 in `tests/test_selection.py` and `tests/testmap.toml`, which are fixed in the same commit; the table of `spec/bot-index.md` keeps its bare file names because a unit test compares them with the code) The test map: the eleven `["host"]` lines of `tests/testmap.toml` are replaced by the component's own entry, `tests/test_selection.py` and `spec/bot-index.md` keep the test that holds the spec to the code (it now names the component), `spec/host-gui.md` loses the row `bot_find`; the receipt is recorded (`cargo xtask test lico-search --record`), `check`, `graph` and `verify` run.
- [x] 4. (done, `private/scratch/202612/20261211/00003_m28_p01_measure/`: cold host test build 1,438 MiB, host edit about 945, window edit about 686, tests 2,427; the first run of the host edit appended to a file that had moved out of the host and left a stray file, so it was repeated on `notify.rs`) Re-measure with the method of M28-P01 (largest build process of the cold host test build, the builds after an edit, test counts, release size) and say the numbers as they are.
- [x] 5. (done: `lico 0.9.45 (commit 87b7dfa)` from the clean tree, `~/bin/lico` reads it, the report `doc/reports/202612/20261211/20261211_02_M28-P02_search_cluster_report.md`) The program version 0.9.45 (the one raise of this phase), CHANGELOG, the release program rebuilt and relinked (`~/bin/lico`), the report.

## Acceptance

Every test that exists today exists after, under the same name, in the component; the host count falls by 101 and the component's count rises by 101 plus its contract tests, none lost or weakened; the operations `bots.*` and `find.words` answer as before (the Python tests `test_bot_index`, `test_bot_librarian`, `test_bot_move` and the host tests of `ipc/` pass unchanged); no tracked source over 800 lines; `cargo xtask check` and `verify` are clean; `lico --version` reads the new version without `-dirty`.

## Personal data and security

No endpoint and no stored user data change. The component writes the index files with the same private permissions as today (`write_private`, 0600 files in 0700 folders) and keeps the redaction of secrets in `bot_find::redact`; both are pinned by tests that move with the code and stay unchanged. The check for hidden characters in staged text runs on the new files as on every commit.

## Manual inspection

Nothing to look at on screen: the change is a move. The report names the commands run and their results; the words-search window (`lico find`) is run once by hand on a Bot folder of the repository to show the answer is the same as before the move.

## Risks, said to the owner

- The hook compiles the whole tree in a cold test build; the first attempts will exceed the 1,536 MiB guard until the builds are warm (as in M28-P01): prewarm, then commit. The limit is not raised.
- A rename of a module path inside `ipc/*` touches about 14 files; the compiler finds every one, and none changes behaviour.
- `hist_corpus` reads and writes files in the user's data folder; the move must not change a path or a name of what it writes (the tests pin the file names; an old index must still open).
- The component is 4,949 lines with its tests, large for one component; it is one layer with no edge to the host, which is why it is one phase and not five. If the compiler shows a hidden edge to the host, the phase stops and the edge goes to the owner as three options.

# M28-P05f Report: The Readers Of The Programs' Own Past Records Are A Component (`lico-records`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_15_M28-P05f_records_component_plan.md](../../../plans/202612/20261211/20261211_15_M28-P05f_records_component_plan.md) (1.0.1)
- Branch: `phase/M28-P05f-records-component`, on `phase/M28-P05e-sayings-component` (`9f612dd`); the plan is `aff7b75`
- Program version: 0.9.53

## What was done

| Step | Result |
|---|---|
| S1 the component | `components/records/` (`lico-records 0.0.1`; depends on `lico-agy-store`, `lico-claude-record`, `lico-sayings`, `lico-text`, `lico-util`, `lico-zstd` and `serde_json`): `mod.rs` became `lib.rs` and `agy.rs`, `claude.rs`, `codex.rs`, `until.rs`, `versions.rs`, `window.rs` and the four test files moved with `git mv`; `SPEC.md`; `testing.rs` (feature `testing`: `ID`, the lines of a record as each program writes them, `put`, `said`, `Scratch`, `until_now`); 35 unit tests and `tests/contract.rs` (9 tests: the three programs in one shape, what is refused by name, the registry, the words of every refusal, `to_records`, a compressed rollout and the bound of a tab, the pieces, the deadline, the table of versions). |
| S2 the host | `records/` is `mod.rs` (`name_of`), `check.rs` (`lico records check|chats`, imports from `lico_records`) and `tests.rs` (the five tests that are the host's). Twelve files name `lico_records::...` instead of `crate::records::...`: `chats/{seed,turns,index}` and nine of `ipc/` (`bots_chats`, `bots_pieces`, `bots_read`, `continued` and five test files, one of them `bots_spec_tests`). `chats` takes `lico_zstd::Frames::new` and `lico_zstd::testing::{fixture, raw_frame}` directly: the three one-line wrappers `compressed_stream`, `fixture` and `raw_frame` of `records` are gone. `spec/bot-index.md` (2.1.2) names the component's files, and one stale name (`records/zstd.rs`, moved in P05) now says `lico-zstd`. |
| S3 testmap and selection | The `records` line of the module list says what is left of the module; the reasons of the two fixture entries name the component; `tests/test_selection.py` has `lico-records` in the set for a `Cargo.lock` change and in the set a change of `lico-text` selects (the component depends on it). Nothing is undeclared: the classifier of staged paths names no file that would select everything. |
| S4 receipts | `cargo xtask test lico-records --record` (44 passed, peak 57.3 MiB of 256, 0.46 s of 60); `check`, `graph`, `verify` clean. Nothing below it changed, so no other receipt moved. The biggest cycle of the hubs is 52 modules as before (225 modules, was 234). |
| S5 version | 0.9.53 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone row, the plan (done, 1.0.1). |

## Measured (one run each, said as it is)

| | Before (P05e) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,204 MiB | 1,170 MiB (366 MiB under the bound of 1,536) |
| Build after a host edit | about 806 MiB | about 792 MiB |
| Build after a window edit | 683 and 688 MiB | 685 and 686 MiB (two runs) |
| Tests | 2,495 | 2,504 (926 + 1,074 + 117 + 106 + 55 + 19 + 19 + 44 + 44 + 39 + 17 + 44) |
| Release program | 15,605,136 bytes | 15,493,904 bytes (-111,232, -0.7 percent; built before the commit), 7 warnings (the same) |
| `lico-records` alone | | 44 tests in 0.46 s, build 4.2 s cold, 193 MiB peak for the test build, 57.3 MiB for the run |

None lost. The host went from 1,109 to 1,074 tests: 35 moved whole (19 of `tests.rs`, 6 of `window_tests.rs`, 7 of `zstd_tests.rs`, 3 of `until_tests.rs`) and 5 stayed (the name of a new session, the counts of `records check`, the counts of `records chats`, the folder that is a link in `records check`, and the SHA-256 of what each compressed frame decodes to, which needs the host's hash). 35 moved + 5 stayed = 40, the host's 40 before. The component has 35 + 9 = 44 and the total moves by -35 + 44 = +9 (2,495 to 2,504). The 117 of `lico-board` is the number of tests listed; one of them is ignored, so its receipt says 116 passed.

## The machine's own records, before and after (counts only)

`lico records check --versions` and `lico records chats` were run back to back with the program of P05e (`9f612dd`, built in a scratch worktree) and the program of this phase, each under `pri-io --`:

| | P05e | P05f |
|---|---|---|
| `records check --versions` | claude: 0 read, 1 failed (`folder_is_a_link`); codex: 2,450 conversations, 2,397 read, 45 nothing said, 7 refused by name (`0.174.0` x5, `0.175.0` x2), 1 failed (`too_large`), 28 versions counted; agy: 2,314 conversations, 2,263 read, 51 nothing said, 0 refused, 0 failed | the same, line for line (`diff` empty) |
| `records chats` | claude: 0 cards; codex: 1,702 cards, 748 records of sub-agents, older left out: no | the same (first listing 3.7 s, then 3.6 s) |
| time of `check` | 316 s | 329 s (both under the load of other users; one run each, so not a result) |

What this does not show: the Claude home of this machine is a link (moved in the relocation of 2026-12-03) and Lico refuses a linked record folder by name, so the Claude adapter read no real record in either run. The Claude adapter is pinned by its 9 unit tests and the contract tests, not by this comparison. The 7 refusals and the one record over the bound of Codex are the same as before the move.

## Deviations, said plainly

1. The plan said four tests stay in the host and counted the moved ones wrongly (`19 + 4 + 5 + 3`); the code has five that stay (the SHA-256 test needs the host's hash, which I had counted among the moved) and 35 that move. The plan was corrected (1.0.1) after the move, not before.
2. `Until` and `until` were `pub(crate)` and are `pub` (the host's search takes the deadline from the component); `PIECE_BYTES`, `piece`, `pieces` and `read_codex_bounded` likewise. `plain`, `folder_of`, `title_of` and `open_regular` stay private. No `#[must_use]` or other addition was made: a move only.
3. The release program is 111 KB smaller. As in P05c to P05e I cannot say from the code moved why the size moves by about 100 to 150 KB each phase (the release profile has no link-time optimization, so where a crate boundary falls changes how generic code is repeated and how the codegen units are cut). It is a measure, not a result of the design.
4. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budgets (256 MiB, 60 s) and the 1,536 MiB build guard.

## The shape of the readers after this phase (the owner's picture)

| Program | Reader of its own record | Where |
|---|---|---|
| Claude Code | the conversation as text; the record as `Found` | `lico-claude-record` (P05d) and the adapter `claude.rs` of `lico-records` |
| agy | the SQLite store with its log; the record as `Found` | `lico-agy-store` (P05c) and the adapter `agy.rs` of `lico-records` |
| Codex | the rollouts, plain and compressed | the adapter `codex.rs` of `lico-records` with `lico-zstd` (P05) |
| the three together | the registry `read`, the pieces, the deadline, the measured versions | `lico-records` (this phase) |
| Claude and Codex | what a saying is | `lico-sayings` (P05e) |
| all | the text rules | `lico-text` (P05b) |

The conversation readers of the three programs are components now. `records` in the host has no adapter left: it is the name of a new session and the command that checks the lists of measured versions against the machine.

## Not done

P06 (browser, terminal, agy, local, `conv_archive`), P07, P08. `drift check` before publication is still to be run (P05b to P05f are local and stacked).

# M28-P10 Plan: The Cycle Of 31 Modules, Group A (Thirteen Leaves And Moves, No Port)

- Status: done (all 13 leaves and moves landed in `phase/M28-P10-cycle-leaves`; Approved: OD-224 A, 2026-12-12: P09 to P15 in the order of the analysis report)
- Version: 1.0.1
- Branch: `phase/M28-P10-cycle-leaves` (follows P09, `39d924b`, `lico 0.9.71`)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: [the analysis report](../../../reports/202612/20261212/20261212_05_M28-P08a_remaining_work_analysis_report.md) (section 2, group A)
- Version of the program: raised by one patch (0.9.72) in the last step

## What this phase is for

31 modules of the host library name each other in one cycle, so none of them can become a component. The analysis found that most edges of the cycle name a part of a module that does not belong there (the settings file inside `clipboard`, the codec of a registry record inside `folders`, the rate limits inside `calls`). Group A moves those parts to where they belong: a leaf that names nothing of the cycle, or the one module that uses them. No port and no new method of the registry of parts is needed. The simulation on the saved graph says the cycle falls from 31 modules to 15 and the two-way pairs to 6 (the graph tool says 23 pairs on the real code today; the saved graph of the analysis said 22).

## Rules of every step

- A step is a move: the code goes word for word, with the tests that pin it. A step that would change what the program does stops and is said (its own commit, a test first).
- Before a step the use sites are read on the real code (the analysts read `0dbb8e8`; the tree has moved since). After a step the graph tool says the cycle and the pairs, and the numbers are written in the table below; a step that does not give what the simulation said is looked at, not explained away.
- Where a moved function was pinned only through its callers, a test of its own is written against the code where it is today, before the move.
- A new name in the kernel (`lico-core`) is a patch of the kernel with its receipt recorded again; the components that name the kernel get their receipts recorded again.
- The size of the biggest cycle is pinned by the tests of xtask in four places with four histories; from S1 it is one constant (`BIGGEST_CYCLE`), with the two-way pairs beside it (`TWO_WAY_PAIRS`, not pinned before), and a step that lowers a number lowers its constant in the same commit. Neither is ever raised.
- No file over 800 lines, no lint suppressed, no test weakened, no limit of the gate changed.

## Steps (each ends green, one commit)

| # | Step | Edges of the cycle that go | Simulated / measured cycle, pairs |
|---|---|---|---|
| | today (`cargo xtask graph` at `39d924b`) | | 31, 23 |
| S1 | `valid_session_id` to the kernel's `wire` | `handoff`, `inbox_read`, `ssh_remote`, `worktree` -> `registry` | 29 / 29, 23 |
| S2 | `check_folder` to a leaf `folder_check` | `worktree`, `chats`, `fsview` -> `folders` | 27, 21 |
| S3 | the safe open of a file and the PNG header to leaves (`safe_open`, `png_head`) | `capture`, `pasted`, `computer` -> `clipboard` | 25, 20 |
| S4 | the host's settings file to a leaf (`host_settings`); `apply_settings` to `admin`, its only owner | `mcp`, `notify`, `native`, `pane`, `screentools` -> `clipboard`; `clipboard` -> `folders`, `pane` | 23, 19 |
| S5 | the codec of a registry record to a leaf (`settings_record`) | `registry` -> `folders` | 22, 18 |
| S6 | `unbound_codex_home` into `native`; `entries` and `counted` into `native_entries` | `native` -> `chats` | 21, 17 |
| S7 | `start_provider_session` into `new_session`, its only caller | `folders` -> `chats` | 21, 17 |
| S8 | SSH vs local preparation dispatch in `new_session` (`ssh_remote` -> `folders` gone; `fsview` out since S2) | `ssh_remote` -> `folders` | 19, 17 |
| S9 | `waits_for_person` and `starts_later` to the kernel (`lico-core 0.0.3`) | `transfer` -> `pending`; `pending` -> `screentools` | 19, 15 |
| S10 | the folders of the captures to a leaf (`capture_files`) | `computer`, `pane` -> `screentools` | 19, 15 |
| S11 | the socket client of the command line to a leaf (`client`); `real_screen_cli` out of `computer::real` | `computer`, `vdisplay` -> `cli`; `cli` -> `computer` | 16, 13 |
| S12 | `memory::annotate`'s `vdisplay::info` lookup into its part (`parts::Memory`) | `memory` -> `vdisplay` | 16, 12 |
| S13 | the rate limits and the card lines of `calls` to a leaf (`call_limits`) | `create`, `history`, `llm`, `computer`, `screentools`, `pane` -> `calls` | sim 15, 6 / real 15, 7 (6 inside + `login`/`signin`) |
| S14 | Version 0.9.72, the report, the release program rebuilt | | 15, 7 |

## Not in P10

The four methods of the registry of parts (P11), the splits of `calls`, `mention` and `transfer` and the small cycle `login`/`signin` (P12). The same stamp of a file (time and size) that four readers keep, found in P09: the phase of the duplicated logic.

## Acceptance

The graph tool on the real code: the biggest cycle is 15 modules or fewer and the pairs 6 or fewer, or the step that fell short is named with its reason; every moved test passes unchanged; no behaviour of the program changed; the suite and the hook within their limits.

## Risks, said before they happen

- The order inside `apply_settings` (the cues of the panes cleared, then the folder remembered, which can refuse, then the write) is kept as it is, with a test of that order before the move.
- `start_provider_session` holds the lock of the session on its failure path; the order and the scope of the lock move with it.
- `die` and the exit codes 1, 2, 3 and 4 of the command line are a contract; the client moves unchanged and the Python tests that run the program are the pin.
- `host_settings` is 666 lines when moved and `cli.rs` 759 today: the sizes are checked before each move, and a test file is split first where a move would pass 800.

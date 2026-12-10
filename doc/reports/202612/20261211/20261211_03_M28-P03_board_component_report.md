# M28-P03 Report: The Decision Board Is The Component `lico-board`

- Status: built locally (2026-12-11); the owner's reading is open; not pushed
- Version: 1.0.0
- Plan: [20261211_03_M28-P03_board_component_plan.md](../../../plans/202612/20261211/20261211_03_M28-P03_board_component_plan.md) (1.0.1)
- Branch: `phase/M28-P03-board-component`, stacked on `phase/M28-P02-search-cluster`; program `lico 0.9.46`; component `lico-board 0.0.1`

## Steps and commits

| Step | Commit | What |
|---|---|---|
| plan | `2682071` | plan 1.0.0: what moves, the interface first, the risks |
| S1-S5 | `9307414` | one commit: `components/board/` (`board/`, `tools_decision/` and `decision_tell/` verbatim with their test files, `SPEC.md`, manifest, 5 contract tests, receipt); `board_ops`, `ipc/decisions.rs`, `ipc/decision_tick.rs` and the host tests name `lico_board::...`; `now_ms` made `pub`; `scratch` behind the feature `testing`; the three module lines of `tests/testmap.toml` gone; the host no longer depends on `rusqlite`; `lico 0.9.46`; the agy pin of `tests/test_agy_adapter.py` moved to 1.5.28 |

## Acceptance

| Item | Result |
|---|---|
| Interface written before the move | MET in the sense of the plan: the plan carries the table, `SPEC.md` is in the move commit; the contract tests were written after the move (deviation below) |
| Every test exists after under the same name, in the component | MET: 112 moved, the host count fell from 1,380 to 1,268, the component lists 117 (112 + 5 contract; 116 run and the one started as a child by `a_killed_writer_leaves_a_database...`, which asserts that the child made progress), none lost or weakened |
| The operations `decision.*`, `board.*`, `project.*` and the tool `decision` answer as before | MET by the suite: the host tests of `board_ops` and `ipc/` and `test_board_cli.py` passed unchanged; I did not open the Dashboard on the owner's display |
| No tracked source over 800 lines; `xtask check`, `verify` clean | MET |
| `lico --version` without `-dirty` | MET: `lico 0.9.46 (commit 9307414, ...)`; `~/bin/lico` is the link to `target/release/lico` |
| No `allow`, no allowlist entry, no test weakened | MET |

## Measure, said as it is (one run each)

| What | Before (M28-P02) | After |
|---|---|---|
| Cold test build of the host library, largest rustc process | 1,438 MiB | 1,331 MiB (205 MiB under the 1,536 MiB bound) |
| Test build after an edit of a host source (`notify.rs`) | about 945 MiB | about 911 MiB |
| Test build after an edit of a window source | about 686 MiB | 684 MiB (726 in the first run of the sequence; the repeat read 684) |
| Biggest cycle of the hubs | 54 modules | 54 modules (the board was never in it) |
| Tests | 2,427 | 2,432 (926 window + 1,268 host + 117 board + 106 search + 15 util) |
| Release program | 15,351,856 bytes | 15,407,568 bytes (+0.36 percent) |
| Release build from a clean commit | 50 s, 883 MiB | 1 min 32 s, 863 MiB (wall time depends on the load of the machine; not a finding about the code) |
| Warnings of the release build | 8 | 8 |

## Deviations, said plainly

- The characterization is the 112 unit tests that moved verbatim; the contract tests came after the move. One warning in a moved test (`let mut b` that never needed `mut`) was fixed as the move was made.
- The first run of the hook's suite failed on a thing that is not this phase: the installed `agy` updated itself from 1.5.27 to 1.5.28 and `tests/test_agy_adapter.py` asks the live program. I moved the pin in the seven files that carry it, ran that test against the live program (8 passed) and said so in the commit. A second failure in the same run, a speed test of the remote discovery (`median < 300 ms`), passed on the next run; it depends on the load of the machine.
- A plan commit raced with my reading of its log; the commit had gone through, and the retry found nothing to commit. I also staged the untracked drift-check plan once by a broad `git add` and unstaged it before the commit; it stays untracked and awaits the owner.
- `decision_tell` and `tools_decision` joined the board because they name only it; `board_ops` could not, since it names `driver` and `core::Shared`. It moves with the hub cut (P07).

## What the owner reads

Nothing on screen changed. The database file, its mode, its migrations and its append-only rules are the same code with the same tests, so a board written by 0.9.45 is read by 0.9.46.

## Next

M28-P04: the bots tree, a plan before code (survey first: which of `bots`, `bot_cli`, `bot_memory` and the rest are leaves).

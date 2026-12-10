# M28-P04 Report: The Pinned Bots Are The Component `lico-bots`

- Status: built locally (2026-12-11); the owner's reading is open; not pushed
- Version: 1.0.0
- Plan: [20261211_04_M28-P04_bots_component_plan.md](../../../plans/202612/20261211/20261211_04_M28-P04_bots_component_plan.md) (1.0.1)
- Branch: `phase/M28-P04-bots-component`, stacked on `phase/M28-P03-board-component`; program `lico 0.9.47`; component `lico-bots 0.0.1`

## Steps and commits

| Step | Commit | What |
|---|---|---|
| plan | `0ac4ecf` | plan 1.0.0: what moves, the interface first, the risks |
| S1-S5 | `f868a9c` | one commit: `components/bots/` (`bots`, `bot_memory`, `bot_cli` and two test files verbatim, `SPEC.md`, manifest, 6 contract tests, receipt); the host files name `lico_bots::...`; the `slash` assertion moved to `slash_tests`; the five module lines of `tests/testmap.toml` gone; `lico 0.9.47` |

## Acceptance

| Item | Result |
|---|---|
| Interface written before the move | MET in the sense of the plan: the plan carries the table, `SPEC.md` is in the move commit; the contract tests came after the move |
| Every test exists after under the same name, in the component | MET: 49 moved, the host count fell from 1,268 to 1,220 (49 fewer, one new), the component lists 55 (49 + 6 contract), none lost or weakened |
| The test that touched `slash` keeps every assertion | MET: the component keeps the words of the note, the host test `the_head_of_a_note_update_is_the_one_the_start_note_of_a_bot_describes` keeps the head |
| Operations `bot.*` and the Python tests of the Bots pass unchanged | MET by the suite (chunked run, 6 chunks of 187 test files, all exit 0) |
| No tracked source over 800 lines; `xtask check`, `verify` clean | MET (`bots.rs` is 770 lines) |
| `lico --version` without `-dirty` | MET: `lico 0.9.47 (commit f868a9c, ...)`; `~/bin/lico` is the link to `target/release/lico` |
| No `allow`, no allowlist entry, no test weakened | MET |

## Measure, said as it is (one run each)

| What | Before (M28-P03) | After |
|---|---|---|
| Cold test build of the host library, largest rustc process | 1,331 MiB | 1,286 MiB (250 MiB under the 1,536 MiB bound) |
| Test build after an edit of a host source (`notify.rs`) | about 911 MiB | about 894 MiB |
| Test build after an edit of a window source | 684 MiB | 685 MiB |
| Biggest cycle of the hubs | 54 modules | 54 modules |
| Tests | 2,432 | 2,439 (926 window + 1,220 host + 117 board + 106 search + 55 bots + 15 util) |
| Release program | 15,407,568 bytes | 15,429,648 bytes (+0.14 percent) |
| Release build from a clean commit | 1 min 32 s, 863 MiB | 1 min 0 s, 849 MiB (load-dependent) |
| Warnings of the release build | 8 | 8 |

## Deviations, said plainly

- The characterization is the 49 unit tests that moved verbatim; the contract tests came after the move.
- This cut is small: 1,546 lines, and the cold build moved by 45 MiB. The big wins are behind the hub cut (P07); this phase is mostly about ownership of the tests.
- The only edit of a test is the split of one assertion block to the host, said above.

## What the owner reads

Nothing on screen changed. `bots.json` and the notes have the same format and modes; a record written by 0.9.46 is read by 0.9.47.

## Next

M28-P05: the records (the first cut that needs ports), a survey and a plan before code.

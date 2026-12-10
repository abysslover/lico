# M28-P01 Report: The Small Shared Leaves Are The Component `lico-util`

- Status: built locally (2026-12-11); the owner's reading is open; not pushed
- Version: 1.0.0
- Plan: [20261210_09_M28-P01_shared_leaves_plan.md](../../../plans/202612/20261210/20261210_09_M28-P01_shared_leaves_plan.md) (1.0.2)
- Branch: `phase/M28-P01-shared-leaves`; program `lico 0.9.44`; component `lico-util 0.0.1`

## Steps and commits

| Step | Commit | What |
|---|---|---|
| plan | `b153533` | plan 1.0.0 (draft): what moves, what does not (`procs` is not a leaf), the interface first |
| S1-S3 | `fadeb8f` | one commit: `components/util/` (SPEC.md, manifest, receipt, 15 tests) and the move of base64, hex, knob, `random_hex`, `size_text`, `trim_heap`, the shape check of a path with `dropped`, and the synthetic payload makers; the host kept one-line re-exports; `lico 0.9.44` |
| S4 | `4dc4fa0` | the 91 caller files name `lico_util::...`; the host modules `base64`, `payload`, `knob` and every re-export are gone; `lico-gui` depends on the component itself; `spec/host-gui.md` lists 8 names and 2 modules fewer; the cycle ratchet 56 to 54 |
| S5 | `8cf59dd` | plan 1.0.2, CHANGELOG, the milestone row, the measure |

## Acceptance

| Item | Result |
|---|---|
| Interface written before the move | MET in the sense of the plan: `SPEC.md` is in the same commit as the code and was written from the real signatures; the order "pin first, move after" was not kept (deviation below) |
| Every moved item is verbatim | MET: the 15 tests pass on the same bytes; no function body changed (the four `#[allow(dead_code)]` lines the moved code carried are gone, a public function of a library needs none) |
| The window crate names no host path for these items | MET: `spec/host-gui.md` 22 modules / 57 names became 20 / 49 |
| Tests: none lost, none weakened | MET: 926 (window) + 1,481 (host) + 15 (`lico-util`) = 2,422; before 926 + 1,485 = 2,411; the 4 workload tests of the synthetic makers moved to the component, 11 contract tests are new |
| `cargo xtask check` / `verify` | MET: "the components are in order", "every receipt matches its inputs" |
| No `allow`, no allowlist entry, no test weakened | MET; one ratchet was tightened (56 to 54), not loosened |
| `lico --version` on the rebuilt program | MET: `lico 0.9.44 (commit 8cf59dd, ...)`, no `-dirty`; `~/bin/lico` is the link to `target/release/lico` and reads it |

## Measure, said as it is (one run each)

| What | Before | After |
|---|---|---|
| Cold test build of the host library, largest rustc process | 1,573 MiB (37 MiB over the bound) | 1,534 MiB (2 MiB under the 1,536 MiB bound; a margin that small is not a result to lean on) |
| Test build after an edit of a host source | about 1,016 MiB (M26-P03 probe) | about 1,033 MiB |
| Test build after an edit of a window source | about 686 MiB (M26-P03 probe) | about 683 MiB |
| Biggest cycle of the hubs | 56 modules | 54 modules |
| Tests | 2,411 | 2,422 |
| Release program | 15,272,880 bytes | 15,280,400 bytes (+0.05 percent) |
| Release build from a clean commit (2 jobs, `pri-heavy`) | 1 min 32 s, 914 MiB | 2 min 27 s, 941 MiB (the machine was loaded; not a finding about the code) |
| Warnings of the release build | 9 | 9 (the same nine: 6 in the host, 3 in the window) |

So the cut does what the plan said and no more: the small leaves are out of the host and the cold build of the host library dropped about 40 MiB, enough to be under the bound for the first time, but only just. The builds after an edit did not change.

## Deviations, said plainly

- The characterization tests were written in the same commit as the move, against the moved code (every function moved verbatim), not before it. The order of the method was not kept.
- Steps S1 to S3 are one commit, not one per module: the modules are 5 to 100 lines each, so a commit per module would have cost eight full receipts for nothing.
- The first attempt of S3 failed the public guard (a fixture path with a home directory in `components/util/tests/contract.rs`) and the build-peak guard (a cold rebuild at 1,816 MiB; prewarm first, then commit); the first attempt of S4 failed the same guard on `browser/profile.rs` (the guard reads the whole staged file) and the cycle ratchet (54, not 56). The fixtures were reworded and the ratchet tightened; the guards were not touched.
- My first measure of a window edit appended to a path that does not exist (`src/host/gui/src/row.rs`) and left a stray file that stopped the next commit; I removed it and repeated the measure on `src/host/gui/src/gui/row.rs` (683 MiB).
- I did not name the two modules that left the cycle of the hubs; the count went from 56 to 54 and the edges through the moved items are gone, which is the whole of what I know.
- The tests of `browser/map.rs` and `memory.rs` that test moved functions stayed where they were and now call the component, so no test is dropped; whether they should move to the component (they overlap its contract tests) is a later tidy-up, not decided here.

## What the owner reads

Nothing on screen changed: the window is the same code and the host answers the same. I did not open the window on the owner's display.

## Next

M28-P02: the search cluster (`bot_find`, `bot_corpus`, `bot_index`, `hist_corpus`, `hist_pieces`) with `lico-fmindex`, a plan before code. `procs` stays for P06.

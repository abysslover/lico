# M26-P01 Report: `fmindex` Is The Component `lico-fmindex 0.0.1`

- Status: built locally (2026-12-10); the owner's reading is open; not pushed
- Version: 1.0.0
- Plan: [20261210_04_M26-P01_first_crate_fmindex_plan.md](../../../plans/202612/20261210/20261210_04_M26-P01_first_crate_fmindex_plan.md) (1.0.3)
- Branch: `phase/M26-P01-fmindex-crate`; program `lico 0.9.41`

## Steps and commits

| Step | Commit | What |
|---|---|---|
| S1 | plan and the version rules | `c1fead8` makes the version rules a specification (`spec/versioning.md`) with a test that refuses a new component not at `0.0.1`, a lowering, and a minor or major step without the owner's words |
| S2 | `4aa4dc1` | the present pinned by three contract tests (the public names, the eleven error words, a cut or flipped image is an error and never a panic) |
| S3 | `833c74e` | the move to `components/fmindex/` (a move only), `SPEC.md`, the feature `testing`, the receipt (23 passed) |
| S3 (tool) | `464af46` | a removed file of a module that left the tree no longer selects the whole suite |
| S3b | `1ce5ddf` | the `Uses` list of the host (section 13.1 of the Bot index spec) and the audit of the consumers' tests |
| S5 | `8c5637d` | a run of unit tests with module filters in which no test ran is a failure |
| S6 | `d4748f2` | the identity of the build sees `components/` |
| S7 | the plan, section Measured | the measure |
| S8 | `20ef7ec` | `lico 0.9.41`, CHANGELOG, the release program rebuilt and relinked |

## Acceptance

| Criterion | Result |
|---|---|
| `cargo xtask check` and `graph` pass; `lico-fmindex` has no edge into `lico` | passed at `833c74e` (447 modules in the graph, 451 less the four of `fmindex`) |
| `cargo xtask test fmindex` inside its budget with a receipt | 23 passed, tests 1.67 s, peak 8 MiB of 256 MiB, compile 1.0 s |
| the moved tests and the new ones pass in the component | 20 moved, 3 new contract tests, 23 in all |
| no test of the host was deleted or weakened | `lico` runs 2,397 unit tests against 2,420 before: exactly the 23 that moved; the audit of the 60 tests of the consumers moves none (plan, "Audit of the consumers' tests") |
| the hook passes inside its limits | every commit of the phase passed the hook; two needed a prewarm of the build because a cold test build peaks over 1,536 MiB (nothing was raised) |
| the measure is in the report | below |
| the binary behaves the same | the unit tests of the consumers pass (`bot_corpus`, `bot_index`, `hist_corpus`, the Bot index spec); the release program was rebuilt from `20ef7ec` and `~/bin/lico --version` says `lico 0.9.41 (commit 20ef7ec, ...)` with no `-dirty`; the window tests of the Bot search were not run again on a private host (no screen or behaviour changed, and the suite's own window tests were green in the receipts of S8) |

## Measure (step 7)

See "Measured" in the plan: the largest build process, cold 2,337.5 to 2,322.5 MiB (-0.6 %), rebuild after a host edit 1,615.6 to 1,608.5 MiB (-0.4 %), binary 135,269,304 to 134,930,648 bytes (-0.25 %), tests 40.7 to 40.1 s; 1,490 of 131,204 host lines (1.1 %) moved. The method's noise is about 2 percent (27 MiB between two builds of the same text), so there is **no measurable change** and the gate is still over its bound by about 70 MiB after a host edit. This is the saving the plan expected; the next phase for the bound is the `gui` crate.

## Mutations (each shown to fail the new test)

- The three contract tests of S2: an extra public name, a renamed error word, the length check removed, the shift check removed, each killed by the test it is for. One survived honestly: removing the check of a transform byte that is no symbol, a defence in depth that `position` guards a second time (documented in the plan).
- S3 selection fix, S5 zero-test guard and S6 identity each have a test that fails when the change is taken out and passes with it.

## Deviations from the plan, said plainly

1. The zero-test guard is narrower than the plan: it judges only the unit-test job of the host (module filters after `--`, a log that says `test result` and no test passed), and not any run of tests.
2. The selection of tests got a branch the plan did not name: a removed file of a module that is no longer in the test map is inert (S3 tool commit), because the removed paths of the old `fmindex` selected the whole suite and the hook could not finish in 300 s.
3. Three of the five test-support names of the plan were test-only code before (`from_bytes`, `len`, `places`), the error words are eleven and not what the first draft said; the plan was corrected from the code.
4. A first run of the receipt chunks stopped at `tests/test_agy_peers.py` (a 10 s wait timed out while four workers shared the host); alone it passes in 1.7 s and the rerun was green. A flaky timeout, not changed.
5. In the measure, one test (`the_host_is_unchanged_by_jobs`) fails in both worktrees because a bare worktree has no release program; it is the same on both sides and not a result.

## Open for the owner

Reading of this report; push, pull request and merge; the plan for P02 and P03 (the `gui` cut needs its own card); closing the card OD-220 when the owner has read it.

# M28-P02 Report: The Words Search Is The Component `lico-search`

- Status: built locally (2026-12-11); the owner's reading is open; not pushed
- Version: 1.0.0
- Plan: [20261211_01_M28-P02_search_cluster_plan.md](../../../plans/202612/20261211/20261211_01_M28-P02_search_cluster_plan.md) (1.0.1)
- Branch: `phase/M28-P02-search-cluster`, stacked on `phase/M28-P01-shared-leaves`; program `lico 0.9.45`; component `lico-search 0.0.1`

## Steps and commits

| Step | Commit | What |
|---|---|---|
| plan | `d7ebd0c` | plan 1.0.0: what moves, the interface first, the risks |
| S1-S5 | `87b7dfa` | one commit: `components/search/` (the five modules and their six test files verbatim, `SPEC.md`, manifest, 5 contract tests, receipt); the host operations and the two window files name `lico_search::...`; about twenty names made `pub`; the three test-only functions behind the feature `testing`; the eleven module lines of `tests/testmap.toml` and the three left by P01 are gone; `spec/host-gui.md`, `spec/bot-index.md` 2.1.1; `lico 0.9.45` |

## Acceptance

| Item | Result |
|---|---|
| Interface written before the move | MET in the sense of the plan: `SPEC.md` is in the move commit, written from the compiler's list of the 71 names used outside; the order "pin first, move after" was not kept (deviation below) |
| Every test exists after under the same name, in the component | MET: 101 moved, the host count fell from 1,481 to 1,380 (101 fewer), the component lists 106 (101 + 5 contract), none lost or weakened |
| The operations `bots.*` and `find.words` answer as before | MET by the suite: the host tests of `ipc/` and the three Python tests (`test_bot_index`, `test_bot_librarian`, `test_bot_move`) passed unchanged; I did not run `lico find` by hand on the owner's display |
| No tracked source over 800 lines; `xtask check`, `verify` clean | MET: "the components are in order", "every receipt matches its inputs"; the largest moved file is `hist_corpus.rs` with 660 lines |
| `lico --version` without `-dirty` | MET: `lico 0.9.45 (commit 87b7dfa, ...)`; `~/bin/lico` is the link to `target/release/lico` |
| No `allow`, no allowlist entry, no test weakened | MET |

## Measure, said as it is (one run each)

| What | Before (M28-P01) | After |
|---|---|---|
| Cold test build of the host library, largest rustc process | 1,534 MiB | 1,438 MiB (98 MiB under the 1,536 MiB bound) |
| Test build after an edit of a host source (`notify.rs`) | about 1,033 MiB | about 945 MiB |
| Test build after an edit of a window source | about 683 MiB | about 686 MiB |
| Biggest cycle of the hubs | 54 modules | 54 modules (the cluster was never in it) |
| Tests | 2,422 | 2,427 (926 window + 1,380 host + 106 search + 15 util) |
| Release program | 15,280,400 bytes | 15,351,856 bytes (+0.47 percent) |
| Release build from a clean commit (2 jobs, `pri-heavy`) | 2 min 27 s, 941 MiB | 50 s, 883 MiB (the earlier figure was taken on a loaded machine; neither is a finding about the code) |
| Warnings of the release build | 9 | 8 (a function the host never called, `hist_corpus::usable`, is public in the component, so the compiler no longer reports it) |

So this cut is the first that moves the cold build clearly: the host library compiles and tests 4,949 lines less, the margin under the bound is now 98 MiB instead of 2, and an edit of a host source rebuilds a smaller library.

## Deviations, said plainly

- The characterization is the 101 unit tests that moved with the code (verbatim); the contract tests were written after the move, against the compiler's list of names, not before it.
- The first attempt of the commit failed twice, both times in the hook and both my doing: `tests/test_selection.py` and `tests/testmap.toml` still carried what M28-P01 left behind (the modules `base64`, `knob` and `payload`, and the list of components that a change of `Cargo.lock` runs, which lacked `lico-util`; the P01 commits did not select that test), and the table of `spec/bot-index.md` was compared with the code by file name, which my path rewrite broke; I reverted the rewrite and wrote the new location in section 15 instead. Both are fixed; no guard was touched.
- My first measure of a host edit appended to `bot_find.rs`, a path that had just moved out of the host, so it created a stray file and measured nothing; the release was built dirty from it. I removed the file, repeated the host edit on `notify.rs` and rebuilt the release from the clean commit. The same mistake was made in P01 for a window path; the probe now edits files that exist.
- The about twenty names made `pub` are not all used by the window; they are what the host operations and their tests need, and the contract test names the 71 that are used from outside. Narrowing them again (a `pub(crate)` that is only for the component's own tests) is a later tidy-up.
- The `hist_corpus` tests that the host's `ipc` tests use (`forget`, `opened_in`, `Manifest::docs`) are behind the feature `testing`; the production build contains none of them.

## What the owner reads

Nothing on screen changed. The Bot index and the words search answer as before; the index files it writes and reads have the same names and format (the unit tests that pin them moved unchanged), so an index made by 0.9.44 is read by 0.9.45.

## Next

M28-P03: the board family, a plan before code. `procs` stays for P06.

# M28-P06b Report: The Calendar Conversion Is In `lico-util`, And The Copy Of The Programs' Conversations Is A Component (`lico-archive`)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_19_M28-P06b_archive_component_plan.md](../../../plans/202612/20261211/20261211_19_M28-P06b_archive_component_plan.md) (1.0.1)
- Branch: `phase/M28-P06b-archive-component`, on `phase/M28-P06a-procs-component` (`c5e0120`); the plan is `c386edc`
- Program version: 0.9.55

## What was done

| Step | Result |
|---|---|
| S1 `lico-util 0.0.5` | `time::{civil, utc_offset, Civil}` (the glibc `struct tm` and `localtime_r` stay private) moved by hand from `transfer.rs` into `time.rs`; the nine-case test moved to the contract tests of the crate and two new ones were added (`civil` is the inverse of `parse_iso8601_ts` over 409 times from 1970 to 2100 with three offsets, written out as ISO text and read back; `utc_offset` is under a day and the same on a second ask). `SPEC.md` (title, two API rows, invariant I6e, the versioning sentence) and the manifest are 0.0.5. |
| S2 the callers | `lico_util::time::...` in `transfer` (three uses), `continuation`, `ipc/{continued,bots_read,find_words}`, `conv_archive`, and the window's `gui/{blocks,times,scroll_oracle,times_oracle,times_tests}.rs`; `transfer` keeps no re-export. The moved test left `transfer/tests.rs`. |
| S3 the component | `components/archive/` (`lico-archive 0.0.1`; depends on `lico-util` and `serde_json`): `copy`, `manifest`, `pass`, `schedule`, `sha256`, `sources`, `tests` moved with `git mv`, `mod.rs` became `lib.rs`; `SPEC.md`; 27 unit tests (moved whole) and `tests/contract.rs` (7 tests). The public names are `run`, `start_schedule` and `sha256::{Sha256, hex_of}`; `pass`, `Config`, `Report`, `report_lines`, `status_lines`, `bytes_text`, `DEFAULT_EVERY_SECS` and `USAGE` were `pub` in a module nobody else named them from and are private (no warning in either build says one was needed). Budget 256 MiB and 30 s (the run takes 2.2 s and 23 MiB). |
| S4 the host | `pub mod conv_archive` is gone; `host.rs` starts the schedule through `lico_archive::start_schedule`; `records/tests.rs` takes the hash from the component; `hostd/Cargo.toml` names the component. The executable reaches the command through a new one-line module `archive_cli` (`pub use lico_archive::run;`), see deviation 1. |
| S5 testmap, receipts, version | the `conv_archive` line of `tests/testmap.toml` is replaced by `archive_cli = ["cli", "host"]`; `tests/test_selection.py` has `lico-archive` in the set for a `Cargo.lock` change; seven receipts recorded again (`lico-util`, `lico-archive` and the five that depend on `lico-util`: `lico-text`, `lico-agy-store`, `lico-claude-record`, `lico-sayings`, `lico-records`); `check`, `graph`, `verify` clean; 0.9.55 in the three packages, `Cargo.lock`, README, the two tests that pin it, CHANGELOG, the milestone row, the plan (done, 1.0.1). |

## Measured (one run each unless said, said as it is)

| | Before (the cold peak: the commit before, run again in this session; the other rows: P06a's report) | After |
|---|---|---|
| Cold test build of the host library (peak) | 1,172 MiB | 1,142 MiB (394 MiB under the bound of 1,536) |
| Build after a host edit | 792 MiB (P06a) | 767 MiB |
| Build after a window edit | 686 and 687 MiB (P06a) | 686 and 683 MiB (two runs) |
| Component test builds | | `lico-archive` 204 MiB, `lico-util` 145 MiB |
| Tests | 2,514 | 2,523 (926 + 1,045 + 117 + 106 + 55 + 22 + 19 + 44 + 44 + 39 + 17 + 44 + 11 + 34) |
| Release program (built the same way, in the dirty tree, 2 min 16 s, 818 MiB peak) | 15,575,248 bytes | 15,556,048 bytes (-19,200, -0.1 percent), the same 6 warnings (3 in the host library, 3 in the window) |
| `lico-archive` alone | | 34 tests in 2.2 s, peak 23 MiB for the run, 204 MiB for the test build |
| `lico-util` alone | 19 tests | 22 tests in 0.02 s, peak 3.2 MiB |
| Host graph | 224 modules, biggest cycle 52 | 217 modules, biggest cycle 52 |

None lost. The host went from 1,073 to 1,045 listed tests: 27 of `conv_archive` and the one of the calendar conversion moved. `lico-util` has 3 more (the moved one and two new), `lico-archive` has 34 (27 moved and 7 new), so the total moves by -28 + 3 + 34 = +9 (2,514 to 2,523).

## `lico archive` before and after, on a private home

The same script (`private/scratch/202612/20261211/00003_m28_p01_measure/compare_archive_p06b.sh`) ran the executable of the commit before (a debug build in a scratch worktree) and of this tree on two private homes of invented files (one conversation of each program and a link that points nowhere): no folder, a bad flag, `--set-dir`, a dry run, a pass, a second pass and `--status`. The standard output of the two is identical line for line except the name of the private folder (`diff` has two lines, both the folder), the exit codes are identical (2, 1, 0, 0, 0, 0, 0), the three copies are byte for byte identical, and the time lines that pass through the moved `civil` and `utc_offset` (the last change in the status) are the same. The owner's own home was never read.

## Deviations, said plainly

1. **A module the plan did not have: `archive_cli`.** The plan said `main.rs` takes `lico_archive::run`. The selection of tests (`select` in `lico_measure.testmap`) says that a change of a component selects its own tests and those of the host modules that name it, and `main.rs` counts as the module `unified`, which every test of the binary runs through; of the 29 components, this one alone would have selected `unified`, so every later change of `lico-archive` would have asked for the whole binary's tests and breached the 300 s of the hook. A one-line module (`pub use lico_archive::run;`, in the testmap `["cli", "host"]`, as `conv_archive` was) makes the executable reach the command through a host module like every other command, and the selection is what it was. The cost is one module of one line in a host that is meant to be thin; the other way was `cli::run`, which strips a `--socket` argument before it looks at the command and so would have changed the answer of `lico archive --socket`.
2. **The mask hid a mistake in the first version of the contract test.** With the folder of the archive opened to `0755` by a changed line, all seven tests passed, because the shell that ran them has a mask of `0077`. The test now sets the mask to `0o022` before it checks the modes, and fails on that change and on the setting file opened to `0644`. Four changes in all were tried against the contract tests (a link followed, folder `0755`, setting `0644`, a dry run that writes its record); the other tests, 27 moved and the rest of the new ones, were not mutated.
3. **The cold peak of the commit before is 1,172, not the 1,211 and 1,216 that P06a measured for the same code.** P06a's report said the move of 98 lines raised the cold peak by 45 MiB and did not find why. This session measured the commit that holds that code, with the same script, at 1,172, and this phase at 1,142. The plain reading is that the build of one tree varies by at least 45 MiB from one run to the next (the order the compiler's processes overlap in), so neither the +45 of P06a nor the -30 of this phase is a result; the bound that binds, 1,536 MiB, holds with 394 MiB to spare. The "likely cause" of P06a (another cut of the codegen units) is not supported by this.
4. The release program is 19 KB smaller; as in the phases before I cannot say from the code moved why it moves by so little or so much each phase.
5. Nothing was raised or bypassed: the commit hook keeps its 300 s cap, the component budgets and the 1,536 MiB build guard.

## Open observations (not done here)

- `bytes_text` of the archive formats sizes almost like `lico_util::size::size_text` but not exactly; merging them would change the text of a status line, so it is left (the plan's risk, kept).
- Five other modules keep a private copy of `O_NOFOLLOW`; `lico-archive` takes it from `lico_util::flags` already.
- The `external` line of the `lico-util` `SPEC.md` ("depends = [], external = []") says no external program while the manifest names `mkfifo` (the contract test uses it); an older mismatch, not touched in this phase.

## Not done

P06c to P06f, P07, P08. `drift check` before publication (P05b to P06b are local and stacked).

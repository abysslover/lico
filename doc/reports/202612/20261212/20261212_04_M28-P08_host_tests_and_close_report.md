# M28-P08 Report: The Host's Tests Looked At Once More, The Build-Size Account, And What M28 Changed

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.1 (three statements corrected by the analysis report of the same day, see the end)
- Plan: [20261212_03_M28-P08_host_tests_and_close_plan.md](../../../plans/202612/20261212/20261212_03_M28-P08_host_tests_and_close_plan.md) (1.0.0)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Branch: `phase/M28-P07-hub-ports` (P07g is `6ee2211`)
- Program version: 0.9.70
- Approved: OD-222 A (2026-12-11)

## What was done

| # | Item | Result |
|---|---|---|
| 1 | `cargo xtask system` ran no entry | The runner compiled the tests of the program crate (`-p lico --bin lico`), where none of the ten entries of `tests/system_tests.toml` lives (they are `#[ignore]` tests of the host library `lico_host`). It now compiles `--lib -p lico-host --features install_seam` and takes the `lico_host` test binary. A guard in `tools/xtask/tests/tools.rs` says that each entry names an ignored test of a file of the host library and that the runner compiles that library (a mutant that puts the old arguments back fails it). A real run: **all 10 passed**, 0.2 s to 23.2 s each (the longest is the browser test that watches that nothing polls), limit 60 s. |
| 2 | A moved test left a process behind | The leak test of `lico-terminal` started a copy of `sleep` named `agy` and let it run for 30 s after the test. It now finds the copy's processes by its path, kills them, waits until they are gone and asserts what the held agent answers. `lico-terminal` runs with no "left behind" notice (it printed one on every run before); 45 tests pass. The receipt is recorded again. |
| 3 | Tests wrote `Config` (25 fields) and `Shared` (11) by hand | `src/host/hostd/src/test_shared.rs` holds `config`, `shared_with(cfg)`, `shared` and `shared_with_empty_slots`; 14 files use it (the three whose values differ, `ssh`, `fsview` and `transfer`, keep their own `Config` and call `shared_with`). A guard says that only `host.rs` and `test_shared.rs` write a `Shared` by hand. The host suite is the same **841 tests** (13 ignored), green. |
| 4 | Pixel functions of the window pinned only by an oracle | Done in P07g (8 tests; its report names the one change left alive). |
| 5 | The cost of the gate | Below. |
| 6 | The size of the build | Below. |
| 7 | The 23 two-way pairs | Below. |
| 8 | What M28 changed | Below. |

No behaviour changed. The only changes outside tests are the arguments of the system runner in `tools/xtask/src/main.rs`.

## The cost of the gate (measured from the hook's own logs)

The commit hook runs the warm notices and the hidden-character test, the prewarm of the suite builds, the chunks of the Python tests and then the pre-commit suite, within 300 s and 15 s per test.

| | Result |
|---|---|
| Last commit that passed (P07g, `6ee2211`) | pre-commit suite: 0 tests run, **187 skipped by receipt, 51.8 s**, peak 472.6 MiB (all workers together); the six chunks of 186 Python test files took 2, 2, 5, 2, 13 and 2 s |
| Waiting for a quiet machine | the chain script waits for the I/O pressure (avg10 below 8) and, since P07g, for the CPU pressure (below 15): 31 iterations of 15 s, about 8 minutes, in the passing run |
| Runs that failed | two runs of P07g went over 300 s or failed timing tests while another user's job (a Python script at about 1,700% CPU) held the machine; the answer was to wait and to run the whole chain again, never to raise a limit |

What this says: with the receipts matching, the gate is far inside its limit (51.8 s of 300 s); what costs time is the **wait for a quiet machine**, which is not a property of the code. A gate that does not fail under foreign load (a run that is judged only by its own CPU time) is not done in M28 (see "Not done").

## The size of the build

The profile is release with `opt-level = 2`, no LTO, 16 code units, `panic = abort`, stripped.

**Every phase's figure** (one build each, in the session of its phase; the two builds of one tree that were compared in P07g differed by 19,104 bytes, so a figure has a spread of that size):

| Phase | Change of the release program | | What it was |
|---|---|---|---|
| P06e | +76,288 B | +0.49% | `lico-local` |
| P06f | +19,264 B | +0.12% | `lico-offered` |
| P06g | +55,392 to +74,496 B | +0.35% to +0.48% | `lico-agy` |
| P06h | +48,096 B | +0.31% | `lico-pages` (a leaf of 195 lines) |
| P06i | +80,288 B | +0.51% | `lico-browser` |
| P07a | -65,216 B | | the program port |
| P07b | +17,888 B | +0.11% | the hooks registry |
| P07c | +12,800 B | +0.08% | the slots of `Shared` |
| P07d | +91,872 B | +0.58% | the top of the host |
| P07e | -96,224 B | -0.60% | the kernel below the cycle |
| P07f | +61,408 B | +0.39% | `lico-core` |
| P07g | +95,360 to +114,464 B | +0.60% to +0.72% | the window's `ui.rs` split |

**Correction of the P07g report.** It gives one figure, +114,464 B (15,895,280 to 16,009,744). Another build of the same tree measured 15,990,640 and the commit before measured differently in two builds, so the figure of that phase is a range, +95,360 to +114,464 B. The single figure was one run.

**One experiment on one tree** (this commit; `cargo build --release -p lico`, `pri-heavy` with two build jobs, each in a target folder of its own that was removed after; wall times are of a machine shared with other users and are not a benchmark):

| Variant | Wall | Program | Against the profile as it is |
|---|---|---|---|
| As it is (opt 2, 16 units, no LTO) | 182 s | 16,009,744 B | |
| 1 code unit | 137 s | 13,693,912 B | -2,315,832 B (-14.5%) |
| thin LTO | 155 s | 16,482,976 B | +473,232 B (+3.0%) |
| `opt-level = "s"` | 155 s | 12,874,768 B | -3,134,976 B (-19.6%) |

The profile as it is gave exactly the figure P07g measured for its tree (16,009,744), so the build is repeatable on one tree in one place. What the numbers say, and nothing more: the growth over M28 (about +0.4 MB summed over the phases above, with the two negative ones; the phases before P06e are not in the table) is of the same order as the difference between 16 and 1 code units, and one code unit built faster than the 16 in these runs (the machine was shared); thin LTO made the program larger; `opt-level = "s"` is the smallest. Run time of the program under each variant was **not** measured, so this table decides nothing: the owner said (2026-12-11) that reducing the size needs thinking later, and the choice of a profile is his, with a measure of speed beside these figures.

## The 22 + 1 two-way pairs that remain

The biggest cycle has 31 modules and 22 two-way pairs (`cargo xtask graph`), and one more pair (`login` and `signin`) is in a small cycle of its own. The 22:

`call_room`/`mention`, `calls`/`computer`, `calls`/`create`, `calls`/`history`, `calls`/`input`, `calls`/`llm`, `calls`/`mention`, `calls`/`pending`, `calls`/`screentools`, `calls`/`transfer`, `capture`/`clipboard`, `chats`/`folders`, `chats`/`native`, `cli`/`computer`, `cli`/`vdisplay`, `clipboard`/`pane`, `folders`/`registry`, `folders`/`worktree`, `input`/`pending`, `memory`/`vdisplay`, `pending`/`screentools`, `pending`/`transfer`.

`calls` is in 9 of them. OD-222 A closed the cutting at P08, so none of them is cut here; the best cut of the graph tool is 25 edges.

## What M28 changed (counted today, with the figures of the earlier phases)

| | Result |
|---|---|
| The goal's four "done when" lines | 1. every group of the Phase 0 order is a component (or was shown by a measure to stay: see "Not done" for what stays in the host); 2. the tests of a moved module moved with it (the host library has 841 tests and 13 ignored, the goal text counted about 1,470; the two counts were not made the same way, so the difference is not a claim); 3. see below; 4. **no tracked source file is over 800 lines, and `tests/size_allowlist.toml` has no file left** (checked by the size test). |
| Components | **37** under `components/` (the receipts hold 1,453 passing tests, none failed or ignored); the slowest runs in 29.97 s (`lico-board`, against its budget of 60 s) and the largest peak is 110 MiB (`lico-text`, budget 256 MiB). Nine components carry a budget of 60 s and the rest the default 30 s; the budgets were set when the components were made and are not raised here. |
| The host's graph | 184 modules, 306 production edges (471 at P07e, 428 at P07c), the biggest cycle 31 modules (52 at P06g), two-way pairs 23 (58 at P07a), best cut 25 (64 at P07a); the layers are 0: 37, 1: 3, 2: 2, 3: 31, 4: 12, 5: 2, 6: 1, 7: 2, 8: 2. |
| Selection of tests | the commit's test run for a change in a component selects that component and its direct users; the P07g commit ran with 187 receipts matching and 51.8 s. |
| Cold run of everything | the limit of the goal (180 s, 1,536 MiB, 300 s hook) was **not measured again as one cold run in P08**; the cold test build of the host library peaks at 950 MiB (P07f) and the warm gate takes 51.8 s. The wait for a quiet machine is the real cost, above. |

## Dead code left in the host (warnings, not changed here)

`encode_target` in `create.rs`, and `luminance` and `contrast` in `sidebar_tabs.rs` are reported as never used. They are not removed in P08 because a removal is a change of its own with its own look at who meant to use them.

## Tests (where each went, what is new)

| | Count |
|---|---|
| New tests of the xtask | 2 (the system list names ignored tests of the host library that the runner compiles; only the start of the host and the test builder write a `Shared`) |
| Changed | the leak test of `lico-terminal` (it ends its own process and asserts what the held agent answers) |
| Host library | 841 passed, 13 ignored, as before; `lico-terminal` 45 passed |
| System tests | 10 run and passed by `cargo xtask system` |

The system guard was tried against the old runner arguments (it fails); the `Shared` guard was tried by writing a `Shared` by hand in another file (it fails).

## Not done, and said

- **The 22 pairs** are not cut (listed above); the closing of the cutting at P08 was the owner's choice in OD-222 A.
- **The gate under foreign load**: a run is still judged by wall time and can fail when other users load the machine; the chain script waits instead. A gate that measures the test's own CPU time was not built.
- **A change of `lico-core` selects the whole host suite**, because only the host's root names the crate; a selection map by use site is a rewrite of about 1,000 use sites.
- **The build profile**: numbers above, no choice, no run-time measure of the variants.
- **The three dead-code warnings** above.
- **The cold run of everything** as one measured number (above).
- The subpixel arm of `line_extent` stays untested (P07g).

## Corrections (1.0.1, 2026-12-12)

The [analysis report](20261212_05_M28-P08a_remaining_work_analysis_report.md) checked this report and found three statements wrong or too weak:

- "A change of `lico-core` selects the whole host suite" is false for the Rust tests: the selection gives a filter that matches no host test, and the gate refuses a run in which no test ran, so a commit that changes only the kernel is refused. It fails closed; the fix is proposed there.
- "about 1,000 use sites" is 433 in the host and 14 in the window, and no rewrite is needed to narrow the selection.
- "The cold run of everything was not measured again" understates it: by the recorded times of the test files the whole suite does not fit 180 s (about 1,025 s of test time, about 250 s on four workers), which is why it has been run in chunks.

It also shows that the milestone's first line is open for 73 of the 92 host modules (31 in the cycle, 15 above it, 27 leaves), not only for the pairs listed above.

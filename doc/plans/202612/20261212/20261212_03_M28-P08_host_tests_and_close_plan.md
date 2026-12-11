# M28-P08 Plan: The Host's Tests Looked At Once More, The Build-Size Account, And The Report That Closes The Modularization

- Status: done (local; Approved: OD-222 A, 2026-12-11: "the seven sub-phases above, then P08"; the owner's words "진행", "계속 진행")
- Version: 1.0.1 (the steps checked; the as-built paragraph added)
- Branch: `phase/M28-P07-hub-ports` (the work of P08 follows `6ee2211`, P07g)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M28-P07g (`lico 0.9.69`)
- Version of the program: raised by one patch (0.9.70) in the last step

## What this phase is for

P01 to P07 moved code. P08 looks at what was left behind and closes the milestone with numbers: the host's tests (what is wrong with them, said by the earlier phases), the cost of the gate, the size of the build, and what the cycle is today.

## Items, each one SEEN IN CODE or MEASURED where it was found

| # | Item | Where it was found | What is done |
|---|---|---|---|
| 1 | `cargo xtask system` ran no entry: it compiled the tests of the program crate (`-p lico --bin lico`) while the ten entries of `tests/system_tests.toml` live in the host library (`lico_host`) | P06e | The runner compiles `-p lico-host --lib --features install_seam` and picks the `lico_host` test binary. A guard of `tools/xtask/tests/tools.rs` says each entry names an ignored test of a file of the host library and the runner's arguments. Run: all ten passed (0.2 s to 23.2 s; the longest is the browser test that watches that nothing polls). |
| 2 | A moved test left a process (a copy of `sleep` named `agy`) behind for 30 s | P06d | The test ends the process itself and waits until it has ended; `lico-terminal` runs with no "left behind" notice from `pri-heavy` (it said so on every run before). |
| 3 | Seven tests of the host wrote `Config` (25 fields) and `Shared` (11) by hand | P06i, P07 | `test_shared.rs` holds `config`, `shared_with(cfg)`, `shared` and `shared_with_empty_slots`; 14 files use it (the three whose values differ, `ssh`, `fsview` and `transfer`, keep their own `Config` and call `shared_with`). A guard says only `host.rs` and `test_shared.rs` write a `Shared` by hand. The host suite is the same 841 tests. |
| 4 | The window's pixel functions were pinned only by an oracle that compares two windows | P07g | Done in P07g (8 tests); the one change left alive is said in its report. |
| 5 | The cost of the gate (the commit hook, 300 s) | the whole milestone | Measured from the hook's own logs, said in the report: a warm run with every receipt matching takes about 50 s; under load by other users it went over 300 s twice and a run failed four timing tests; nothing was raised. |
| 6 | The size of the build | P06h, P06i, P07d, P07f, P07g | One table of every phase's figure, and one experiment on the same commit: the release program built with one code unit, with thin LTO, with `opt-level = "s"` and again as it is now (the profile has no LTO and 16 units). The result decides nothing: the owner said (2026-12-11) that reducing the size needs thinking later; it is put before him with numbers. |
| 7 | The 23 two-way pairs that remain among the 31 modules above the kernel | P07f | Listed in the report (22 in the big cycle, one between `login` and `signin`); no more cutting inside the milestone (OD-222 A closes it at P08). |
| 8 | The report that closes M28 | | Counts of modules, edges, components, tests, the budget of each component, and what is left, in one place. |

## Not in P08

Cutting the 22 pairs; shortening the commit gate's wait under foreign load; narrowing the selection map for a change of `lico-core` (a rewrite of the use sites); the choice of a smaller build profile (the owner's, after the numbers).

## Acceptance

`cargo xtask system` runs the ten entries and the guards fail when it would run none; no test of the host or of a component leaves a process behind; the host's suite is unchanged in count and green; the build-size table has every phase's figure and the four variants of one commit; the report says what M28 changed in numbers and what it left; `drift check` and the publication follow.

## Risks, said before they happen

- The size experiment is four release builds (several minutes each, `pri-heavy`); it runs in a target folder of its own and removes it. It changes no file of the repository.
- A figure from one run is one run; where two builds of one tree differed (P07g: 16,009,744 and 15,990,640 bytes) the report says the range.

## As built (2026-12-12, local, 0.9.70), and what differs from the plan

All eight items are done as planned; the report is [20261212_04_M28-P08_host_tests_and_close_report.md](../../../reports/202612/20261212/20261212_04_M28-P08_host_tests_and_close_report.md). Differences: the fixture is used by 14 test files (the plan said six sites); the size experiment's current-profile rebuild gave exactly 16,009,744 bytes, the figure P07g measured, and P07g's single figure is corrected to a range; one cold run of everything as a single number was not taken (said in the report); the three dead-code warnings (`encode_target`, `luminance`, `contrast`) are listed and not removed.

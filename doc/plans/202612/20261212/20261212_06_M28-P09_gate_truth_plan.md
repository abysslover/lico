# M28-P09 Plan: The Gate Tells The Truth (Selection, Temporary Folders, Receipts, Budgets)

- Status: in_progress (Approved: OD-224 A and OD-225 A, 2026-12-12)
- Version: 1.0.0
- Branch: `phase/M28-P09-gate-truth` (follows `f1c62df`, the analysis report 1.0.1)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: [the analysis report](../../../reports/202612/20261212/20261212_05_M28-P08a_remaining_work_analysis_report.md) (sections 3, 4, 5 and 7)
- Version of the program: raised by one patch (0.9.71) in the last step

## What this phase is for

Every later phase of the refactor (P10 to P15) commits through the test gate. The analysis found that the gate is wrong in one place (a commit that changes only the kernel is refused), slow for a reason that is not the code (the temporary folders of its jobs are on a rotational disk), wasteful when it is killed (no progress kept) and fragile in three tests (the length of the temporary path). P09 repairs these before the code moves again. No limit is raised and no test is weakened.

## The owner's goal behind it (2026-12-12)

All of the refactoring finished (P09 to P15), with the reduction of memory use and the removal of duplicated logic as part of it; the release program made smaller; the Projects icon and the terminal icon in the window. P09 is the first step of that list.

## Steps (each ends green, one commit)

| # | Step | SEEN IN CODE / MEASURED | What is done |
|---|---|---|---|
| S1 | The selection reads the re-exports of the host's root | `testmap.select(["components/core/src/session.rs"]).cargo == {"unified::"}`, a filter that matches no test, so `suite.selected_nothing` refuses the run (P07f made the kernel a crate that only `lib.rs` names: `pub use lico_core::{...}`) | `testmap.root_reexports` reads `pub use CRATE::{names}` of the root; a module that names `crate::NAME` (the window: `lico_host::NAME`) is a user of that component. A shape the scan cannot read (a glob, an alias) makes every module a user. Tests: a small tree, the real tree (the kernel selects modules that hold tests; for every component the selected filters name at least one module that holds a test). |
| S2 | The temporary folders of the gate's jobs on NVMe (OD-225 A) | `suite.execute` makes them under `TMPDIR`, which in an agent session is the rotational data volume; eight tests of `lico-board` 1.21 s against 25.03 s; one test of the runner 1.0 s against 7.6 to 206 s | The root of the job folders is read from the environment (`LICO_JOB_TMP`), then from the machine's own file `private/gate.toml` (`job_tmp = "..."`, not tracked), then `TMPDIR` as before. The run prints where the folders are and whether that disk is rotational, and refuses a root longer than 40 characters (unix socket paths have 108 bytes). No path of this machine is written into a tracked file. |
| S3 | Three tests no longer depend on the length of the temporary path | two tests of `lico-terminal` compare the first line of the 80-column screen with a folder path and fail when the path is longer than 80 characters (a temporary root of 58 or more); one test of the window builds a socket path of the form `lico-update-unit-PID-TAG-N.sock` in the temporary folder | The terminal tests read the screen with the lines the right edge wrapped joined again (the `wrapped` flags the terminal already answers); the socket name of the window's test is short. Checked at roots of 40, 58 and 70 characters. |
| S4 | A receipt as soon as a file has passed | receipts are written at the end of the run, so a run that is killed (the hook's 300 s) leaves none and the next run starts from nothing | A file that passed within its budgets gets its receipt when it finishes; a run that ends refused by a guard takes back the receipts it gave (the rule "a refused run leaves nothing to skip" stays, with its test); a killed run keeps them. |
| S5 | The three test helpers leave production code | `encode_target` (`create.rs`), `luminance` and `contrast` (`sidebar_tabs.rs`) are used only by tests and are reported as dead code | Moved into the test modules that use them; the build has no dead-code warning. |
| S6 | The nine budgets of 60 s, measured with the temporary folder on NVMe | nine components carry `seconds = 60` with no recorded reason | Each is measured (three runs); a budget is lowered to the default 30 s where the slowest run is under 15 s, and stays with its measured reason otherwise. None is raised. |
| S7 | Version 0.9.71, the report, the release program rebuilt | | |

## Not in P09

A narrower Python selection (it needs a measured link from test file to module, a new tool); a verdict "machine busy" or CPU time as a judge (they change what a red result means; not asked); the seven components that are linked through other components and select no Python test (that is the rule "direct users only", kept); the lost characters of `test_unicode_clients[a2]` (seen once; watched for, not chased in this phase).

## Acceptance

A commit that changes only `components/core` selects unit tests that exist and runs them; a run from an agent session puts its job folders on the disk the machine's file names and says so; the three tests pass at a temporary root of 58 characters; a killed run leaves receipts for the files that had passed; `cargo build` prints no dead-code warning; the suite and the hook stay within their limits, none changed.

## Risks, said before they happen

- S2 moves where temporary files of tests are written (the owner's word, OD-225 A). If the folder on NVMe cannot be made, the run says so and stops (exit 2); it does not fall back silently.
- S4 changes when receipts appear. The rule that a refused run leaves nothing is kept by taking them back; the test of that rule must stay as it is.
- S6 lowers limits. A lowered budget that fails later under foreign load is put back to its old value with the measure, never above it.

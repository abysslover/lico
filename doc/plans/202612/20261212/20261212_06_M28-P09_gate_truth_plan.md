# M28-P09 Plan: The Gate Tells The Truth (Selection, Temporary Folders, Receipts, Budgets)

- Status: done (Approved: OD-224 A and OD-225 A, 2026-12-12; the report is [20261212_07](../../../reports/202612/20261212/20261212_07_M28-P09_gate_truth_report.md))
- Version: 1.0.4 (as built: see "As built" at the end)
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
| S3b | A button of the toolbar is its name, not its place in the row (added while S3 was committed) | the test of `test_peer_reply_copy_and_dir_nav` failed twice at one line; reproduced by unit tests: with words just marked and no frame drawn since, the view gave the theme's box as Copy's and a press on the theme copied; a press on the drawn Copy button with words marked in the input box copied nothing and changed the look of the window | The click target carries the button's name, the frame keeps the names of the boxes it drew, a press on a button that is no longer one does nothing, the Copy button keeps the marked words as the Edit menu does. A fix of behaviour, in a commit of its own. |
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

## As built (1.0.1, 1.0.2)

- **S2**: the run does not refuse a root longer than 40 characters; it says so in its line. A refusal would have stopped the runs inside a clean clone, whose folders are long for a reason that is not a mistake. The three tests that the length broke are repaired in S3, so the words are a warning and no test depends on them.
- **S3b** is new (the table above): the cause of a test that failed twice was a defect of the window, not the load of the machine.
- **The chain that earns the receipts in chunks** (kept code under `private/scratch`, not part of the product) read 0 after a chunk had failed, and committed through the hook, which ran the rest itself. It now stops when a chunk fails, so that a failure is looked at and not run again blindly.
- **S4** found a second defect on the way: the receipt of the unit tests was decided by the first job without a ledger that ended, so a component's tests that passed first gave the unit tests a receipt they had not earned. It is repaired in the same step, with its test.
- **S5** went further than the three helpers: a fourth name (`OPEN_FLAGS`) and a doc comment that documented nothing were the other warnings, and the two builds of a test run now refuse a build that prints a warning, so that the count stays at none.
- **S6a** is new (1.0.2): the measure of S6 showed one test of `lico-bots` failing 12 times in 200 runs. The cause was the component, not the test: its read of the record was kept by the modification time and the size of the file. Repaired in a commit of its own as `lico-bots 0.0.2`.
- **S6** lowered all nine budgets (every slowest run is under 15 s) and added what the plan did not ask: `cargo xtask check` refuses a budget above the limit of a component, so that the rule is held by the checker.
- **The build folders of the gate** are on NVMe on this machine as well as the temporary folders (links, nothing tracked): built from nothing they are 476 MiB and 1,651 MiB.
- **S6b** is new (1.0.2): two tests of `lico-proxy` read the count of their fake origin before the origin had counted (seen once, in the hook of the last commit). A repair of the tests, in a commit of its own.
- **S6c** is new (1.0.3): the version commit was refused twice because a host under test read the memory of the real machine and its window said so when the machine was low. A host is now told the file to read (`LICO_MEMINFO`, an absolute path), and the two launchers of the tests give every host a file of their own. A change of behaviour of the host, in a commit of its own with a test seen red first.
- **S6d and S6e** are new (1.0.3): Codex updated itself during the phase (0.175.0 to 0.177.3) and three tests of the gate, which ran the installed program, refused the next commit. S6d moves the record to the installed version after comparing the schemas; S6e records the schema of the pinned version in the tree, validates the gate against that copy, and leaves the question to the installed program to one `live` test of the drift check, which now has a line for codex. The plan of M28-P04a says that no test asks `codex`; that sentence was not true until S6e.
- **S6f** is new (1.0.4): the version commit was refused a fourth time by a press on a session tab that selected nothing. Run 60 times, the test failed 8 times, always the same way: the tabs are in the order of the sessions' last activity, the window learns of an activity by the next list it takes from the host, and the press was made at a place read before that list. The window now says in its account which list its last frame was drawn after, the rig reads the place of a tab from the settled window, 60 lines in 36 test files use it and a guard of every change refuses the hand-written forms. No behaviour of the program changed. That the same can happen to a person is written in the report and asked of the owner (OD-227); nothing of the window is changed for it in this phase.

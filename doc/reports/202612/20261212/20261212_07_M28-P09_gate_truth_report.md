# M28-P09 Report: The Gate Tells The Truth (Selection, Temporary Folders, Receipts, Budgets)

- Status: done (the owner's final check comes after the goal of 2026-12-12)
- Version: 1.0.0
- Plan: [20261212_06_M28-P09_gate_truth_plan.md](../../../plans/202612/20261212/20261212_06_M28-P09_gate_truth_plan.md) (1.0.4)
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Branch: `phase/M28-P09-gate-truth`
- Program version: 0.9.71
- Approved: OD-224 A and OD-225 A (2026-12-12)

## What was done

| # | Step | Commit | Result |
|---|---|---|---|
| S1 | The selection reads the re-exports of the host's root | `e1f7e1c` | A commit that changes only the kernel selected the filter `unified::`, which matches no test, and was refused. The selection now reads `pub use CRATE::{names}` of the root, so a module that names `crate::NAME` is a user of that component; a shape it cannot read makes every module a user. |
| S2 | The temporary folders of the gate's jobs where the machine says (OD-225 A) | `9154808` | `LICO_JOB_TMP`, then the machine's own file `private/gate.toml` (not tracked), then `TMPDIR` as before. The run prints the place, who said it and whether the disk is rotational. The same commit through the hook: 53.2 s and one test over 15 s with the folders on the rotational volume, 14.5 s and none on NVMe. |
| S3 | Three tests free of the length of the temporary path | `4325b3a` | Two tests of `lico-terminal` read the screen with the wrapped lines joined; the socket name of one test of the window is short. Checked at roots of 40, 58 and 70 characters. |
| S3b | A button of the toolbar is its name, not its place in the row | `6b2b307` | Found because one test failed twice at the same line. Two defects of the window, each reproduced by a test first: a press on the theme copied when words had just been marked; a press on the drawn Copy button with words marked in the input box copied nothing and changed the look. |
| S4 | A receipt as soon as a file has passed | `4140789` | A killed run (the 300 s of the hook) keeps the receipts of the files that had passed; a run a guard refuses takes back what it gave and puts back what was there. A defect found on the way: the receipt of the unit tests was decided by whichever job ended first. |
| S5 | Test-only helpers out of production code, and a build that warns is refused | `1a3d1b6` | Four names moved into the test modules that use them; `cargo check` and `cargo test --no-run` print no warning; the two builds of a test run refuse a build that prints one. |
| S6a | The record of the pinned Bots that is read is the record on the disk (`lico-bots 0.0.2`) | `f47d468` | Found by the measure of S6. Below. |
| S6 | The nine budgets of 60 s are 30 s; the checker refuses a budget above the limit | `06b055a` | Below. |
| S6b | Two tests of `lico-proxy` read the count of the fake origin too early | `44bc239` | Found in the hook of the last commit (1 connection counted for 2). A tunnel is answered when the proxy's connect returns, before the fake origin's thread has taken the connection. Shown with the acceptor slowed by 40 ms; the two reads now wait for the connections that were made, and stay equalities. No code of the component changed. |
| S6c | A host started by a test is told the memory of its machine by a file of the test | `6756f56` | Found at the version commit, which was refused twice for it. Below. |
| S6d | The record of the Codex adapter describes the installed program again (0.175.0 -> 0.177.3) | `315c01a` | Codex updated itself during the phase and the contract test refused the next commit. Three schema files changed; the ten requests of the server, the 110 client requests and the 88 notifications are the same, and the recorded sequences are still valid (17 passed). |
| S6e | The commit gate no longer asks the installed Codex; the drift check does | `b8d8171` | Below. |
| S6f | A test presses a session tab at the place of the settled window | `5701964` | Found at the version commit, refused a fourth time: a press that reached another tab, 8 times in 60 runs. Below, with what it says about the window for a person. |
| S7 | Version 0.9.71, this report, the release program rebuilt | this commit | |

No limit of the gate was raised and no test was weakened. One test of a component was a race of its own (S6b). Four changes of behaviour, each in a commit of its own with a test that failed before it: S3b (the toolbar), S4 (the receipt of the unit tests), S6a (the record of the Bots), S6c (the file a test host reads the machine's memory from). S6f adds three counters to the account the window gives a test and changes nothing a person sees.

## Three defects that looked like noise

Each of these was first seen as a test that failed once and passed when run again. None was the load of the machine.

1. **The toolbar** (S3b). The row is not the same in every frame: Copy is a button only while something is marked. A box, a press and the pointer were tied to a button by its place in the row as it is now, not as it was drawn. Now the click target carries the button's name and a press on a button the last frame did not draw does nothing.
2. **The receipt of the unit tests** (S4). The run took "the first job without a ledger that ended" for the unit tests. When a component's own tests passed before the unit tests failed, a receipt was recorded for the unit tests and the next run of the same tree skipped them. The job is now kept by name.
3. **The record of the Bots** (S6a). `load` keeps its last read so that a status call does not read `bots.json` for every session, and it kept that read by the modification time and the size of the file. A file system counts time in steps, so a record written twice within one step had one time for two contents: a second record of the same size was answered with the record of before. One test of the component failed 12 times in 200 runs of its test program for this reason. Now the read is kept by the inode, the size and the time of the last change of the file (which no program can put back), and only when the file had been still for more than two seconds when it was read. 200 runs without a failure.

The same way of keeping a read (time and size) is in four other readers of files that other programs write: the agy store, the index of the chats, the search and the archive. They are not changed here; they go into the phase of the duplicated logic as one helper.

## The nine budgets (S6)

Measured with the temporary folders and the builds on NVMe, three runs each after a warm one.

| Component | Tests | Slowest of three | Budget before | Budget now |
|---|---|---|---|---|
| `lico-records` | 44 | 0.47 s | 60 s | 30 s |
| `lico-sayings` | 17 | 0.00 s | 60 s | 30 s |
| `lico-text` | 44 | 0.29 s | 60 s | 30 s |
| `lico-search` | 106 | 10.42 s | 60 s | 30 s |
| `lico-zstd` | 19 | 4.05 s | 60 s | 30 s |
| `lico-board` | 116 | 1.85 s | 60 s | 30 s |
| `lico-agy-store` | 44 | 0.13 s | 60 s | 30 s |
| `lico-claude-record` | 39 | 1.02 s | 60 s | 30 s |
| `lico-bots` | 57 | 0.45 s | 60 s | 30 s |

The receipt of `lico-board` said 29.97 s; that was the temporary folder on the rotational disk, not the tests. So that the limit of a component is not raised for one component later, `cargo xtask check` refuses a manifest whose budget is over 256 MiB or 30 s.

## Two ways the machine decided a commit

Both were found at the version commit, which was refused three times for reasons that were not in it.

1. **The memory of the machine** (S6c). A host read `/proc/meminfo` whoever started it. When other work left under 20 percent of the machine's memory available, the window of a test said so (a warning in its strip when a session is started, `free N%` in the line under its list), and a test that reads them failed: first `tests/test_workspace_files.py` at 14 percent available, then `tests/test_agy_tile.py`, whose strip read `idle` where it reads `agy | idle` (the warning takes the room of the longer form). The second was first taken for a race; a probe of the strip over four seconds showed none, and the cause was read in the code. Now `LICO_MEMINFO`, when it is an absolute path, names the file the host reads in place of `/proc/meminfo`, and the two launchers of the tests give every host a file that says 8 GiB available of 16 GiB. A person's host has no such variable and reads the machine as before. The new test was seen red first (the host said 65,738,552 kB in total, the machine's, where the rig says 16,777,216), and six hand mutations each fail a test. The guard's own decisions about a low machine read the same file, so a test host no longer closes a session of a test because the real machine is low.
2. **The installed Codex** (S6d, S6e). Three tests of the gate ran the installed `codex` (its version, and the schema it generates), so every self-update of Codex refused every commit: on 2026-12-10 (0.174.0 to 0.175.0) and during this phase (to 0.177.3). The plan of the drift check (M28-P04a) says that no test asks `codex`; that was not so. The schema of the pinned version is now recorded byte for byte under `tests/fixtures/codex_app_server/schema` (four files, 516 kB; the output of the Codex CLI of OpenAI, Apache License 2.0, unmodified, said in a note beside them), and the gate validates against that copy: the record, the pin and the copy must describe one version and agree, and the recorded sequence and what the adapter sends in every mode must be valid for it. What asks the installed program is one test marked `live`, run by `python -m lico_measure.drift check`, which warns and never blocks; `python -m lico_measure.drift accept codex` moves the pin, the hashes, the lists and the copy from the installed program and rewrites no decision of the record. Measured: with a `codex` on the PATH that says 9.9.9 and generates nothing the two test files of the gate pass (18 passed, 1 deselected) and the drift check says `codex 9.9.9 differs`; with the real program it says `codex 0.177.3 ok`. Eight hand mutations each fail a test.

The chain that makes a commit under the load of other projects changed with them (it is kept code of the phase, not tracked): the test that reads every tracked file earns its receipt the moment the files are in memory (it cost 108 s against its 15 s when it ran eleven minutes after its warm read, under an IO pressure of 89 percent), and the memory of the machine is no condition of a commit any more. Under that pressure the gate ran 124 test files in four chunks of 49 to 57 s; on a quiet machine the six chunks of 194 files take 41 to 52 s each.

## A press that reached another tab (S6f), and what it says about the window

The fourth refusal of the version commit was `tests/test_session_tabs_and_telemetry.py`: a press on the Claude tab that selected nothing. It was not run again in the hope that it passes. Run 60 times, six at a time, with what the window said at every press kept, it failed 8 times, every time the same way.

The tabs are in the order of the sessions' last activity (M25-P41). The window learns of an activity by the next list of the sessions it takes from the host, about once a second. The test read the place of the Claude tab, and between that read and its press the list came: the order went from Bot, Codex, Claude to Claude, Codex, Bot, and the press at the place read for Claude was a press on the tab of the Bot. Nothing of the version step is in it; the race is as old as the order by activity.

What changed:

- The window counts, in the account it gives a test and nowhere else, the lists it takes (`frame.listings`), the last of them that left something to draw (`frame.listing_wanted`) and the last a frame was drawn after (`frame.listing_drawn`). A list that changes nothing leaves no frame; a first form of the condition ("the last frame is of the last list") forgot that, and six of the changed files said so at once.
- The rig has `settled_account` (`ProductWindow.settled`): the account of the window once every session it lists has the state, the activity and the time of the last activity the host says at that moment, and no frame is owed. `ProductWindow.tab` and `tab_body` read the place of a tab from that account and wait for a tab that is not there yet.
- The presses on a session tab that worked the place out themselves use these functions: 60 lines in 36 test files; five copies of one helper are gone.
- `tests/test_tab_press_rule.py`, a guard of every change, refuses the two hand-written forms by their text.

Measured: the test that failed 8 times in 60 passes 120 times in 120 (six at a time); the 38 changed and new test files pass; 12 hand mutations each fail a test. No behaviour of the program changed.

What it says about the window, for a person and not for a test: **a tab can move away under the pointer.** When a session finishes speaking, the tabs change places within about a second, and a press aimed at one tab in that moment lands on the tab that moved there. The tests now wait for the settled window; a person cannot. This is asked of the owner as card OD-227 (hold the tabs still while the pointer is over the tab row, leave it, or order the tabs by opening); no change of the window is made for it before an answer.

## Where the gate's files are on this machine

Nothing of this is in a tracked file. The temporary folders of the jobs, the three build folders of the gate and its cargo home are on NVMe (the build folders by links). Built from nothing there, the program build is 476 MiB and the test builds 1,651 MiB, against 26 GB and 95 GB that had gathered in the old folders; the program builds from nothing in 157.1 s. The old folders are kept beside the links and are the owner's to remove.

## The cost of a commit now

| Commit | What ran | The hook's suite |
|---|---|---|
| S4 (the runner) | 66 tests | 13.5 s |
| S5 (host and window sources) | 188 files skipped by receipt after the chunks | 77.9 s |
| S6a (a component the kernel names) | 186 files skipped by receipt after the chunks, the unit tests of host and window | 187.3 s, peak 1,392.8 MiB |

The limit of the hook is 300 s and of the memory 1,536 MiB. A commit that changes a component the kernel names builds and runs the unit tests of the host and the window inside the hook; that is the 187.3 s, and it is the largest figure of the phase.

## Acceptance

| Line of the plan | Result |
|---|---|
| A commit that changes only `components/core` selects unit tests that exist and runs them | yes (S1, with a test on the real tree) |
| A run from an agent session puts its job folders on the disk the machine's file names and says so | yes (S2) |
| The three tests pass at a temporary root of 58 characters | yes, and at 70 (S3) |
| A killed run leaves receipts for the files that had passed | yes (S4: a real run that got the interrupt of the hook's timeout) |
| `cargo build` prints no dead-code warning | yes, and no warning at all; a build that prints one is refused (S5) |
| The suite and the hook within their limits, none changed | yes |

## Not done, said as it is

- A narrower selection of the Python tests, a verdict "machine busy", and the lost characters of `test_unicode_clients[a2]` were not in the plan and are not done.
- The hook of a commit that changes a component the kernel names took 187.3 s of its 300 s. It is inside the limit; the next phases move code between the host and the kernel and will show whether that holds.
- The other readers of files that other programs write keep a read by the time and the size of the file, as `lico-bots` did before S6a (the agy store, the index of the chats, the search, the archive): named for the phase of the duplicated logic, not changed here.
- Whether any other test of the gate asks an installed program was checked for S6e only by reading every use of `shutil.which` in `tests/`: `agy` and `codex`, each inside a test marked `live`, and `zstd`, a tool of the system that skips its test when absent. A program found another way was not searched for.
- A tab can move away under a person's pointer (the section on S6f): found, measured in a test, asked as card OD-227, not changed.
- The tabs of the call rooms, the terminals and the browser are still pressed by the tests at a place a test works out, and the rule of `tests/test_tab_press_rule.py` reads text: a place kept in a variable and pressed later is not refused.
- The acceptance run of a clean clone needs `LICO_JOB_TMP`, because a clone has no file of the machine.

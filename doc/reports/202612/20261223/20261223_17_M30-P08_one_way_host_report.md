# M30-P08 Report: The modules of the host name each other one way again, and the rule that says so is run

- Status: done (2026-12-23, `lico 0.10.6`)
- Version: 1.0.0
- Plan: [M30-P08 plan](../../../plans/202612/20261223/20261223_16_M30-P08_one_way_host_plan.md)
- Branch: `phase/M30-P08-one-way-host`
- Base: `main` (`bb0c44f`, `lico 0.10.5`)
- Asked by: the owner's mid-check of 2026-12-23 (the tests grow: is the work going against the modular structure?)

## The answer to the mid-check

Yes, in one place, and it is repaired here.

| Measure | End of M29 | After M30-P01 | After M30-P02 to P06 | Now |
|---|---|---|---|---|
| Cycles in the module graph of the host (`cargo xtask graph`) | 0 | 0 | 1, of 9 modules | 0 |
| Modules of the library that name the adapter `local` | 0 | 1 | 5 | 0 |
| Source files of the host program whose change selects more than 100 files of the suite | 7 of 58 | 7 of 59 | 32 of 60 | 7 of 60 |
| ... 21 to 100 files | 27 | 32 | 8 | 28 |
| ... 20 files or fewer | 24 | 20 | 20 | 25 |
| Rules of the graph in the tools' own tests (29 tests) | all pass | 1 red by the rule (`parts` named the adapter); not run then | 5 red (run on the tree of `main`) | all pass |

The number of tests is not what grew: 4,379 at the end of M29, 4,452 now (73 more, 1.7%). What grew is how many of them a change makes run again. The gates of this milestone before this phase: P01 642 tests, P02 852, P03 889, P04 85, P05 169, P06 804.

What did not change in this phase, and is as it was at the end of M29: five components whose change selects more than 100 files of the suite (`screen-tools` 192, `creds` 192, `chats` 192, `core` 151, `calls` 141), 17 that select 21 to 100, 30 that select 20 or fewer.

## What was wrong

1. **The cycle.** The record that is kept on another computer was put into the adapter of the Local LLM (`local`), and the hubs called it by name: the registry of sessions (a session found again after a restart), the socket door and the control API (a request completed from the note beside a record; a tab that is looked at), the maker of sessions (which kinds take an effort), the list of the parts (a session that is deleted). The adapter named `ipc` (to check the completed request) and `folders` back. Cycle: `admin, create, folders, ipc, local, new_session, place, registry, tools`.
2. **The rule was there.** `tools/xtask/tests/tools.rs` pins the biggest cycle at zero, says that no module of the library names the adapter and that `ipc` is named by three modules only. One of its tests was red after M30-P01, five after M30-P02.
3. **The rule was not run.** The tools' tests were selected by a change of the tools and by a change that selects everything. Six phases changed the modules the rules read and none ran them.
4. **My report of the mid-check was wrong in one point.** It said that no test pins the number of cycles. The gate of M30-P07, which ran everything, showed the five red tests an hour later.

## What changed

| Where | What |
|---|---|
| `lico-core` 0.0.12, `hooks` | Three events of a part, each empty by default: `recovered` (a session was found again after a restart of the host), `looked_at` (the tab of a session is looked at; the caller holds the session), `complete_create` (the first part that takes a `session.create` as its own completes it). |
| `lico-driver` 0.0.5 | `local_kind(kind)`: `local`, or a name that begins with `local-` (a test registers its own). The hubs asked this of the adapter. |
| Host, `local` | The part of the record kept on another computer is the adapter's own (`kept_there::KeptRecord`): deleted session, session found again, tab looked at, request completed. `local::register` gives it to the kernel once, after the host's parts. Five functions that other modules called are private now; the module `kept_there` is private to the adapter. |
| Host, `ipc` | `completed_create`: what a part completed is checked as a request is (it names a model server, and the host takes it), else `record_format`. One function for the socket and for `POST /v1`. `view_of`: a window attached a view, said to the parts. |
| Host, `registry`, `http_api`, `new_session`, `parts` | Say the events or ask the port; none names the adapter. |
| `lico_measure.testmap` | A change of a Rust source of the host library, of the kernel or of the two modules whose state is a slot of the kernel selects the tools' tests. |
| `lico_measure.pygraph` (new) | The Python import graph, moved whole out of the selection module (800 lines before, 736 after). |

Nothing a person sees changes: the requests, the answers and the lines of a tab are the same.

## Verification

| What | Result | Where |
|---|---|---|
| The module graph | 98 modules, cycles 0, two-way pairs 0 (before: 1 cycle of 9) | `graph_after_1.log`; before: `graph_now.json`, `host_edges_now.log` of the scratch folder of M30-P07 |
| The tools' tests | 29 passed (before: 24 passed, 5 failed) | `xtask_1.log`; before: `gate_1.log` of M30-P07 |
| Unit tests of the port | 5 passed, with the new one | `units_1.log` |
| Unit tests of the host modules that changed (hooks, local, parts, registry, ipc, http_api, new_session, driver hubs) | 220 passed, 1 failed in the first run; see "Limits" | `units_1.log`, `units_2_kept_six_times.log` |
| The window tests of a chat over ssh on the new build | 11 tests in 2 files passed, 17.1 s | `files_1.log` |
| The tests of the selection tool | 55 passed | `selection_tests_3.log` |
| Fan-out | the table above | `fanout_after_1.log`; before: `fanout_at_m29_end.log`, `fanout_at_p01.log`, `fanout_at_p02.log`, `fanout_at_p06.log` |
| The gate (`suite run --changed --receipts`) | 884 tests in 174 files on 5 workers, 884 passed, 15 files skipped by receipt, with the tools' tests, the tests of 16 components and `cargo xtask verify`; 199.8 s and the build of 64.7 s (35.3 s more for the test build); peak 1,114.7 MiB of 1,536 MiB. The limit of 180 s is judged for a run of the whole suite, which this is not; the machine was busy with other work (load average 22 to 26 on 24 processors), and the time is told as it is | `gate_1.log`, run `20261223-114453` |

Red runs: each takes one thing of the repair away, and the named tests must fail (`red_runs.py`, one log per run).

| Taken away | What failed |
|---|---|
| The selection line of the tools' tests | the assertion on the real tree in `tests/test_selection.py` (1 failed) |
| The hub's check of a completed request | 1 of 8 tests of the note and of the open by name |
| Only the question "does it name a model server" | 1 of 8 of the same |
| The registry does not say that a session was found again | 7 of 8 tests of the kept lines |
| The door does not say that a tab is looked at | the window test of a chat over ssh (1 of 7) |
| The adapter does not give its part | the program does not build: the part and two of its functions are never used, and the gate build takes a warning as an error |
| The port takes only the plain kind `local` | the new unit test of the port |
| The cycle itself (the tree of `main`) | 5 of 29 tools' tests, as the gate of M30-P07 showed |

New tests: 2 (one of the port, one of the three events with recording parts) and one assertion in an existing test of the selection.

## Mistakes of this phase and of the ones before, said as they are

- **M30-P01 and M30-P02 made the cycle** by the shortest way: calling the adapter by name from the hubs. The port for it (a part of the kernel) was there since M28.
- **No gate of P01 to P06 ran the rules of the graph**, and I did not run `cargo xtask graph` by hand either, though it takes a second.
- **The mid-check said "no test pins the cycles".** I looked for a rule in the Python guards and did not look in the tools' tests.
- **A broad first selection rule.** I first made every Rust source of a component select the tools' tests; an existing test says a change inside a component selects its own tests only, and it failed. The rule now names exactly what the tools' tests read.
- **The lock file.** In M30-P07 I refreshed it with `cargo metadata`, which unpacked the sources of 110 crates of other platforms into the private registry; the check of the license notices then counted them as crates of the build and failed. They were removed (the list is `unpacked_today_1.log` of the scratch folder of M30-P07) and the lock file is edited by the version script and by hand since.

## Limits

- **One unit test failed once.** In the first run of the 221 unit tests of the changed host modules, one test of the kept lines failed: the first write to the far end was answered `ssh_unreachable`. The machine was busy with other work at that moment (load average 39 on 24 processors). The 9 tests of that group then passed six times in a row. It is the kind of failure M30-P07 looks for (the write with a time limit of the record), and this run is given to it as one more case. Its time limit was not raised.
- **What the rules read is a list.** `XTASK_READS` of the selection names what `tools/xtask/tests/tools.rs` reads today. A new rule that reads another source needs its path added there; nothing checks that yet.
- **The five wide components and the place of the record code** are as before (see "The answer to the mid-check"). The record kept on another computer is about 1,700 lines of the host program; as a component of its own, a change of it would select its own tests only. That is a phase of its own, to be decided by measure.
- **`tests/test_selection.py` is at 800 lines.** Its next line needs a split first.

## Open

- M30-P07 (`0.10.7`): finished, waits for this phase; its documents are updated when it is published.
- M30-P09 (the word search on the other computer), M30-P10 (what is said before a chat that another computer also opened is deleted).

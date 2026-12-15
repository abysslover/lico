# M29-P13 Report: What every test pays before it begins, and the memory of the window's unit tests

- Status: done (local; holding push and merge for owner approval)
- Version: 1.0.0
- Plan: [20261215_12_M29-P13_gate_start_cost_and_test_resources_plan.md](../../../plans/202612/20261215/20261215_12_M29-P13_gate_start_cost_and_test_resources_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P13-font-subset-and-slow-test-speedups`
- Base: `phase/M29-P12` tip (`3d98c995`, `lico 0.9.88`)
- Program version: `0.9.89`

No product behaviour changes in this phase. The changes are in the test build profiles, test-only code, the measuring tools and one test double.

## Root causes, measured first

1. **Start of a host in the gate build.** A host hashes its own program when it starts (`build_id`). In the gate build that file had 122 MB and the byte loop was not optimized. Every test that opens a window or starts a host paid for it.
2. **Unit tests of `lico-gui`.** About a third of the processor time was the pixel loops of `lico-gui-primitives`, not optimized in the test builds. The memory was the font files of the unused weights of the CJK families, which the fallback search opens.
3. **Memory sampler (`ledger.py`).** It read `/proc/PID/stat` of every process of the machine ten times a second, once in the suite and once more in each pytest job.
4. **Selection (`testmap.py`).** The same Rust sources were cleaned and searched again for each component.
5. **The suite's own tests.** They start pytest on small files outside the repository. Without a pytest root, pytest lists every folder above the file; with 39,310 entries in the temporary folder that took 6 s a job.
6. **`cargo xtask stale` and `verify`.** A component's files were hashed again for every component that depends on it, down the whole graph: 12.4 s CPU for `stale` alone, in every suite run and inside one test of the suite, which went over its 15 s budget.
7. **`tests/test_agy_peers.py`, named as load-sensitive, was a real race.** The sessions of one host are separate simulator processes that share one `.sessions` file. Each truncated and rewrote the whole file, so a process starting at that moment read half of it and ended (`[provider disconnected]`), and one process could drop the conversation of another.
8. **Typed characters were lost in the window tests (`test_directories_menu`, `test_unicode_clients`).** For a character that is not on the keyboard, `xdotool type` borrows one key and gives it a new meaning each time. A window that reads the key late reads the wrong meaning. Of 6 texts typed this way (3 with the window running, 3 with it paused) none arrived whole.
9. **`test_terminal_tab` took the typed command for its output.** It waited for `200` after typing `seq 1 200`, and the command line already holds that text.
10. **`test_two_tabs_home_chats` clicked the wrong card.** A clicked card goes to the top of the list when the next list comes. The test read the place of another card before that and clicked after it: 5 of 24 runs failed.

## What was done

1. `Cargo.toml`: `opt-level = 2` for `lico-core` and `lico-gui-primitives` in the dev and gate profiles; no debug lines of outside libraries in the gate profile.
2. `fonts.rs` (test code only): the unit tests use the regular faces, chosen by a rule over the installed faces. No font file is added. A new test compares what they draw with what all installed faces draw.
3. `ledger.py`: a process outside the measured tree is read once and then left alone.
4. `testmap.py`: cleaned sources are cached by their text.
5. `tests/test_selection.py`, `test_receipt_at_once.py`, `test_job_tmp.py`, `test_rig_teardown.py`: the small files get a `pytest.ini`.
6. `suite.py`: 8 test threads for `lico-gui`, 4 for `lico-host`; every run writes `private/suite/<stamp>/summary.json` (exit code, guards, load, peaks, jobs, the ten slowest tests).
7. `tools/xtask`: a component is hashed once in a run, however many others depend on it.
8. `simulator.py` (test double): a conversation is merged under a file lock and the file is replaced whole. A new test in `test_agy_peers.py` fails with the old simulator.
9. `src/lico_measure/keyboard.py`: every character outside the keyboard gets a key of its own before the first key is pressed. A test in `tests/test_directories_menu.py` types into a window that is paused.
10. `tests/test_terminal_tab.py`: three waits ask for text that only the output can hold, and the helper refuses a text that is in the command line.
11. `tests/test_two_tabs_home_chats.py`: waits for the new order before it reads the place.

## Before and after

The machine was shared, with a load between 5 and 60, so ranges are given and the two sides were run in alternation where the table says so.

| Measure | Before | After |
|---|---|---|
| Gate build of `lico` | 122.0 MB | 76.4 MB |
| A product window opened and settled, gate build (3 alternating rounds, median of 8 each, load 30-37) | 1.54-1.84 s | 0.46-0.63 s |
| `lico-gui` unit tests, 4 threads | 32.1-32.7 s, 47.7-49.5 s CPU, 289-295 MiB | 14.2-17.1 s, 18.9-22.8 s CPU, 137-152 MiB |
| `lico-gui` unit tests, 8 threads (the new default) | not measured | 10.2-13.5 s, 190-205 MiB |
| One sample of the memory sampler | 25-28 ms CPU | 3.6-6.3 ms CPU |
| `cargo xtask stale` | 12.7-12.9 s | 1.6-1.8 s, all 52 component hashes identical |
| 1,802 selections, old code against new | 94.7 s CPU | 48.0 s CPU, all identical |
| `tests/test_selection.py` (55 tests, large temporary folder) | 246.9 s | 19.8 s |
| `tests/test_receipt_at_once.py` (large temporary folder) | 195.5 s | about 27 s |
| 204 test files, gate build, 5 workers, round 1 | 384.2 s (load 7 at the start) | 294.9 s (load 36 at the start) |
| The same, round 2 | 577.1 s (load 44 at the start) | 431.1 s (load 59 at the start) |
| Highest memory of those runs | 1,165 / 1,054 MiB | 1,195 / 1,164 MiB |

The whole-suite runs took 23 % and 25 % less time although the machine was busier on the new side. The highest memory of the whole suite did **not** fall: it is set by window tests that run at the same time, not by the unit tests.

## Failures in the comparison runs

None of the four comparison runs was green: 9 and 21 tests failed before the change, 12 and 14 after it. These runs use the gate build on a machine loaded by other work.

- 24 tests failed at least once on the old code and 17 on the new code; 12 are the same.
- The 5 seen only on the new code were run again on both sides. Four of them then failed on the old code too (`test_call_rooms_and_mentions`, `test_ssh_sessions_and_files`, `test_terminal_tab`, `test_sandbox_window`: 3 of 8 on the old code and 1 of 8 on the new).
- The fifth, the scan of 46 sockets in `test_llm_discover_speed`, failed once in the comparison and then passed 8 of 8 on both sides.
- `test_times_follow_the_screen` failed in every run of both sides on the gate build.

So no failure was found that this change causes.

The first gate runs after that comparison showed causes 8 and 9. The failures of `test_terminal_tab`, `test_directories_menu` and `test_unicode_clients` were therefore defects of the tests and not only load. After the repair these tests passed 10 of 10 rounds at load 29-32.

## Verification

- The gate, `suite.py run --changed --receipts` (release build, 5 workers). It became green over several runs; a file that passed keeps its receipt and is not run again. No single run executed every test and was green.

| Run | Executed | Result | Time, highest memory | Load |
|---|---|---|---|---|
| `20261215-141714` | 920 tests | 2 failed (the simulator race; a sampler test of this phase that disturbed the real sampler), both repaired | 204.4 s, 1,057 MiB | not recorded |
| `20261215-151022` | 338 tests | 1 failed (`test_llm_discover_speed`, real-time limit), 1 over its time budget (cause 6, repaired) | 91.7 s, 915 MiB | 28-31 |
| `20261215-151832` | 338 tests | 3 failed (causes 8 and 9, repaired), 2 over their time budget (waiting on the disk) | 127.8 s, 896 MiB | 36-44 |
| `20261215-152702` | 612 tests | 3 failed (cause 10, repaired; a new test file widened the selection, so its tests were moved) | 227.4 s, 1,016 MiB | 29 |
| `20261215-154956` | 85 tests, 246 receipts | **passed, no limit broken** | 42.7 s, 403 MiB | 34-36 |

- Font test: 3 of 3 mutants killed. Sampler: random process tables against the old rule, 5 of 5 mutants killed.
- Simulator: the failure appeared once in 300 loops before; after it, 600 loops without a lost or broken conversation.
- `cargo xtask check`, `verify`, `stale`: in order, every receipt matches, nothing stale.
- `tests/budget.toml` is not changed and no assertion was relaxed.

## Not done

- **Other tests that fail under heavy load** stay as they were: `test_times_follow_the_screen` (gate build), `test_llm_discover_speed` (a limit of 300 ms of real time), `test_conversation`, `test_tool_send`, `test_sandbox_window`, `test_call_rooms_and_mentions`, `test_ssh_sessions_and_files`. Their limits were not relaxed and their causes were not examined.
- **`ipc::bots_chats::tests::plan`:** not reproduced in 12 runs on 2 processors and 6 parallel copies on 1 processor, so nothing was changed. The report of its instability stays open.
- **Shorter click delay of the test driver:** it saved 100 ms a click, but `test_directories_menu` then read a message of the previous click (3 of 3 failed). Taken back.
- **Further components out of `lico-gui`:** not started.
- **The slowest window tests** (`test_browser_tab` 36.6 s, `test_card_window` 25.2 s alone) now mostly wait for the product's own timings, such as the card poll and the settling of the window.

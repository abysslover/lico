# M30-P11 Report: The stand-in programs of the tests are written through a child process, by rule

- Status: done (2026-12-23, `lico 0.10.10`)
- Version: 1.0.1
- Plan: [M30-P11 plan](../../../plans/202612/20261223/20261223_22_M30-P11_stand_ins_written_through_a_child_plan.md) (1.1.0)
- Branch: `phase/M30-P11-stand-ins-written-through-a-child`
- Base: `main` (`29a8529`, `lico 0.10.9`)
- Asked by: the owner's word of 2026-12-23 after the close of M30 (improve what was not done and the limits, then go on); the report of M30-P07 named it as not done.

## What a person sees

Nothing. No word of the window, the command line or the protocol changed, and no file of the state. What changed is how the tests make the programs they run, so that a test no longer fails now and then for a reason that has nothing to do with what it tests.

## The cause, measured

The tests of one Rust test binary run in threads, and many of them start programs. A file a process writes is open for writing, for a moment, also in whatever another thread has just forked and not yet replaced by its program. The system refuses to run a file that is open for writing anywhere: "Text file busy". A stand-in for `ssh` that does not start is read by its test as a computer that does not answer.

| 2,000 programs written and run at once, 8 other threads starting programs | Refused with "Text file busy" (three runs) | Time a program |
|---|---|---|
| written by the process itself | 240, 232, 247 | 0.57 to 0.58 ms |
| written through a child process | 0, 0, 0 | 2.54 to 2.56 ms |

About one in eight under that load; in a real test binary it is rarer (3 of 60 runs of the tests of `lico-ssh`), which is why it was met three times in one day and each time taken for something local.

## What was built

| Where | What |
|---|---|
| `components/testkit`, new: `lico-testkit` `0.0.1` | A component for tests only (the standard library, `[dev-dependencies]` lines, no production build). `stand_in(path, text)`: the text as a file with the mode `0700`, whatever the umask is, over whatever was there. `copied(from, to)`: the bytes and the mode of `from`, as `std::fs::copy` gives them. Both by `sh` with `cat`; the path is an argument of the child and the text its input, never a part of its script. |
| The test code of 11 components, of the host program and of `xtask` | 29 places in 20 files that wrote a file and made it runnable, opened it with a runnable mode, or copied it, are turned to the helper; 14 calls of the two older copies of the helper are turned too. 43 programs go through the helper now. |
| `lico-ssh` `0.0.10` | Its public `testing::stand_in` is gone (`STEPPED_CLOCK` and `STEPPED_FIRST` stay); the line of its specification says where the helper is now. |
| `lico-screen-tools` | Its private copy of the helper is gone (test code only, no version change). |
| `tests/test_tab_press_rule.py` | A third rule with its story: in the test code of every Rust source it refuses a file made runnable within 8 lines after the same path was written or after a line that holds the first line of a script, a file opened to be written with a runnable mode, and a file copied by the process. |
| The manifests | 13 `[dev-dependencies]` lines and their names in the lock file (written by hand; `--locked` builds accept it). |

Not changed: any behaviour of the product; the tests in Python; the mode of folders and of files that are only read.

## Verification

| What | Result | Where (scratch folder `00024_m30_p11_stand_ins_through_a_child`) |
|---|---|---|
| The measure | the table above | `busy_measure.rs`, `busy_measure_1.log` |
| Unit and contract tests of `lico-testkit` | 2 and 3 passed | `testkit_test_1.log`, `red_helper_2.log` |
| Red runs of the helper's test: a helper that writes the file itself, one that copies it itself | both fail the test and name the file that was busy; the source put back byte for byte | `red_helper.sh`, `red_helper_2.log` (the first form of the test did not fail: `red_helper_1.log`, see below) |
| The rule over the tree before and now | on `main`: 770 sources, 414 with test code, 29 refused. Now: 773 sources, 416 with test code, 0 refused, 43 programs through the helper | `rule_tree_1.log` |
| Red runs of the rule: one place put back as it was on `main`, five places, one of each form | 5 of 5 named with file and line; every file put back byte for byte | `red.py`, `red_1.log` |
| The tests of every component that was turned | 20 receipts re-recorded by the components' own test runs, twice (after the turn, and after the repair of the helper's test); `every receipt matches its inputs` | `receipts_1.log`, `receipts_2.log` |
| The touched modules of the host program; the tests of `xtask` | 64 passed, 5 ignored; 29 passed | `host_test_1.log` |
| The system tests (three of the places are in them; neither the suite nor the receipts run them) | 10 of 10 passed with the real host binary and the fake engine | `system_1.log` |
| The whole workspace with every test target | compiles with no warning | `check_2.log` |
| The rules of the components and the module graph | `the components are in order`; 98 modules, cycles 0, two-way pairs 0 | `checks_1.log` |
| What a change of the new component selects | 4 files of the suite (the guards); the host program as before: over 100 suite files 7 of 60 | `fanout_after_1.log` |
| The gate (`suite run --changed --receipts`) | 856 tests in 192 files on 5 workers, 856 passed, 13 skipped by receipt; 182.8 s (the hook's limit is 300 s); peak 1,166.1 MiB (limit 1,536 MiB); build 33.7 s and 22.8 s for the tests, its peak 1,339.3 MiB | `gate_1.log` |

New tests: 5 in Rust (the new component), 2 in Python (the rule, in a file that was there). No test was removed or weakened; the tests that were turned assert what they asserted.

## Mistakes of this phase

1. **The helper's own unit test had no teeth.** It made a stand-in, then its copy, then ran both. The copy takes 2 ms, and by then a file the process wrote itself is no longer busy either: a helper put back to `fs::write` passed the test. The red run showed it. The test now runs each program right after it was made, and both broken helpers fail it. Without the red run the test would have stood as proof of something it did not show.
2. **The rule's first form** named a function `test_code`, which the test runner took for a test, and did not see `File::create(p.clone())` (it looked for a comma after the path). Both were found by the first run of the rule's own test and repaired before anything was counted.
3. **The milestone said "17 more test files to read".** Read with the rule, it was 29 places in 20 files, and one more copy of the helper than was known.
4. **Added after the phase (M30-P12).** This phase left a test red on `main`: `tests/test_selection.py` pins the list of the components, the list lacked `lico-testkit`, and the gate above did not run that file (a file that entered the tree selected no test that reads which files exist). Found and repaired by M30-P12, with the rule. Also not said above: the fixture path of `components/sandbox/tests/contract.rs` was reworded in two places (same meaning) because the commit guard read the whole staged file.

## Limits

- **The rule reads text.** It does not see a file written in one function and made runnable in another, or more than 8 lines later; a write over a program that is there already; a mode that comes from a variable. A reading of every runnable mode left in the test code (27 lines) found folders only, and one child shell that writes and makes runnable by itself.
- **The tests in Python are not looked at.** A test process of the suite starts its programs from one thread; no failure of this kind was seen there. If a rig starts programs from threads one day, the same cause applies and the rule does not cover it.
- **Files of data are copied through a child too** (two archives in the tests of `lico-gui-files`, one record in the tests of `lico-chats`): the text of a source does not say what a file is, so every `fs::copy` of test code is refused. It costs 2 ms a copy.
- **A stand-in is `0700` everywhere** (some places had `0755`). No test needed another mode; one that does gives the mode after the helper wrote the file, which the rule lets pass.
- **A change of `lico-testkit` makes the receipts of 20 components stale**, so their own tests run again (as they did twice here). It selects 4 files of the suite in Python. A leaf that many tests use should change seldom.
- **The gate of this phase is nearly the whole suite** (192 of 209 files): 13 manifests got a line, and the manifest of a component selects widely. Said in the plan before it was run. M30-P12 is about the manifest whose version line alone changed; a new dependency line is another case and rightly selects the tests.
- **The rare failure of a test of `ssh_record`** (the first line added to a silent far end, 2 in some 300 runs) is not this cause: that test already wrote its stand-in through a child. It stays open.
- **The job of the gate left 13 processes behind**, which the runner of heavy jobs stopped (8 to 11 in the gates of the earlier phases of this day). Not looked into here.

## Personal data and security

- A stand-in is closed to other users whatever the umask of the process is; the helpers write only where a test tells them to.
- `lico-testkit` is named in `[dev-dependencies]` only; `cargo xtask check` holds `depends` equal to the real dependencies, so it cannot come into a production build unseen.
- Nothing was written outside the folders of the tests and the scratch folder; nothing was run on another computer.

## Steps

| Step | What |
|---|---|
| 1 | The measure and the reading of the places |
| 2 | `lico-testkit`: the two functions, the tests, the specification |
| 3 | The `[dev-dependencies]` lines and the lock file; the places turned; the two older helpers removed; `lico-ssh` `0.0.10` |
| 4 | The rule, its story and its two tests; the red runs of the rule and of the helper's test; the repair of the helper's test |
| 5 | Receipts, component rules, the host's modules, the system tests |
| 6 | Version `0.10.10`, the documents, the gate, this report |

All of it is one commit on the branch (its sha is in the milestone's publication line and in the pull request).

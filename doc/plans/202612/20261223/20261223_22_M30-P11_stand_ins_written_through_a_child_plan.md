# M30-P11 Plan: The stand-in programs of the tests are written through a child process, by rule

- Status: done
- Version: 1.1.0
- Branch: `phase/M30-P11-stand-ins-written-through-a-child`
- Base: `main` (`29a8529`, `lico 0.10.9`)
- Target release: `0.10.10`
- Approved: the owner's word of 2026-12-23 after the close of M30 (go on as recommended, improve what was not done and the limits, then go to the next step).

## Problem

A test of Lico often stands in for a program (`ssh`, `curl`, `agy`, the engine of the browser tab, a runner) with a small script it writes itself, or runs a copy of a program. The tests of one Rust test binary run in threads, and many of them start programs. A file the test process writes is open for writing, for a moment, also in whatever another thread has just forked and not yet replaced by its program. The system refuses to run a file that is open for writing anywhere ("Text file busy"), so now and then a stand-in does not start, and the test reads that as the fault it was written to find: a computer that does not answer, a tool that is missing.

It was found three times on 2026-12-23, each time in another place, and each time repaired where it was found:

| Where | How it showed | What was done then |
|---|---|---|
| the tests of `lico-ssh` (M30-P02) | 3 of 60 runs: a stand-in for `ssh` read as a computer that does not answer | a helper `testing::stand_in` in `lico-ssh` |
| a test of the clipboard picture (a gate run) | the helper program "not found" | a second copy of the helper in `lico-screen-tools` |
| a gate run of M30-P07 | one test failed, and with a renamed test file the whole suite ran again | nothing: named as an open cause |

Two copies of one helper, and every other test that writes a program still writes it itself. The report of M30-P07 names it as not done; this phase does it.

## Measured before the design

- **How often.** With 8 other threads starting programs, 2,000 programs written and run at once, three runs (`busy_measure.rs`, `busy_measure_1.log`): written by the process itself, 240, 232 and 247 of 2,000 were refused with "Text file busy" (0.57 ms a program); written through a child process, 0, 0 and 0 of 2,000 (2.54 to 2.56 ms a program).
- **Where.** A reading of the test code of every Rust source (the rule below, run on `main`): 29 places in 20 files write or copy a file themselves that is or may be a program, and 14 calls go through one of the two older helpers.

## What is built

1. **One helper, in a component for tests only: `lico-testkit` `0.0.1`** (`components/testkit`, the standard library only, used through `[dev-dependencies]` lines and in no production build).
   - `stand_in(path, text)`: the text as a file with the mode `0700`, written by a child (`sh` with `cat`), over whatever was there.
   - `copied(from, to)`: the bytes and the mode of `from`, as `std::fs::copy` gives them, written by a child.
2. **Every place is turned to it**: the 29 places, and the 14 calls of the two older helpers. The two older helpers are removed (`lico-ssh` `0.0.10`: its public `testing::stand_in` is gone, `STEPPED_CLOCK` and `STEPPED_FIRST` stay; the one of `lico-screen-tools` was private to its tests).
3. **A rule refuses the forms by their text**, in `tests/test_tab_press_rule.py` (the file of the text rules, a guard of every change; no new test file, which would select the whole suite at its first run). In the test code of a Rust source (a test file, a file of test support, the tests at the end of another source):
   - a file made runnable within 8 lines after the same path was written, or after a line that holds the first line of a script and is not the call of the helper;
   - a file opened to be written with a mode that lets it be run;
   - a file copied by the process (the text does not say what the file is, and a copy through a child costs 2 ms).

## What the rule cannot see, and is said in its story

A file written in one function and made runnable in another, or more than 8 lines later; a write over a program that is there already; a mode that comes from a variable. Not refused because nothing of it is wrong: the mode of a folder, the mode of a file that is only read, a mode given to a file the helper wrote, a script handed to `/bin/sh` as its argument, a file a child shell writes. The tests in Python are not looked at: a test process of the suite starts its programs from one thread.

## Where the code goes, and what it selects

Thirteen manifests get a `[dev-dependencies]` line, and a manifest of a component selects widely (`fanout_after_1.log` of M30-P10: 192 files for three of them). The gate of this phase is therefore nearly the whole suite, once. That is the cost of turning every place at once, and it is said here before it is run; M30-P12 is about the manifest whose version line alone changed, which is another case.

| Part | What |
|---|---|
| `components/testkit` (new, `0.0.1`) | `stand_in`, `copied`, 2 unit tests and 3 contract tests, `SPEC.md`, the receipt |
| 11 components and the host program and `xtask` | the `[dev-dependencies]` line; their test code turned |
| `lico-ssh` `0.0.10` | `testing::stand_in` removed, the line of the specification |
| `tests/test_tab_press_rule.py` | the third rule, its story, the test over the tree, the test of its forms |

No behaviour of the product changes: nothing a person sees, no word of the protocol, no file of the state.

## What differs from the plan as first written (1.1.0)

- **The helper's own unit test had no teeth, found by its red run.** It made the stand-in, then its copy, then ran both: the copy takes 2 ms, and by then a file the process wrote itself is no longer busy either. A helper put back to writing the file itself passed it. The test now runs each right after it was made; a helper that writes itself and one that copies itself both fail it (`red_helper_2.log`).
- **The system tests were run for real** (`cargo xtask system`, 10 of 10 passed): three of the places turned are in the system tests of the browser tab, which neither the suite nor the receipts run.
- **`xtask` takes the helper too** (one place in its tests): the rule of the components accepts a `[dev-dependencies]` line of the tools on a component.
- **A change of `lico-testkit` makes the receipts of 20 components stale** (every component that uses it, and the ones that use those in their tests), so their own tests run again; of the suite in Python it selects 4 files. A leaf that many tests use should change seldom; said in the report as a cost.

## Personal data and security

- The helpers write only where a test tells them to, and a stand-in is closed to other users (`0700`, whatever the umask is).
- The path and the text are never a part of the child's script: the path is its argument, the text its input.
- Nothing of it is in a production build: `lico-testkit` is named only in `[dev-dependencies]`, and the rule of the components (`cargo xtask check`) keeps `depends` equal to the real dependencies.

## Steps

1. The measure (`busy_measure.rs`) and the reading of the places.
2. `lico-testkit`: the two functions, their tests, the specification.
3. The `[dev-dependencies]` lines and the lock file; every place turned; the two older helpers removed; `lico-ssh` `0.0.10`.
4. The rule in `tests/test_tab_press_rule.py`: on `main` it finds the 29 places, on the branch none; a red run with one place put back.
5. The receipts of the components, `cargo xtask check` and `verify`, the tests of the touched modules of the host program.
6. Version `0.10.10`, the documents, the gate, the report, the commit, the publication.

## Acceptance

| What | Checked by |
|---|---|
| a program written or copied through the helper runs at once under threads that start programs | the unit test of `lico-testkit` (150 stand-ins and copies, 8 threads), the measure (0 of 2,000, three runs) |
| a stand-in holds its text byte for byte with the mode `0700`; a copy has the bytes and the mode of its source | the contract tests of `lico-testkit` |
| no test code writes or copies a program itself | the rule over the tree: 29 places on `main`, 0 on the branch |
| the rule names each form and lets the helper and the modes of folders pass | the test of the rule's forms; a red run with a place put back |
| every test that was turned still passes | the receipts of the components re-recorded by their own test runs; the touched modules of the host program; the gate |
| the limits of the suite hold | the gate: under 300 s for the hook, peak under 1,536 MiB |

## Manual inspection

Nothing a person sees changes; there is no picture to look at. What can be read: the rule's story in `tests/test_tab_press_rule.py`, `components/testkit/SPEC.md`, and the logs of the measure and of the rule over the tree in the scratch folder of the phase.

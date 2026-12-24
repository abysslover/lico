# M30-P21 Report: What was measured is not measured again

- Status: done (2026-12-25, `lico 0.10.20`)
- Version: 1.0.1
- Plan: [M30-P21 plan](../../../plans/202612/20261225/20261225_13_M30-P21_what_was_measured_is_not_measured_again_plan.md) (1.0.1)
- Branch: `phase/M30-P21-what-was-measured-is-not-measured-again`
- Verdict: pending (nothing of the window changed; the logs of the measure and of the trials are the evidence)
- Published: 2026-12-25, pull request #61, `main` at `f82487f0`

## What a person sees

Nothing. What changed is how long the measure of a held file takes after a small change.

## What was asked, and what was found

The owner's word of 2026-12-25: a change should be done in about ten seconds with its build. M30-P20 timed a line inside the largest file of the kernel at 223.3 s from the edit to the end of the gate, 106.2 s of it the measure of the file, and found that no arrangement of the same work makes that measure short: a fault costs about two seconds of one core, and the file has a hundred.

The measure asked everything again. One line changed inside one function, and the 99 faults of the other functions, which had the text they had when they were last measured, were built and run again under tests that were all still there.

## What was built

- **What a measure found of each fault is kept** (`src/lico_measure/solid_kept.py`): in private files under the build root, beside the copies of the tree, not tracked. How the fault ended, and for one that was noticed only because the tests did not end, which tests.
- **A fault is named by the function it stands in**: how many lines of the promise stand before the function, its head line and its whole body to the character, where in that text the fault is, what is swapped for what.
- **What was found is taken again, and the fault not run, only while all of this is so**: the function has the text it had; the file promises what it promised (the lines outside the bodies of its functions); the tests of the component hold every line they held (tests may be added, none taken away or changed); the measure tries the same swaps with the same patience. A fault that went unnoticed is never kept.
- **The tests as they are still run, once**, also when no fault is run: a record is written only of a tree whose tests pass.
- **The whole measure stays**: `measure --whole` takes nothing from the last measure, `verify` never does. The report of a measure says how many faults were run now and how many were taken as the last measure found them.

## The numbers

**The kernel measured once, whole, so that its results are kept** (`survey_1.log`): 440 of 440 noticed, 13 of 17 files held, 437.0 s on twelve workers. The same numbers as the measure of M30-P20.

**The trial of M30-P20 again**: one line inside a body of `core.rs`, no promise, no value and no test changed, on the committed tree (`trial_1.log`):

| Step | M30-P20 | Now |
|---|---|---|
| The kernel's own tests | 3.9 s | 1.1 s |
| The program built again | 9.3 s | 9.2 s |
| The selection asked | 1.3 s | 4.6 s |
| The record of the file measured again in the cage | 106.2 s (91 faults built and run, 9 that do not build) | 6.9 s (1 fault run, 99 taken as the last measure found them) |
| The receipts of the twelve components the change makes stale | 84.6 s | 105.0 s |
| The gate | 18.0 s | 28.7 s (its build 4.6 s, its tests 6.4 s) |
| From the change to the end of the gate | 223.3 s | 155.5 s |

Of the 6.9 s of the measure: 0.2 s the copy, 4.2 s the tests as they are (the copy is built after the change, and its tests run twice), 2.4 s the one fault.

The steps this phase did not touch took longer than in the trial of M30-P20 (the receipts by 20 s, the gate by 11 s, the selection by 3 s): one run each, beside other work of the machine. They are said as they were measured.

**A test added to the kernel** (`added_1.log`): every record of the kernel becomes stale (13 to measure again). Measured again: 440 of 440, no fault run, 456 taken as the last measure found them, 7.4 s (2.8 s the copy, 3.5 s the tests as they are). The measure of M30-P20 for the same thing: 417.9 s.

**Nothing changed, measured again** (`survey_2.log` to `survey_4.log`): no fault run, 1.1 s, twice; 11.8 s the first time, straight after the whole measure (9.2 s of it before the first test ran; not seen again).

## Is what is taken again what a whole measure finds?

For the change of the trial, yes (`trial_1_measure.out`, `trial_1_whole.out`): with the line changed, the measure that ran one fault and took 99 said 91 of 91 noticed and 9 that do not build; the whole measure of the same file on the same tree, every fault run, said the same, in 111.7 s.

That is one change. What the reuse rests on in general is said in the next section.

## What this rests on

A fault that is taken again is not asked whether the other functions of the file still lead the tests to it. A change in one function can, in principle, make the tests no longer reach a line of another, whose faults are then said to be noticed as they were.

The records already rested on the same thing one step out: the record of a file stands when another file of its component changes, and a change inside a held file may add tests without a new measure. This phase takes the step inside the file too. It is written in the tool (`solid_kept.py`), in the guide of the tests, and here. `verify` runs every fault of every record and is there for a doubt; the publication does not run it, by the owner's word that nothing is measured twice.

## Verification

- **The tool tests** (`tests/test_selection_solid.py`, 15 tests, 24 s): two new ones. One, without a build: the names of the faults (a function that changed, functions that moved, a comment inside a function, the same body under two heads, a line of the promise taken away, another line of the same function changed) and the reading of the kept file (a test added, a test line taken away or changed, another promise, another tool, another file, a line that says `survived` written by hand, five files that cannot be read). The other with a real crate in the cage: nothing kept, both faults run; one function changed, its one fault run and the other taken; a test added, no fault run and the tests as they are run once; asked for whole, every fault run; an added test that fails, refused; a test line changed, nothing taken and the fault it held unnoticed; an unnoticed fault run every time.
- **Each condition taken out of the new module in turn** (the lines of the tests, the promise, `survived` read as kept, the function reduced to the one line): the first three turned the tool tests red. The fourth did not, and an assertion was added that does (another line of the same function changed, below the fault).
- **The gate of the first step** (`gate_1.log`): 122 tests in 10 files, 122 passed, 24.8 s, peak 508.4 MiB.
- **The records**: 77, none stale, after both trials put back what they changed (`0 file(s) differ`).
- **The gate of the last step**: its numbers are in the commit message and in the request for the publication.

## Open

- **The receipts are now two thirds of a change of the kernel** (105.0 s of 155.5 s): twelve components recorded one after another. That is the next phase.
- **Carried from M30-P20, not touched**: five faults of the kernel still hold the tests for the whole patience (4 in `log.rs`, 1 in `session.rs`), two wait a constant of twenty seconds, and one test failed once in 320 runs under 64 copies at once (`a_line_that_could_not_be_written_to_the_agent_is_not_submitted`), cause not found. With the kept results the five cost their sixty seconds only when their own function changes.

## Limits

- **A change inside the largest file of the kernel is not inside ten seconds**: 155.5 s to the end of the gate. The kernel's own tests and the measure together are 8.0 s; the receipts (105.0 s), the gate (28.7 s) and the build of the program (9.2 s) are the rest.
- **The first measure of a file on a machine is whole**: the kept results are private files of one working tree. A new clone, or a build folder that was emptied, pays the whole measure once (437 s for the kernel).
- **A function with many faults costs all of them when one character of it changes**: the name of a fault holds the whole text of its function.
- **A test line taken away or changed makes every fault of the component run again**, as it made every record stale before.
- **One machine, one morning**: each time is one run.

## Personal data and security

No endpoint and no stored user data changed. The kept results hold hashes of source lines and of test lines, names of tests and the words `noticed`, `no_end` and `no_build`; they are private files of the build root and are not tracked. Faulty sources were built and run only in the cage.

## Steps

| Step | What | State |
|---|---|---|
| S1 | The tool: the kept results, the measure that takes them, its tests; the `Published` line owed to the report of M30-P20 | done (`6b85e8f8`) |
| S2 | The kernel measured once, whole; the trial on `core.rs`; a test added to the kernel | done |
| S3 | Version, documents, gate, commit | done |

## Next

The receipts of the components a change makes stale (105 s): recorded together, or left by a change that the kernel's own tests hold. Then the five faults that still hold the tests, and the open test above.

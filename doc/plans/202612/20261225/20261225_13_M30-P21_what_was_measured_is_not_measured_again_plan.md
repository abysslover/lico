# M30-P21 Plan: What was measured is not measured again

- Status: done (2026-12-25, `lico 0.10.20`)
- Version: 1.0.1
- Branch: `phase/M30-P21-what-was-measured-is-not-measured-again`
- Base: `main` at `b9e80117` (`lico 0.10.19`)
- Target release: `0.10.20`
- Approved: the owner's word of 2026-12-25 (a change should be done in about ten seconds with its build) and the standing word to go on; M30-P20 named this as the next step.

## Problem

M30-P20 made the measure of the largest file of the kernel shorter (198 s to 106 s) and timed a line inside it from the edit to the end of the gate: 223.3 s. Of those, 106.2 s is the measure of the file and 84.6 s the receipts of the twelve components the change makes stale.

The measure is long because it asks everything again. One line changed inside one function of `core.rs`, and all 91 small faults of the file were built and run, 90 of them in functions that have the text they had when they were last measured, against tests that are all still there. The same is true of a test that is added: every record of the component becomes stale, and the whole kernel (440 faults, 418 s) is measured again though no fault can be noticed less by one test more.

A single fault alone takes 2.3 s. The measure of a small change should be a few of those, not all of them.

## Design

1. **What a measure found of a fault is kept.** After every measure, what was found of each small change of a file is written to a private file under the build root, beside the copies of the tree (`private/build/solid/kept/`, not tracked): how it ended, and for one that was noticed only because the tests did not end, which tests. A fault that went unnoticed, or that ended in a way the measure does not know, is never kept.
2. **A fault is named by the function it stands in.** The name is a hash of: how many lines of the promise stand before the function, the head line and the whole body of the function to the character, where in that text the fault is, and what is swapped for what. Outside the functions (a function written on one line) it is the line itself. A function that changed in any character, a comment too, has no fault that was measured.
3. **What was found is taken again only while it still says something of the tree.** All of this must be so, or every fault of the file runs:
   - what the file promises is what it was: the lines outside the bodies of its functions;
   - the test code of the component holds every line it held when the fault was measured: tests may have been added, none taken away or changed;
   - the measure tries the same swaps with the same patience.
4. **The tests as they are still run, once.** Also when no fault is run: a record is written only of a tree whose tests pass.
5. **The whole measure stays.** `measure --whole` takes nothing from the last measure, and `verify` never does. The report says how many faults were run now and how many were taken as the last measure found them. A file of the kept results that is gone or cannot be read means that every fault runs.

## What this rests on

A fault that is taken again is not asked whether the other functions of the file still lead the tests to it. A change in function `g` can, in principle, make the tests no longer reach a line of function `f`, whose faults are then said to be noticed as they were.

The records already rest on the same thing one step out: the record of a file stands when another file of its component changes, and a change inside a held file may add tests without a new measure of what the tests before it held. This phase makes that step inside the file too, and says so in the documents of the tool. What holds it is what holds the records: `verify` runs every fault of every record again, and is there for a doubt.

## What is not changed

- The form of `tests/solid.toml` and what a record says (`changes` counts every fault that was built, run now or before).
- The rule of the selection (`solid_change`), the guard that no commit holds a stale record, and the publication, which measures nothing again.
- The cage: every fault that is run is built and run inside it, as before.
- No limit, no ratchet and no guard is taken away or raised.

## Steps

- S1 the tool: the kept results (`src/lico_measure/solid_kept.py`), the measure that takes them, its tests; each condition shown to turn a test red when it is taken out.
- S2 the kernel measured once, whole, so that its results are kept; then the trial of M30-P20 on `core.rs` again (one line changed, every step timed), and a test added to the kernel with every record of the kernel measured again.
- S3 version, documents, the `Published` line owed to the report of M30-P20, gate, commit.

## Acceptance

| Criterion | Checked by |
|---|---|
| A change inside one function runs the faults of that function and no other | the tool test with a real crate; the trial log |
| A test that was added runs no fault, and the tests as they are run once | the tool test; the log of the kernel measured again after an added test |
| A test line taken away or changed, a changed promise, another tool: every fault runs | the tool tests |
| A fault that went unnoticed is never taken again | the tool tests |
| What was taken again is what a whole measure finds | the kernel measured whole after the trials, beside the kept results |
| The measure of a line of `core.rs`, and the whole trial, by how much shorter | the trial log, beside the one of M30-P20 |
| What is still not inside ten seconds is said with its number | the report |
| No ratchet raised, no file over 800 lines, the gate inside its limits | the guard tests, the gate log |

## Personal data and security

No endpoint and no stored user data change. The kept results hold hashes of source lines, names of tests and the words `noticed`, `no_end` and `no_build`; they are private files of the build root and are not tracked. Faulty sources are built and run only in the cage.

## Manual inspection

Nothing a person sees changes. The logs of the measure and of the trials are the things to look at.

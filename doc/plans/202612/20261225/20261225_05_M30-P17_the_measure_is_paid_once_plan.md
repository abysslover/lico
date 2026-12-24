# M30-P17 Plan: The measure is paid once, and no test waits out a constant

- Status: done (2026-12-25, `lico 0.10.16`)
- Version: 1.0.1
- Branch: `phase/M30-P17-the-measure-is-paid-once`
- Base: `main` (`404982a0`, `lico 0.10.15`)
- Target release: `0.10.16`
- Approved: the owner's word of 2026-12-25 on the report of M30-P16, after he asked why a phase takes about thirty minutes: take away the measure that is repeated before a publication and the waits that are not needed, so that the work goes faster; then go on with `lico-creds` (M30-P18).

## Problem

M30-P16 took about thirty minutes of machine time beside the writing. Where it went (the logs of that phase):

| Step | Time | Needed |
|---|---|---|
| The caged measure of the kernel in the phase (440 small changes, 6 workers) | 15 min 30 s | yes, once |
| The same 13 records measured again in the check before the publication | 15 min 7 s | no: the same tree, the same tests, 25 minutes later |
| The gate | 2 min 45 s | yes |
| The clean-clone build before the publication | 2 min 54 s to 14 min 4 s | yes (the version line changed) |

Inside the measure, each of the 440 changes built the library three times over (its tests, the library for the tests beside it, the examples of its documents) and ran tests that took 5.0 s, of which 5 s were one test that waits out the five seconds a replay waits for a reader that takes nothing.

## Design

1. **A record is measured once.** The check before a publication no longer measures the records of the phase again; it asks that no record is stale (`solid list`: `0 to measure again`), which the gate asks too (the guard in `tests/test_tab_press_rule.py`). What this gives up is said in the report: a record that holds by chance is then found when its tests change again, not at the publication.
2. **No test waits out a constant of the code.** The queue of a connection holds its wait as a value: `Sub::new` gives the five seconds, and the crate-private `Sub::waiting(cap, wait)` gives another to a test of the rule. The five seconds are held by an assertion on the value instead of by waiting them.
3. **For a changed source the measure runs the tests inside the library first** (`cargo test --lib`), and the tests beside it and the examples of its documents only when those noticed nothing. A change the library's own tests notice costs one build instead of three. What a change is counted as does not change: it is noticed when either run notices it.
4. **Not taken away**: the three tests of the stop of the host (2.7 s) wait the real times of the stop, which are what they test. The gate, the scans and the clean-clone build stay.

## Steps

- S1 the wait of the queue as a value; the test of the rule and of the five seconds.
- S2 the measure: the library first; a test on a real small crate.
- S3 the records of the kernel measured again with it, timed against M30-P16.
- S4 the publication routine without the second measure; versions, documents, gate, commit.

## Acceptance

| Criterion | Checked by |
|---|---|
| The kernel's own tests take under 3 s (5.0 s before) | `unit_*.log` |
| The 13 records of the kernel hold when measured again, in less time than 15 min 30 s | `again_1.log`, `again_2.log` |
| A change noticed only by a test beside the library is still noticed; one the library notices is built and run once | the new test in `tests/test_selection_solid.py` |
| No ratchet raised, no file over 800 lines, the gate inside its limits | the guard tests, the gate log |

## Personal data and security

No endpoint and no stored user data change. The measure runs changed sources in the cage as before; the new first run is in the same cage with the same limits.

## Manual inspection

Nothing a person sees changes. The times in the report are the thing to look at.

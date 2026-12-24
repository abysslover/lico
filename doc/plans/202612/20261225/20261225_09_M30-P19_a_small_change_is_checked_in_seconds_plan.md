# M30-P19 Plan: A small change is checked in seconds

- Status: done (2026-12-25, `lico 0.10.18`)
- Version: 1.0.1
- Branch: `phase/M30-P19-a-change-in-ten-seconds`
- Base: `main` at `03fb4331` (`lico 0.10.17`)
- Target release: `0.10.18`
- Approved: the owner's word of 2026-12-25 on the report of M30-P18: a phase holds few changes, so a change should be done in about ten seconds with its build, not in about three minutes.

## Problem

What one small change costs was measured on the tree of `0.10.17`: one line inside the body of a function of a source file that its own tests hold (`creds.rs` of `lico-creds`), no promise, no value and no test changed.

| Step | Time |
|---|---|
| The component's own tests | 0.3 s |
| The program built again | 2.0 s |
| The record of the file measured again (9 small faults, in the cage) | 4.9 s |
| The gate (`suite run --changed --receipts`) | 35.6 s |

The build and the tests are inside ten seconds already. The gate is not, and two things of it are not of the change:

- **The records file selects the tests of the tool.** Measuring the file again writes its record, and a change of the records ran `tests/test_selection_solid.py`: 20.7 s of a made crate built and run in the cage, which tests the tool and reads no record of the tree. Every other test of that gate was done in 4.4 s.
- **The look at the records is slow.** Every commit asks that no record is stale; that took 2.8 s, nearly all of it in the lexer of the measure, which asked a pattern at every character of every source.

The gate's own build took 11.6 s there; how much of that is of one change is not known yet (its folder had not been built since several phases) and is measured again here.

## Design

1. **The lexer takes the plain runs of a source at once.** Nothing it looks for begins with a character outside six (`/`, `"`, `'`, `b`, `r`, `#`), so a run without them is copied whole. What it gives must not change by one character: it is compared with the lexer of the last commit on every tracked Rust source and on texts made to be hard, and its rule is stated by a test.
2. **A change of the records runs the tests of the records.** The test that looks over the records of the tree moves beside the guard that asks that none is stale (`tests/test_tab_press_rule.py`), and the records file names that file. The tests of the tool stay due when the tool changes.
3. **The same small change is measured again**, step by step, on the committed tree, with the receipt of the component recorded as the routine asks.

## What is not changed

- No limit, no ratchet and no guard is taken away or raised. The measure of a changed file still runs before its record is kept.
- What a change of a promise, of a value or of a test of a component selects is as before: those that use it.
- The costs that are of a phase and of a publication, not of a change, are as they were and are said in the report: the version line (the program built for release and the tests of the version), the scans and the build from two clean clones.

## Steps

- S1 the lexer, its comparison and its test; the test of the records moved; the records file named for it. Gate, commit.
- S2 the small change measured again on the committed tree; a file of the kernel measured the same way, for the other end.
- S3 version, documents, the `Published` lines owed to the reports of M30-P17 and M30-P18, gate, commit.

## Acceptance

| Criterion | Checked by |
|---|---|
| The lexer gives what it gave | the comparison on every tracked Rust source and 20,000 made texts, its log |
| A small change inside a held file of a small component is checked in about ten seconds, build and gate included | the trial, its log, step by step |
| What is not inside ten seconds is said with its number | the trial on a file of the kernel; the report |
| No ratchet raised, no file over 800 lines, the gate inside its limits | the guard tests, the gate log |

## Personal data and security

No endpoint and no stored user data change. The trial changes one line of a source and puts it back; it is built and run in the cage as every changed source is.

## Manual inspection

Nothing a person sees changes. The trial log is the thing to look at.

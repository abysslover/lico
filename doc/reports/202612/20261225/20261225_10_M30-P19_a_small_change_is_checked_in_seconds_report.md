# M30-P19 Report: A small change is checked in seconds

- Status: done (2026-12-25, `lico 0.10.18`)
- Version: 1.0.1
- Plan: [M30-P19 plan](../../../plans/202612/20261225/20261225_09_M30-P19_a_small_change_is_checked_in_seconds_plan.md) (1.0.1)
- Branch: `phase/M30-P19-a-change-in-ten-seconds`
- Verdict: pending (nothing of the window changed; the trial logs are the evidence)
- Published: 2026-12-25, pull request #59, `main` at `48c19e23`

## What a person sees

Nothing. What changed is how long a small change takes from the edit to the end of the gate.

## What was asked, and what was found

The owner's word on the report of M30-P18: a phase holds few changes, so a change should be done in about ten seconds with its build, not in about three minutes.

What one small change costs was measured with a real change, step by step: one line inside the body of a function of a source file that its own tests hold, no promise, no value and no test changed. On the tree of `0.10.17`, in `creds.rs` of `lico-creds` (`trial_2.log`):

| Step | Time |
|---|---|
| The component's own tests | 0.3 s |
| The program built again | 2.0 s |
| The record of the file measured again in the cage (9 small faults) | 4.9 s |
| The gate | 35.6 s |

So the build and the tests were inside ten seconds already; the three minutes were never the build. Of the 35.6 s of the gate, 20.7 s were one test file and 11.6 s the gate's own build; every other test was done in 4.4 s. Two things were not of the change:

- **The records file selected the tests of the tool.** Measuring a file again writes its record, and a change of `tests/solid.toml` ran `tests/test_selection_solid.py`: a made crate built and run in the cage, which tests the tool and reads no record of the tree.
- **The look at the records was slow.** Every commit asks that no record is stale. That took 2.78 s, nearly all of it in the lexer of the measure, which asked a pattern at every character of every source (3.9 million times for the 77 records).

The 11.6 s of the gate's build were not of one change either: its folder had not been built since several phases. For one change it is 2.6 s (`trial_3.log`).

## What was built

1. **The lexer takes the plain runs of a source at once.** Nothing it looks for begins with a character outside six (`/`, `"`, `'`, `b`, `r`, `#`), so a run without them is copied whole. It gives what it gave: compared with the lexer of the last commit on the 788 tracked Rust sources (9.3 million characters) and on 20,000 made texts, each asked both ways, 0 differ (`same_blanked_2.log`). Its rule is stated by a test now (`tests/test_selection_solid.py`): a comment, a comment inside a comment, a text, a raw text, a character, a lifetime, the last letter of a name before a text.
2. **A change of the records runs the tests of the records.** The test that looks over the records of the tree (which files they name, the pinned number of them) moved beside the guard that asks that none is stale (`tests/test_tab_press_rule.py`), and `tests/solid.toml` names that file in the map. The tests of the tool stay due when the tool changes.

## The numbers

The same change of one line, on the committed tree after the first step (`trial_3.log`), with the receipt of the component recorded as the routine asks:

| Step | `0.10.17` | Now |
|---|---|---|
| The component's own tests | 0.3 s | 0.4 s |
| The program built again | 2.0 s | 2.2 s |
| The record measured again in the cage (9 of 9) | 4.9 s | 3.9 s |
| The receipt of the component recorded | not run | 2.2 s |
| The gate | 35.6 s | 6.2 s (its build 2.6 s, its tests 1.2 s) |
| From the change to the end of the gate | about 43 s without the receipt | 16.2 s |
| What the commit hook runs again | | 2.4 s (nothing to run) |

- Of the 16.2 s, 1.3 s are a look at the selection that the trial prints and the routine does not need, and the first two steps are run again inside the two that follow (the receipt runs the component's tests, the gate builds the program). The steps a commit needs are the measure, the receipt and the gate: 12.3 s.
- The lexer: the tracked Rust sources, both ways, 1.03 s (9.38 s); the look at the records 0.46 s (2.78 s) (`same_blanked_2.log`).

**The other end: a file of the kernel** (`core.rs`, 91 small faults, `trial_4.log`), the same kind of change:

| Step | Time |
|---|---|
| The kernel's own tests | 5.2 s |
| The program built again | 2.6 s |
| The record measured again in the cage (91 of 91; 4 by tests that did not end, 8 did not build) | 198.3 s |
| The receipt of the kernel recorded | 7.1 s |
| The gate | 41.2 s (the own tests of the ten components that depend on the kernel: 35.4 s) |
| From the change to the end of the gate | 255.7 s |

So a change is built and tried by its own tests in 2.6 s (a small component) to 7.8 s (the kernel), and the commit of it costs 16 s for a small held file and more than four minutes for the largest file of the kernel.

## What is not inside ten seconds, and why

- **The measure of a large file.** A record is kept only after every small fault of the file was built and tried again: 91 builds of the kernel's tests for `core.rs`, about ten seconds each on six workers, and four of them wait sixty seconds for tests that do not end. It is paid once for a commit, not for each edit.
- **The components that depend on the kernel.** A change the kernel's own tests hold runs no test of the host, but the receipt of each component names what it depends on, so the ten that depend on the kernel run their own tests again: 35 s in the gate.
- **What is of a phase, not of a change**: the version line builds the program for release and runs the tests of the version (28.2 s and 19.4 s of build in the gate of M30-P18).
- **What is of a publication**: the scans, the guard tests on the committed tree (45 s) and the build from two clean clones (136 s): 3 min 6 s for M30-P17 and M30-P18 together. Phases published together pay it once.
- **A change of a promise, of a value or of a test of a component** selects those that use it, as before: for `lico-creds` in M30-P18 that was 924 tests, 186.6 s.

## Verification

- **The lexer**: `same_blanked_2.log` (0 differ of 788 sources and 20,000 made texts, both ways).
- **The tests of the tool, of the records and of the selection**: the three files whole, 75 passed; in the gate of the first step 120 tests in 10 files passed, 23.0 s, peak 478.6 MiB (`gate_1.log`).
- **The trials**: `trial_2.log` (before), `trial_3.log` (now), `trial_4.log` (the kernel). Each put back what it changed; the tree was as committed after each.
- **The receipts and the gate of the last step**: `receipts_2.log`, `gate_2.log`; their numbers are in the commit message and in the request for the publication.

## Mistakes, said as they are

- **The first trial measured two steps of six.** Its script named the file of what a step printed by the first word of the step, which is a path for four of them; those four failed at once and their times were 0.0 s (`trial_1.log`). It was seen in the log and run again; the tree was as committed after both.
- **The gate of the kernel trial ended with one failure that is of the trial**: it recorded the receipt of the kernel only, and the ten components that depend on it had receipts of the kernel as it was (`cargo xtask verify`). The routine records them all; the trial put everything back.
- **The records file named the tests of the tool since M30-P13**, and every phase that measured a file paid twenty seconds for it without the question being asked.

## Limits

- **Ten seconds are reached for the edit, not for every commit.** The numbers above say where: 12 to 16 s for a small held file, minutes for a large one.
- **One machine, one morning**: each time is one run, beside other work of the machine.
- **The trial is one kind of change** (one line inside a body). A change that adds a test only, or one outside any held file, was not timed here.
- **The lexer is compared, not proved**: the same output on every source of the tree and on made texts of the forms it knows.

## Personal data and security

No endpoint and no stored user data changed. The trials changed one line of a source and put it back; each was built and run in the cage as every changed source is.

## Steps

| Step | What | State |
|---|---|---|
| S1 | The lexer, its comparison and its test; the test of the records moved; the records file named for it | done (`1b002ff8`) |
| S2 | The small change measured again; a file of the kernel the same way | done |
| S3 | Version, documents, the `Published` lines of the reports of M30-P17 and M30-P18, gate, commit | done |

## Next

By what the trial of the kernel shows, in the order of what each saves: the tool names the faults whose tests do not end, and those tests are made to end (four in `core.rs`, sixty seconds each); a change the kernel's own tests hold leaves the receipts of the components that depend on it as they are, as it leaves the tests of the host; then the components M30-P13 measured below their whole (`lico-chats` first). The owner's check of M30 (G3) is open.

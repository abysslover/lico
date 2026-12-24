# M30-P17 Report: The measure is paid once, and no test waits out a constant

- Status: done (2026-12-25, `lico 0.10.16`)
- Version: 1.0.1
- Plan: [M30-P17 plan](../../../plans/202612/20261225/20261225_05_M30-P17_the_measure_is_paid_once_plan.md) (1.0.1)
- Branch: `phase/M30-P17-the-measure-is-paid-once`
- Verdict: pending (nothing of the window changed; the times are the evidence)
- Published: 2026-12-25, pull request #58 (with the other of the two), `main` at `03fb4331`

## What a person sees

Nothing. No word of the host and no picture of the window changed. What changed is how long the work on the tests takes.

## What was asked, and what was found

After M30-P16 the owner asked why a phase takes about thirty minutes, and then said: take away the measure that is repeated before a publication and the waits that are not needed, so that the work goes faster. Where the thirty minutes of M30-P16 went, from its logs:

| Step | Time | Needed |
|---|---|---|
| The caged measure of the kernel in the phase (440 small changes, 6 workers) | 15 min 30 s | yes, once |
| The same 13 records measured again in the check before the publication | 15 min 7 s | no: the same tree and the same tests, 25 minutes later |
| The gate | 2 min 45 s | yes |
| The build from two clean clones before the publication | 2 min 54 s for M30-P15, 14 min 4 s for M30-P16 | yes: the version line changed |

Inside the measure two more things were found:

- **One test of the kernel waited out a constant.** The tests of `lico-core` took 5.0 s, and 5 s of them were one test that waits the five seconds a replay waits for a reader that takes nothing (`time_unchanged.log`). Every one of the 440 changes paid them, in each of the copies.
- **Each change built the library three times.** `cargo test` builds the tests inside the library, the library again for the tests beside it, and the examples of its documents; a change that the tests inside the library notice needs the first only.

## What was built

1. **The check before a publication measures nothing again.** It asks that no record is stale (`solid list`: `0 to measure again`), which the guard of every commit asks too. `solid verify` stays in the tool for a doubt. The test guide says so (`tests/README.md`).
2. **The wait of the queue is a value.** `Sub::new` gives the five seconds as before; `Sub::waiting(cap, wait)`, private to the component, gives a queue with another wait. The test of the rule (a reader that takes nothing is told to begin again before the record is read) waits 60 ms, and a new test states that a queue as the host makes it waits five seconds, that a replay waits only while there is no room, and that a reader who takes a line ends the wait. `lico-core 0.0.17`: no name and no answer changed.
3. **For a changed source the measure runs the tests inside the library first** (`cargo test --lib`), and the whole `cargo test` only when those noticed nothing. The tests as they are run whole, as before. A change is noticed when either run notices it, as before; a change that does not build or whose tests do not end is counted as before. A new test of the tool runs the real tool on a small crate in the cage: a change the library holds is run once, a change only the tests beside the library hold is run twice and noticed, and the unchanged tree is run whole (`tests/test_selection_solid.py`).

## The numbers

| | M30-P16 | Now | From |
|---|---|---|---|
| The tests of `lico-core` (159 unit tests, 11 of the contract) | 5.0 s | 2.7 s | `unit_1.log` to `unit_4.log` |
| The 13 records of the kernel measured again (440 changes, 6 workers) | 15 min 30 s | 9 min 33 s | `again_2.log` |
| The same before the publication | 15 min 7 s | 0 | the routine |
| Noticed | 440 of 440 | 440 of 440 | `again_2.log` |
| Noticed by tests that then did not end | 9 | 9 | `again_2.log` |

- The kernel was measured twice in this phase: `again_1.log` (10 min 52 s, 440 of 440) and, after the new test was changed, `again_2.log`. Twenty minutes of machine time were spent here to save them later.
- Records: 73 as before, none stale (`solid list`: `73 record(s), 0 to measure again`).
- For a phase like M30-P16 the machine time is now the measure (about ten minutes), the gate and the build from two clean clones; the fifteen minutes of the second measure are gone. Two phases published together pay the clean build once.

## Verification

- **The component's tests**: 159 unit tests and 11 of the contract pass, 2.7 s (`unit_1.log` to `unit_4.log`).
- **The tool's tests**: the whole file of them with the guard tests (`guards_2.log`); the new test runs the real tool on a real crate in the cage.
- **The caged measure** (`again_2.log`): 13 of 13 files solid, 440 of 440.
- **The guard tests, the receipts and the gate**: the logs `guards_2.log`, `receipts_2.log` and `gate_2.log` of the scratch folder of the phase (the first run of each, `_1`, is the one that found the mistake below); their numbers are in the commit message and in the request for the publication.

## Mistakes of this phase

- **The first form of the faster measure changed the words of a refusal, and the gate found it.** It ran the tests inside the library first for the unchanged tree too. A component whose tests pass once and not when they are run again was then refused with the words of tests that do not pass at all, since the second run came inside the first pass. A test of the tool states those words and failed in the guard tests and in the gate (`guards_1.log`, `gate_1.log`: 1 failed of 859). The lead had run four tests of that file after the change and not the file. The unchanged tree is run whole again; only a changed source runs the library first. The records of the kernel were measured with the first form (`again_2.log`); what it counted for a changed source is the same in both forms, so they were not measured a third time.
- **The first draft of the new test made four faults end by not ending.** It gave the replay ten minutes where it should not wait at all, so a fault that makes it wait held the test until the tool stopped it: 5 of the 79 faults of `session.rs` were noticed that way in `again_1.log`, 1 before. The test now gives ten seconds and fails when more than five passed, so such a fault fails the test: 1 again in `again_2.log`. The kernel was measured again for it.
- **The second measure was kept for three publications without asking what it bought.** It was written into the routine in M30-P13 as "a record cannot reach `main` unverified"; the phase had measured the same tree minutes before each time.

## Limits

- **A record that holds by chance is found later.** The measure runs each fault once, and a test that sees a fault only by the order of its threads can earn a record. The second measure at the publication was a second draw; what is left is the measure when the tests of the component change, and `verify` on a doubt.
- **The times are of one machine on one night**, with other work running beside (the load is not mine to choose). The ratio is what to read: the same 440 changes, the same six workers.
- **The first run does not help a change that only the tests beside the library notice**: it is built and run twice, as the new test shows. In the kernel most changes are noticed inside the library.
- **The three tests of the stop of the host take 2.7 s.** They wait the real times of the stop; giving them other times would test another stop.

## Personal data and security

No endpoint and no stored user data changed. Every source changed on purpose was built and run in the cage; the new first run uses the same cage, the same folders and the same limits.

## Steps

| Step | What | State |
|---|---|---|
| S1 | The wait of the queue as a value; the test of the rule and of the five seconds | done |
| S2 | The measure: the library first; a test on a real small crate | done |
| S3 | The records of the kernel measured again with it, twice | done |
| S4 | The publication routine without the second measure; versions, documents, gate, commit | done |

## Next

`lico-creds` (M30-P18): 10 of 102 small faults noticed by its own tests, the weakest of the components.

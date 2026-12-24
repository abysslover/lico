# M30-P20 Plan: The measure of a file of the kernel is short

- Status: done (2026-12-25, `lico 0.10.19`)
- Version: 1.0.1
- Branch: `phase/M30-P20-the-measure-of-a-kernel-file-is-short`
- Base: `main` at `48c19e23` (`lico 0.10.18`)
- Target release: `0.10.19`
- Approved: the owner's word of 2026-12-25 (a change should be done in about ten seconds with its build) and the standing word to go on; M30-P19 named this as the next step.

## Problem

M30-P19 measured both ends of a change. A line inside a small held file is checked in 16 s. A line inside `core.rs` of the kernel took 255.7 s from the edit to the end of the gate, and 198.3 s of that was the measure of the file: 99 small faults, each built and run against the kernel's own tests.

The measure did not say where its time went. With the seconds of each part and of each fault (this phase, first step) the same measure, 193 s on six workers, reads:

| Where | What | Cost |
|---|---|---|
| Four faults | The tests never end (a `break` that became `continue` in the loop that ends the providers, twice; an empty piece of the record taken for lines, twice). Each waits the whole patience of the measure. | 4 x 60.9 s |
| Five faults | A test waits a constant of twenty seconds before it can fail (a stop that was refused is waited for by the child process that asked for it; a session that is never announced). | 5 x 22 s |
| Every fault | The kernel's own tests take 2.7 s, and two of them make that: one waits out the 2.4 s a stop may take, one the 1.2 s a stop waits for a held lock. | 99 x 2.3 s |

The third line is also in every run of the kernel's tests by hand: of the 5.2 s that "own tests after a change" took, 2.7 s was waiting.

M30-P17 said that no test of the kernel waits out a constant. That was true of the queue it repaired and not of the stop: these two tests were not looked at. It is said here as a mistake.

## Design

1. **The measure says where its time goes.** `--times` prints the seconds of the copies, of the tests as they are and of the changes, and the ten longest changes. A change that was noticed only because the tests did not end is named with its line and with the tests that did not end (those the unchanged run reported and this run did not).
2. **The times of a stop are a value.** `host_stop` keeps its name, its answer and its times (1.5 s for the registry, 0.3 s before the work, 2.4 s for the work). The rules are in a private function that takes the times, so a test names short ones and no test waits out the times of the host. One test states what the times of the host must keep: the process is gone before the three seconds a window waits for it.
3. **A test that can be held by a fault ends by itself.** The three calls that a fault turns into a loop without end (the end of the providers, twice; a replay of a record that is gone) run on a thread of their own and are waited for a few seconds, with the function the kernel has for that (`within`). A child process that asked for a stop and was refused ends at once.
4. **The test of the stop that did two things is two tests.** One holds the list of sessions and sees the agent of a session ended and the parts told; its part comes back when the test has said what it saw, so nothing is waited out. The other gives a part that never comes back and sees the process end by itself, with a short time.

## What is not changed

- No name, no answer and no time of the host changes; `lico-core` gets a patch version for the private rearrangement.
- No limit, no ratchet and no guard is taken away or raised, and the patience of the measure (sixty seconds, or twenty times the unchanged run) stays.
- What the tests of the stop state is kept: the reply does not wait for a held lock, the registry is asked to be kept, the list is waited for, the agents are ended, the parts are told, the process ends though a part never returns, the refusals and their words.

## Steps

- S1 the measure: times, named waits. The kernel: the times of a stop as a value, the tests that end by themselves. The kernel measured again, whole.
- S2 the trial of M30-P19 on `core.rs` again (one line changed, every step timed).
- S3 version, documents, the `Published` line owed to the report of M30-P19, gate, commit.

## Acceptance

| Criterion | Checked by |
|---|---|
| Every file of the kernel is still held by its own tests, and no change is noticed only by waiting | the measure of the whole kernel, its log |
| The kernel's own tests take under a second | the test run, its log |
| The tests whose times were shortened are stable under load | the tests run some hundreds of times, many at once; its log |
| The measure of `core.rs` and the whole trial are shorter, by how much | the trial log, step by step, beside the one of M30-P19 |
| What is still not inside ten seconds is said with its number | the report |
| No ratchet raised, no file over 800 lines, the gate inside its limits | the guard tests, the gate log |

## Personal data and security

No endpoint and no stored user data change. The times of `host_stop` are not changed and cannot be named from outside the kernel. Faulty sources are built and run only in the cage.

## Manual inspection

Nothing a person sees changes. The logs of the measure and of the trial are the things to look at.

# M30-P20 Report: The measure of a file of the kernel is short

- Status: done (2026-12-25, `lico 0.10.19`)
- Version: 1.0.1
- Plan: [M30-P20 plan](../../../plans/202612/20261225/20261225_11_M30-P20_the_measure_of_a_file_of_the_kernel_is_short_plan.md) (1.0.1)
- Branch: `phase/M30-P20-the-measure-of-a-kernel-file-is-short`
- Verdict: pending (nothing of the window changed; the logs of the measure and of the trial are the evidence)
- Published: 2026-12-25, pull request #60, `main` at `b9e80117`

## What a person sees

Nothing. What changed is how long the kernel's own tests take, how long the measure of a file of the kernel takes, and what the measure says about its own time.

## What was asked, and what was found

The owner's word of 2026-12-25: a change should be done in about ten seconds with its build. M30-P19 found the other end of that: a line inside `core.rs` of the kernel took 255.7 s to the end of the gate, 198.3 s of it the measure of the file, and the measure did not say where its time went.

The first thing built was therefore the measure saying it. The same measure of `core.rs`, 193 s on six workers (`measure_1.log`):

| Where | What | Cost |
|---|---|---|
| Four faults | The tests never end: a `break` that became `continue` in the loop that ends the providers (twice), an empty piece of the record taken for lines (twice). Each waits the whole patience of the measure. | 4 x 60.9 s |
| Five faults | A test waits a constant of twenty seconds before it can fail: a child process that asked for a stop and was refused waits to be ended; a session that is never announced. | 5 x 22 s |
| Every fault | The kernel's own tests take 2.7 s, and two tests of the stop make that: one waits out the 2.4 s a stop may take, the other the 1.2 s a stop waits for a held lock (`times_lib_1.log`). | 99 x 2.3 s |

The third line was also in every run of the kernel's tests by hand.

## What was built

1. **The measure says where its time goes.** `--times` prints the seconds of the copies, of the tests as they are and of the changes, the least, middle and longest change, and the ten longest. A change that was noticed only because the tests did not end is named with its line and with the tests that did not end: those the unchanged run reported and this run did not.
2. **The times of a stop are a value** (`lico-core 0.0.18`). `host_stop` keeps its name, its answer and its times (1.5 s for the registry, 0.3 s before the work, 2.4 s for the work); the rules are in a private function that takes the times. The tests name short ones, and one test states what the times of the host must keep: the host is gone before the three seconds a window waits for it.
3. **A test that a fault could hold ends by itself.** The three calls that a fault turns into a loop without end run on a thread of their own and are waited for three or five seconds, with the function the kernel has for that (`within`). A child process that asked for a stop and was refused ends at once.
4. **The test of the stop that did two things is two tests.** One holds the list of sessions and sees the agent of a session ended and the parts told; its part comes back when the test has said what it saw, so the process ends right then. The other gives a part that never comes back and sees the process end by itself. The first keeps the 1.2 s the host has for the list (it is not waited out), so its margin is larger than before; the second waits a third of a second.

## The numbers

**The kernel's own tests** (`unit_1.log`): 161 unit tests in 0.42 s (159 in 2.70 s), and 11 of the contract in 0.05 s as before.

**The whole kernel measured again** (`again_1.log`), which the changed tests made due:

| | M30-P16 | Now |
|---|---|---|
| Changes noticed | 440 of 440 | 440 of 440 |
| Files held | 13 of 17 | 13 of 17 |
| Time | 15 min 30 s on six workers | 6 min 58 s on twelve |
| Noticed only by tests that did not end | not named | 5, named: 4 in `log.rs`, 1 in `session.rs` |

`core.rs`: 91 of 91, none by waiting (4 before).

**The trial of M30-P19 again**: one line inside a body of `core.rs`, no promise, no value and no test changed, on the committed tree (`trial_1.log`):

| Step | M30-P19 | Now |
|---|---|---|
| The kernel's own tests | 5.2 s | 3.9 s |
| The program built again | 2.6 s | 9.3 s (the first build of that folder after the commit of this phase) |
| The record of the file measured again in the cage | 198.3 s on six workers | 106.2 s on twelve |
| The receipts | 7.1 s (the kernel only: a mistake of that trial) | 84.6 s (all twelve that the change made stale, one after another) |
| The gate | 41.2 s, one failure of the trial | 18.0 s (its build 11.5 s, its tests 3.9 s), all passed |
| From the change to the end of the gate | 255.7 s | 223.3 s |

The two columns are not the same trial: the one of M30-P19 recorded one receipt and left the other eleven to the gate, where they ran (35.4 s) and failed the check of the receipts. This one does what the routine does.

## What the measure showed, and what it means

- **More workers do not make a file of a hundred faults short.** One fault alone on the machine takes 2.3 s (`measure_2.log`, one worker: 12 faults in 27.8 s). On twelve workers the middle one takes 9.1 s, and the twelve spent 903.9 s between them on what one worker alone does in about 230 s (100 faults of 2.3 s): the machine is full, and twelve workers do the work of about three.
- **The build is not the cost of a fault**: after one changed function the test program of the kernel is built again in 0.5 s, with or without the lines of the debug information (`build_cost_2.log`); a run through the cage with nothing to build takes 0.7 s (`one_run_1.log`).
- **So the measure of a file is its number of faults times about two seconds of one core**, and no arrangement of the same work brings `core.rs` near ten seconds. What does is not doing the work again: a function that is as it was, in a file whose lines outside its functions are as they were, under tests none of which was taken away, was measured already. That is the next phase.
- **The receipts are now the second cost**: twelve components recorded one after another, 84.6 s.

## Verification

- **The kernel's tests under load** (`repeat_1.log`, `repeat_2.log`): 240 runs, 24 at once: all passed (0.92 s to 1.15 s a run). 320 runs, 64 at once: 319 passed (2.44 s to 2.90 s a run); the one that failed is said below.
- **The tests of the tool, of the records and of the selection**, the three files whole: 75 passed in 41.6 s (`tool_tests_1.log`).
- **The receipts and the gate of the first step** (`receipts_1.log`, `gate_1.log`): every receipt matches its inputs; 843 tests in 157 files, 843 passed, 11 skipped by receipt, 156.9 s of 180 s, peak 1,145.2 MiB of 1,536 MiB. The selection was wide, and rightly: lines of tests changed and private names were added to `core.rs`.
- **The records**: 77, none stale.
- **The gate of the last step**: its numbers are in the commit message and in the request for the publication.

## Mistakes, said as they are

- **M30-P17 stated that no test of the kernel waits out a constant.** It repaired the queue and did not look at the stop: two tests waited 2.7 s and 1.5 s, in every run of the kernel's tests and under every fault of every measure of the kernel since M30-P15.
- **The trial of M30-P19 recorded one receipt of twelve**, so its 255.7 s was short of what the routine costs by about a minute, and its report named the dependents as 35.4 s of the gate where they are 84.6 s of receipts.
- **The test count in the specification of the kernel said 77** while there were 159; it says 161 now. No rule of the tree reads it.

## Open

- **One run of 320 failed under 64 copies at once**: `a_line_that_could_not_be_written_to_the_agent_is_not_submitted`, a test this phase did not touch: a line sent to an agent that had closed its input was taken for written. The cause is not found. One reading, not shown: while another thread starts a process, the copy of that process holds the reading end of every pipe of the test program until it becomes its own program, and a write into a pipe that anyone can still read succeeds. If that is it, the test belongs in a process of its own, as the tests of the dirty mark are.
- **Five faults of the kernel still hold the tests for the whole patience** (4 in `log.rs`, 1 in `session.rs`): loops inside the reading of a log and the bound of the inputs. Each costs sixty seconds of one worker whenever its file is measured.
- **Two faults still wait a constant of twenty seconds** (a session that is never announced): the wait is inside `start_session`.

## Limits

- **A change inside the largest file of the kernel is still minutes from the edit to the end of the gate** (223.3 s). This phase halved its measure and found why the rest cannot be had the same way.
- **One machine, one morning**: each time is one run, beside other work of the machine.
- **The measure with twelve workers was not compared with six on the same tree**: the two measures of `core.rs` differ in the tests as well as in the workers.

## Personal data and security

No endpoint and no stored user data changed. The times of `host_stop` are as they were and cannot be named from outside the kernel. Faulty sources were built and run only in the cage; the two builds outside it added a function that nothing calls to a copy of the tree.

## Steps

| Step | What | State |
|---|---|---|
| S1 | The measure: times, named waits. The kernel: the times of a stop as a value, the tests that end by themselves. The kernel measured again, whole | done (`fc93c63b`) |
| S2 | The trial of M30-P19 on `core.rs` again | done |
| S3 | Version, documents, the `Published` line of the report of M30-P19, gate, commit | done |

## Next

In the order of what each saves for a change inside a held file of the kernel: what was measured is not measured again (106 s of the 223 s); the receipts of the components a change made stale are recorded together, or a change the kernel's own tests hold leaves them (85 s); then the five faults that still hold the tests, and the open test above.

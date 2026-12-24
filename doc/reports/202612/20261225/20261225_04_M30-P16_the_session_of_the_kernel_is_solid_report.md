# M30-P16 Report: The session of the kernel is held by its own tests

- Status: done (2026-12-25, `lico 0.10.15`)
- Version: 1.0.1
- Plan: [M30-P16 plan](../../../plans/202612/20261225/20261225_03_M30-P16_the_session_of_the_kernel_is_solid_plan.md) (1.0.0)
- Branch: `phase/M30-P16-the-session-of-the-kernel-is-solid`
- Published: 2026-12-25, pull request #57, `main` at `404982a0`
- Verdict: pending (nothing of the window changed; the measure is the evidence)

## What a person sees

Nothing. No word of the host and no picture of the window changed. What changed is that a change inside `session.rs`, the file of the kernel (`lico-core`) that holds a session and the queue of a connection, runs the tests of the kernel and no longer the tests of the 51 modules of the host that use it. With it, every source file of the kernel that has a rule to try is held by the kernel's own tests.

## What was asked, and what was found

The owner's remark on M30-P12 was that a change of the kernel runs most of the suite though a solid contract should keep its users out. After M30-P15, one file of the kernel was left: `session.rs`, 32 of 79 small faults noticed by the kernel's own tests. This phase is that file, by the standing word to go on.

Two things were found:

- **The rules of `session.rs` are rules of values, and none had a test of its own.** What counts as a conversation, what a restart restores, who said a line, how far a text was forwarded, when a connection that never reads is cut off: each was reached by a test of the host or by the tests of another file of the kernel, and none was stated. No process is needed to test any of them.
- **A test of the kernel could fail by the order of the threads, and the published `0.10.14` carries it.** The first caged measure of this phase was refused before it began: the tool runs the tests of the component as they are first, and one failed (`measure_session_1.log`). The mark "the list of sessions changed" is one value for the whole process. Three tests set it and read it back (one of `flags.rs`, one of the record of a session, one of the contract); a lock kept those apart from each other, but not from the tests that set the mark as a side effect on other threads: a state that changes, a title, a tab opened again. Such tests came into the same process with `0.10.13` (one file), `0.10.14` (four files) and this phase (two files). The cause is this order and not the load of the machine: the test read "not marked" right after another thread marked.

## What was built

1. **16 tests in `lico-core`** (158 unit tests of its own now, 142 before; 11 of the contract as before):

| File (new, beside `session.rs`) | Tests | What they hold |
|---|---|---|
| `session_queue_tests.rs` | 4 | a reader waits for a line and is given the one that waits; a connection that never reads its replies is cut off past four times its bound and its reader is told the end; a line that does not fit drops the reader of that session once, with one word, and the word is counted in the bytes that wait; what a reader took makes room again |
| `session_rules_tests.rs` | 12 | a new session holds no conversation and each sign of one is enough (seven signs; two plain lines are not, three are); a turn that is open is not opened again and closing one stamps nothing; a session that stops running forgets the exchange between agents, and only its end forgets what the person allowed; no line is written for a deleted session and a record that failed ends the session; the look of a session says text only for a session of text and holds its newest lines; a session found after a restart has its newest lines, no process, its provider, the time of its state and the title of the first thing a person asked; the first thing a person says names the conversation and nothing else does; the line before what was said tells who said it; how far a text was forwarded only rises while it is remembered, and a person begins at zero; an input never goes back to an earlier state and its readers are told each step; the questions that wait for the person are bounded (64, each cut to 200) and each is told to the readers; a reply of a peer that was held back is written as what a session said and ends no exchange |

2. **How the tests reach what they test.** Each test builds its sessions by hand in a folder of the run. The queue is read by a thread of the test that is waited for two seconds at most, so a fault that makes a reader wait for ever fails the test instead of holding it. A record that fails is a folder that is not there.
3. **The three tests that read the mark of the process judge themselves in a process of their own.** Each runs the test program again for itself alone (`--exact NAME --test-threads=1`) and passes when that process says that one test passed. The lock they shared is gone: it kept the readers apart and nothing else. No wait and no retry was added.
4. **`lico-core 0.0.16`**: no name and no answer changed. No place had to be taken away: every fault of `session.rs` could be noticed by a test.

## The numbers

Caged measure (`measure_session_2.log`, 3 min 29 s on 6 workers; the other records of the kernel again in `again_1.log`, 12 min 1 s), against M30-P15 (`again_1.log` of that phase):

| File | Before: noticed of built | After | |
|---|---|---|---|
| `session.rs` | 32 of 79 | 79 of 79 (1 by a test that did not end) | solid |
| `flags.rs` | 3 of 3 | 3 of 3 | solid (its test changed) |
| the other eleven solid files | 358 of 358 | 358 of 358 (8 by tests that did not end) | solid (as before) |
| **`lico-core`** | **393 of 440 (89.3 %), 12 of 17 files** | **440 of 440, 13 of 17 files** | |

- The four files without a record (`approvals.rs`, `kept.rs`, `lib.rs`, `slot.rs`) hold no place the measure makes a change in (`survey_core_1.log` of M30-P14: "no change to try"). So every file of the kernel that can be measured is solid.
- `session.rs` was solid in the first caged measure that ran; no test of the session was changed after a measure. The three tests of the mark were changed between the refused measure and that one.
- **Records**: 73 (72 before), pinned in `tests/test_selection_solid.py`; none stale (`solid list`: `73 record(s), 0 to measure again`).
- **What a change inside each file selects of the 212 files of the suite** (`selection_after_2.log`): `session.rs` 158 before, 4 now; the thirteen solid files of `lico-core` 2,052 before, 52 now. This holds once this commit is the base: in the commit itself the selection stays wide, since lines of existing tests changed.
- Over all components, with the other 49 as M30-P13 measured them: 6,369 of 8,782 faults noticed (72.5 %; 6,322 before), 73 of 302 source files solid.

## Verification

- **The component's tests**: 158 unit tests and 11 of the contract pass (`unit_4.log` to `unit_6.log`: three runs after the repair, 5.0 s each), and pass in every copy of the caged measures, twice.
- **The guard tests** (`guards_1.log`): 80 passed in 51.6 s (selection with every bound at its value, sizes, hidden characters, the cage, the records, the rule that a test never writes a file it then runs).
- **Receipts**: 12 components whose inputs changed were tested and earned theirs (`receipts_1.log`: `lico-calls`, `lico-chats`, `lico-cli`, `lico-core`, `lico-gui-editor`, `lico-gui-files`, `lico-gui-transcript`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-screen-tools`, `lico-ssh`); none stale, every receipt matches its inputs.
- **Gate**: `suite run --changed --receipts` (`gate_1.log`): 825 tests in 160 files, 825 passed, 11 skipped by receipt, 164.5 s of 180 s, peak 1,280.0 MiB of 1,536 MiB. The selection is wide once more, and rightly: this phase adds two test modules to `session.rs`, which are lines outside its bodies, and changes lines of existing tests.

## Mistakes of this phase and of the ones before

- **`0.10.13` and `0.10.14` were published with a test that can fail by the order of the threads.** The lead added tests that set the mark of the process on other threads and did not ask what else in the process reads it. The gate and the two publications ran those tests many times without a failure, so it is rare; it is a failure of a test and not of the host, whose tick is the only reader there. What found it is the first step of the caged measure, which runs the tests as they are, twice, in every copy.
- **The lock was taken for a protection it was not.** It was written for two readers; every test that came later and marks was outside it.

## Limits

- **One fault of `session.rs` is noticed by a test that does not end**; nine in the kernel. They are counted as noticed and counted apart; those records are earned partly by waiting.
- **A test in a process of its own costs a start of the test program** (three more starts; the tests of the component take 5.0 s of their 30 s as before). A fourth test that reads the mark must do the same; no rule of the tree says so yet.
- **The tests were written with the list of unnoticed faults at hand.** Each states a rule in the words of the component, and none names a fault; but the list decided which rules were written first, and a rule the measure makes no fault for (a text, a number, a bound off by one) is as held or unheld as before. The bounds 64 and 200 and the factor four of the queue are stated by the tests; the others are not all.
- **Other records may hold by chance.** The measure runs each fault once. Every record is measured again when its tests change and at each publication that adds it; no record is measured several times on purpose.
- **The other components are as M30-P13 left them**, and three still cannot be measured in the cage.

## Personal data and security

No endpoint and no stored user data changed. The tests write under the temporary folder of the run and start no program but the test program itself; no test gives a session a process number. Every source changed on purpose was built and run in the cage; none outside it.

## Steps

| Step | What | State |
|---|---|---|
| S1 | The tests of the queue of a connection | done |
| S2 | The tests of the rules of a session | done |
| S3 | The caged measure: refused once (a test of the mark failed as the tree was), the three tests repaired, then solid at the first measure that ran | done |
| S4 | The records of the kernel measured again; the pinned count | done |
| S5 | Versions, documents, gate, commit | done |

## Next

The kernel is done. `lico-creds` (10 of 102 noticed) is the weakest of the other components.

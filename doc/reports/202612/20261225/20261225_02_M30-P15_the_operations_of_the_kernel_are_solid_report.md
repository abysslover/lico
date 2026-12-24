# M30-P15 Report: The operations of the kernel are held by its own tests

- Status: done (2026-12-25, `lico 0.10.14`)
- Version: 1.0.1
- Plan: [M30-P15 plan](../../../plans/202612/20261225/20261225_01_M30-P15_the_operations_of_the_kernel_are_solid_plan.md) (1.0.0)
- Branch: `phase/M30-P15-the-operations-of-the-kernel-are-solid`
- Published: 2026-12-25, pull request #56, `main` at `894ae7a6`
- Verdict: pending (nothing of the window changed; the measure is the evidence)

## What a person sees

Nothing. No word of the host and no picture of the window changed. What changed is that a change inside `core.rs`, the file of the kernel (`lico-core`) that holds its operations, runs the tests of the kernel and no longer the tests of the 51 modules of the host that use it.

## What was asked, and what was found

The owner's remark on M30-P12 was that a change of the kernel runs most of the suite though a solid contract should keep its users out. After M30-P14, 11 of the 17 source files of the kernel were solid; the two largest were not: `core.rs` (11 of 91 small faults noticed by the kernel's own tests) and `session.rs` (11 of 79). This phase is `core.rs`, by the standing word to go on.

Two things were found:

- **Every operation of `core.rs` was tested, but only from outside.** The start of an agent, the status, the stop, a deletion, a return, the views, a page of lines: each is held by tests of the host that start a host process and talk to it through its socket. No test of the component called them. Those tests are the tests of the host as a whole and stay where they are; the rules got tests of their own in the component, against the functions, on a state built by hand.
- **One record of M30-P14 was held by chance.** Measuring the records of the kernel again (their tests had changed) gave `hooks.rs` 3 of 5, where M30-P14 had measured 5 of 5 twice. The two defaults "a part that has no word waits for no person" and "... says of no tool that it works" were held only by two assertions of the contract tests that are true or false by the order of the threads: the parts are registered for the whole test process, and the assertion sees the fault only when a part of another test was registered before it ran. A test that gives its parts to its own thread holds both now, and the file was solid again in the next measure.

## What was built

1. **30 tests in `lico-core`** (142 unit tests of its own now, 112 before; 11 of the contract as before):

| File (new, beside `core.rs`) | Tests | What they hold |
|---|---|---|
| `core/views_tests.rs` | 14 | where a view stands when it is attached (what it missed, a gap, a stale generation, an unknown session); 64 views of one connection and no more, the views of no connection not counted; a view of no connection expires ten minutes after it was made; the views of a connection that closed; a page of lines from memory and from the record; a gap when the lines are ahead or no longer there; the lines sent after a place, from memory and from the record, to a reader that falls behind and to one that is full (told once to begin again); the counts of the host |
| `core/life_tests.rs` | 5 | the stop of the providers waits for a session lock that is let go in time; a driver's session that is alive, ended, refused; a deletion asks the parts in order, stops the driver, tells the reader, touches nothing of another session and removes a worktree only when a part agreed; the return of a program and of a driver's session gives a new generation, and a failed return leaves the old one |
| `core/status_tests.rs` | 4 | what the status says of a plain session and of a session of a program; a working session that said nothing for long is stalled unless a part says it waits for the person; a tab opened again is the last, an open one never moves |
| `core/agent_tests.rs` | 3 | a session is announced when its first lines are there, or at once when its agent ended; a line written to its agent is submitted, one that could not be written is not; an agent that ended is an exited session |
| `core/stop_tests.rs` | 3 | the stop is refused for another build, under a session, under a sign-in, and while one is under way; it waits for the list of sessions and ends their agents; the process ends though a part never returns; the seconds of a stall are the ones the environment names |
| `hooks_tests.rs` | 1 | a part that has no word waits for no person and says of no tool that it works (see above) |

2. **How the tests reach what they test.** The agent is a stand-in program written through the test kit (`lico_testkit::stand_in`, a dev-dependency of the component now). The stop ends the process it runs in, and the seconds of a stall are read once for a process: each of the three tests of `stop_tests.rs` runs itself again in a process of its own, which does the work and prints what it saw, and the first half judges what was printed. A fault that makes the stop come too early ends that child, not the tests.
3. **One rule got a name**: `view_stays(view, now)`, a private function of two values. It was a test inside a closure of `view_attach` that read the clock itself, so no test could give it a view ten minutes old.
4. **`lico-core 0.0.15`**: no name and no answer changed. No place had to be taken away: every fault of `core.rs` could be noticed by a test.

## The numbers

Caged measure (`measure_core_1.log`, 4 min 50 s on 6 workers; all records of the kernel again in `again_2.log`), against M30-P14 (`survey_core_1.log` of that phase):

| File | Before: noticed of built | After | |
|---|---|---|---|
| `core.rs` | 11 of 91 | 91 of 91 (4 by tests that did not end) | solid |
| `hooks.rs` | 5 of 5, by chance (3 of 5 in `again_1.log`) | 5 of 5 | solid |
| the other ten solid files | 265 of 265 | 265 of 265 | solid (as before) |
| `session.rs` | 11 of 79 | 32 of 79 | not solid |
| **`lico-core`** | **292 of 440 (66.4 %), 11 of 17 files** | **393 of 440 (89.3 %), 12 of 17 files** | |

- `core.rs` was solid in the first caged measure after the tests were written; no test was changed after a measure.
- `session.rs` went from 11 to 32 without a test of its own: the tests of the operations use it. 47 faults are left, all that is left in `lico-core`.
- **Records**: 72 (71 before), pinned in `tests/test_selection_solid.py`; none stale (`solid list`: `72 record(s), 0 to measure again`).
- **What a change inside each file selects of the 212 files of the suite** (`selection_after_1.log`): `core.rs` 151 before, 4 now; the twelve solid files of `lico-core` 1,894 before, 48 now.
- Over all components, with the other 49 as M30-P13 measured them: 6,322 of 8,782 faults noticed (72.0 %; 6,221 before), 72 of 302 source files solid.

## Verification

- **The component's tests**: 142 unit tests and 11 of the contract pass (`unit_2.log` to `unit_5.log`: four runs, 5.0 s each), and pass in every copy of the caged measure, twice.
- **The first run of the new tests** (`unit_1.log`): 139 passed, 2 failed, both mistakes of the tests and not of the code: a reader whose answer to its own attach was not read before it was looked at, and two lines of a child process compared in an order that two threads decide.
- **The guard tests** (`guards_1.log`): 80 passed in 48.9 s (selection with every bound at its value, sizes, hidden characters, the cage, the records, the rule that a test never writes a file it then runs).
- **Receipts**: 12 components whose inputs changed were tested and earned theirs (`receipts_1.log`: `lico-calls`, `lico-chats`, `lico-cli`, `lico-core`, `lico-gui-editor`, `lico-gui-files`, `lico-gui-transcript`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-screen-tools`, `lico-ssh`); none stale, every receipt matches its inputs.
- **Gate**: `suite run --changed --receipts` (`gate_1.log`): 808 tests in 153 files, 808 passed, 11 skipped by receipt, 154.7 s of 180 s, peak 1,207.6 MiB of 1,536 MiB. The selection is wide once more, and rightly: this phase adds a function and test modules to `core.rs`, which are lines outside its bodies.

## Mistakes of this phase

- **The record of `hooks.rs` of M30-P14 was written on two measures that agreed by chance.** The lead did not ask of each record whether the tests that earned it are sure of their order. The check that found it is the one M30-P13 built (a record whose tests changed is measured again), and the publication measures every new record once more; a record that holds by chance is found by one of them sooner or later, not at once.
- **The first selection measure of this phase was run with a wrong name of the component** and printed `0 -> 0`; it was read, not believed, and run again (`selection_after_1.log`).

## Limits

- **`session.rs` is not solid**: 47 faults. A change of it still runs the tests of the 51 modules of the host that name the kernel.
- **Four faults of `core.rs` are noticed by tests that do not end** (a wait that never comes back). They are counted as noticed and counted apart; the record is earned partly by waiting.
- **The tests were written with the list of unnoticed faults at hand.** Each states a rule in the words of the component, and none names a fault; but the list decided which rules were written first, and a rule the measure makes no fault for (a text, a number, a bound off by one) is as held or unheld as before.
- **One test waits 5 s** (a reader that is full is given up after the 5 s the code waits for room); the tests of the component run side by side, so the whole takes 5.0 s of its 30 s.
- **The stop is tested in a process of its own, and one case is left to time**: the list of sessions is taken by the test right after the reply, within the 0.3 s the stop waits before it comes for it. A test process held up for longer than that there would see the stop take the list first; the test then passes all the same, and only a fault of that wait would go unnoticed in that run.
- **Other records may hold by chance too.** The measure runs each fault once. What protects against it is that every record is measured again when its tests change and at each publication that adds it; no record is measured several times on purpose.
- **The other components are as M30-P13 left them**, and three still cannot be measured in the cage.

## Personal data and security

No endpoint and no stored user data changed. The tests write under the temporary folder of the run, start only programs they wrote there or `sleep`, and send a signal only to a process they started: no test gives a session a process number that is not of a process the test started. Every source changed on purpose was built and run in the cage; none outside it.

## Steps

| Step | What | State |
|---|---|---|
| S1 | `view_stays`; the shared helpers; the tests of the views, the pages and the replay | done |
| S2 | The tests of the status, the deletion, the return and the drivers | done |
| S3 | The tests of the agent (stand-in) and of the stop (a process of its own) | done |
| S4 | The caged measure of `core.rs`: solid at the first measure, nothing to take away | done |
| S5 | The records of the kernel measured again (`hooks.rs` found and repaired); the pinned count | done |
| S6 | Versions, documents, gate, commit | done |

## Next

`session.rs` (47 faults: the queue of a connection, what a restart restores of a session, the title, the hops of a forwarded text, the states of an input, the bound of pending approvals), then `lico-creds` (10 of 102 noticed), the weakest of the other components.

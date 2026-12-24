# M30-P14 Report: The small files of the kernel are held by its own tests

- Status: done (2026-12-24, `lico 0.10.13`)
- Version: 1.0.1
- Published: 2026-12-25, pull request #55, `main` at `a7efc05c`
- Plan: [M30-P14 plan](../../../plans/202612/20261224/20261224_01_M30-P14_the_small_files_of_core_are_solid_plan.md) (1.0.0)
- Branch: `phase/M30-P14-the-small-files-of-core-are-solid`
- Verdict: pending (nothing of the window changed; the measure and the red runs are the evidence)

## What a person sees

Nothing. No word of the host and no picture of the window changed. What changed is how much of what the kernel (`lico-core`) does is held by the kernel's own tests, and so how many tests a change of the kernel runs.

## What was asked, and what was found

The owner's remark on M30-P12 was that a change of the kernel runs most of the suite though a solid contract should keep its users out. M30-P13 measured that the contract was not solid: the kernel's own tests noticed 219 of 448 small faults, and 3 of its 17 source files were solid. The owner's word on that report was to go on with the next step, which the report named: the small files of the kernel first.

Reading the faults nobody noticed gave two kinds, and the second was not expected:

- **Rules with no test in the component.** `peer_turn.rs` (the state of the exchange between agents) had no test at all in the component: 0 of 42. The recovery of a log after a restart was tested only for a log with nothing wrong.
- **Tests in the code that no input can make true or false.** Four places. No test can notice a fault there, so the answer is not a test but to take the place away:

| Where | What it was | Why no input reaches it |
|---|---|---|
| `echo.rs` | `if out.len() == ECHO_LINES { break; }` at the top of the loop | `continue` does the same: every later turn meets the same test. The loop takes twelve pieces at most instead |
| `stamps/mod.rs` | `if !self.broken` around the line `fail` says | both callers return before `fail` for a book that is broken |
| `wire.rs` | `compact.is_empty() \|\|` | the line was found not empty three lines above |
| `log.rs` (both readers) | a segment with no record is passed over | such a segment is only ever the last (the next line fills it), and its file is empty: reading it gives the same nothing |

## What was built

1. **The measure empties its scratch truly** (`src/lico_measure/solid.py`, `_empty`). What a run left is made writable first (no link is followed), then removed; what cannot be removed is an error. The scratch of every copy is also taken away when the measure ends, whichever way it ends. Before, a folder a test had locked (mode 0) stayed for the next run and after the measure.
2. **The second run of the unchanged tests is a check.** Tests that pass once and not when they are run again in the same place stop the measure with that sentence. Before, the end of that run was not looked at, and such tests would have given every fault as noticed.
3. **35 tests in `lico-core`**, each for a rule (123 tests of its own now, 88 before):

| File | Tests added | What they hold |
|---|---|---|
| `log.rs` (`log_recover_tests.rs`, new) | 13 | a cut record is set aside (appended to what was set aside before, owner-only) and the file is cut back; a whole record with a wrong number ends the log there; the segments after a missing one are set aside whole; so is everything from the first segment out of its place on, also one whose number fits; after a torn end no later segment is taken; a segment with no whole record is removed so that the next line can begin it again; a log that begins later is no damage; the newest segment goes into memory whatever its size and what is held has no hole; only this session's files go; a log in memory begins a segment after 256 lines or a megabyte; a reader opens only the segments that hold a line it was asked for; a reader gives the whole records of a segment whose last record is cut; only a log written to since its last sync has something to sync |
| `peer_turn.rs` (`peer_turn_tests.rs`, new) | 13 | a call opens a turn and the lines said in it are the reply; what is said with no call open is no reply; the same caller calling again changes its own turn and another waits (eight at most); a call id that comes later goes to the newest waiting call that has none; a cancelled call is taken out of every place that names it and no other; a failed send takes back the call it made and never one already answered; a message to the caller is marked on the reply; the turn that ends opens the next; the bounds (16 KiB said, 32 KiB reply); an input of a person ends the exchange; the marks of a call that goes on; a steering input; a dropped turn |
| `wire.rs` | 3 | the peer is the owner only when the system answered and named this user; a long line that shows nothing gives no title; an interrupted read is asked again, any other failure gives the hash of nothing |
| `hooks.rs` (`hooks_tests.rs`, new) | 2 | nothing is removed after a program stopped unless a part says so; a tool no part serves is offered to no session, and the first part that serves it decides |
| `pending_state.rs` | 2 | how a request is named in the words of a refusal; the bytes a request held are given back |
| `stamps/approx.rs` | 2 | a question for thirty lines of a long log reads two files, not every file; an empty segment does not end the estimate |

4. **`lico-core 0.0.14`**: no name and no answer changed. `wire::same_owner` is a private function: the decision of `peer_is_owner` as a function of what the system answered, since a peer of another user cannot be made in a test.
5. **A test of the host that ended in a silent timeout now and then has its cause, and says it** (`tests/test_host_core.py`, `test_slow_subscriber_cannot_stall_host`). The first gate run failed there. The records of the suite hold the same end 4 times before this phase, at the same line: 5 of 632 runs. Measured with a private host (`attentive_held_up.py`): the queue of a view was 65,536 bytes, about 80 records at 1,000 records a second, and it is the margin of both views. When the process of the test did not read for 0.1 s (0.05 s passed), the attentive view itself was dropped as slow, was told so, and then heard nothing for the 10 s of its timeout. The queue of the test is 3 MiB now: measured 1,525 records, held up for 1.4 s the view stays and for 1.8 s it is dropped, and the stalled view is still dropped well inside the 4 s the test reads. No assertion was taken away, and one was added: the attentive view that is told it was dropped fails at once with that sentence (red run `red_held_up_1.log`: the process held up for 2 s, `the attentive view itself was dropped as slow, after 1525 records`).
6. **The check of the notices names its two causes** (`src/lico_measure/notices.py`): when a crate is "not listed", the last line says that either a crate of the Linux build is new or the crates of other platforms were unpacked into the registry. See the first mistake below.

## The numbers

Caged measure of `lico-core` (`survey_core_1.log`, 7 min 38 s on 6 workers), against M30-P13 (`survey_caged_all.log`):

| File | Before: noticed of built | After | |
|---|---|---|---|
| `echo.rs` | 13 of 14 | 12 of 12 | solid |
| `pending_state.rs` | 1 of 2 | 2 of 2 | solid |
| `stamps/mod.rs` | 40 of 41 | 40 of 40 | solid |
| `stamps/approx.rs` | 12 of 14 | 14 of 14 | solid |
| `hooks.rs` | 2 of 5 | 5 of 5 | solid |
| `wire.rs` | 31 of 35 | 33 of 33 | solid |
| `log.rs` | 76 of 103 | 100 of 100 (4 by tests that did not end) | solid |
| `peer_turn.rs` | 0 of 42 | 42 of 42 | solid |
| `flags.rs`, `grants.rs`, `program.rs` | 22 of 22 | 22 of 22 | solid (as before) |
| `core.rs` | 11 of 91 | 11 of 91 | not solid |
| `session.rs` | 11 of 79 | 11 of 79 | not solid |
| **`lico-core`** | **219 of 448 (48.9 %), 3 of 17 files** | **292 of 440 (66.4 %), 11 of 17 files** | |

- All eight files were solid in the first caged measure after the tests were written; no test was changed after a measure.
- **Records**: 71 (63 before), pinned in `tests/test_selection_solid.py`; none stale (`solid list`: `71 record(s), 0 to measure again`).
- **What a change inside each file selects of the 212 files of the suite** (`selection_after_1.log`): the eight files 1,269 before (151 to 170 each), 32 now (4 each); the eleven solid files of `lico-core` 1,743 before, 44 now.
- **The rule at work in this phase's own commit** (`select_1.log`): the changes of `echo.rs`, `hooks.rs`, `peer_turn.rs`, `pending_state.rs` and `stamps/mod.rs` are inside bodies or add a test module, and each selects the component's own tests only. `log.rs` (a number left its bodies) and `wire.rs` (a function was added) ask the users, as the rule says, so this commit runs the wide gate once more.
- Over all components, with the other 49 as M30-P13 measured them: 6,221 of 8,782 faults noticed (70.8 %; 6,148 of 8,790 before), 71 of 302 source files solid.

## Verification

- **Red runs of the emptying** (`red_empty.sh`, `red_empty_1.log`): with the emptying as it was (errors passed over) and with nothing taken away at the end, the cage test of the measure fails; 2 of 2.
- **The guard tests** (`guards_1.log`): 97 passed in 47.7 s (selection with every bound at its value, sizes, versions, hidden characters, the cage, the records).
- **The component's tests**: 112 unit tests and 11 of the contract pass (`cargo test -p lico-core`), and pass in every copy of the caged measure, twice.
- **Receipts**: 12 components whose inputs changed were tested and earned theirs (`receipts_1.log`: `lico-calls`, `lico-chats`, `lico-cli`, `lico-core`, `lico-gui-editor`, `lico-gui-files`, `lico-gui-transcript`, `lico-host-fs`, `lico-host-guard`, `lico-screen`, `lico-screen-tools`, `lico-ssh`); none stale, every receipt matches its inputs.
- **Gate**: `suite run --changed --receipts`, twice. First run (`gate_1.log`): 907 tests in 176 files, **905 passed and 2 failed**, 188.3 s, peak 1,169.4 MiB of 1,536 MiB. Neither failure came from the change, and each had a cause, found and repaired (below). Second run after the repairs (`gate_2.log`): the 7 files whose inputs had changed, 34 tests, 34 passed, 10.5 s, peak 388.6 MiB; the other files stand by the receipt of their pass in the first run.

## Mistakes of this phase

- **The lead ran `cargo metadata` without a platform filter, for the third time** (M27-P01, M28, now), to see that the lock file was right after the version lines. It unpacked 110 crates of other platforms into the private registry, and the test of the notices read each as a crate of this build that the notices do not list: the second failure of the first gate run. The 110 folders unpacked at that minute and named by the check were removed (`unpacked_other_platforms.py`, `unpacked_2.log`: 110 named, 110 removed, 0 problems after); the packed crates stay. The lesson was a line inside two notes of other phases; it is a note of its own now, and the check says the cause.
- **The first gate run was red, and the owner was told the gate was running, not yet that it had failed**, until the causes were known (one turn later).
- **The red run left locked folders in the temporary folder of the tests.** The two breaks make the measure leave a folder of mode 0, which is what they are for; the folders then stayed in the old runs of pytest, which could not remove them and said so in the next run. They were removed by hand (made writable first). The breaks of a red run of this kind need their own cleaning.
- **One number in the milestone note was wrong when first written** (the solid files outside `lico-core`: 60, not 63) and was corrected before the commit.

## Limits

- **The margin of the repaired host test is 1.5 s, not endless.** A process held up for longer than that between two reads fails the test, now with the sentence that says so. Before it was under 0.1 s.
- **`core.rs` and `session.rs` are not solid**: 148 faults, all that is left in `lico-core`. A change of either still runs the tests of the 51 modules of the host that name the kernel.
- **The tests were written with the list of unnoticed faults at hand.** Each states a rule in the words of the component, and none names a fault; but the list decided which rules were written first, and a rule the measure makes no fault for (a text, a number, a bound off by one) is as held or unheld as before.
- **Four faults of `log.rs` are noticed by tests that do not end** (a `break` turned into `continue` in a loop that reads a file). They are counted as noticed and counted apart; the record of `log.rs` is earned partly by waiting.
- **`same_owner` is the decision, not the question.** The call that asks the system who the peer is runs in one test with a peer of the same user; a peer of another user is not made.
- **One test reads a private field** (`dirty`: something waits for a sync), since nothing outside the log can see whether a sync was needed.
- **The other components are as M30-P13 left them**, and three still cannot be measured in the cage.

## Personal data and security

No endpoint and no stored user data changed. The tests write under the temporary folder of the run. Every source changed on purpose was built and run in the cage; none outside it.

## Steps

| Step | What | State |
|---|---|---|
| S1 | The measure: `_empty`, the end of the measure, the second run; tests and red runs | done |
| S2 | The four places no input reaches, and `same_owner` | done |
| S3 | The tests of the six small files | done |
| S4 | The tests of `peer_turn` | done |
| S5 | The tests of `log` | done |
| S6 | The caged measure of `lico-core`, the records, the pinned count | done |
| S7 | Versions, documents, gate (two runs, two repairs), commit | done |

## Next

`core.rs` (80 faults) and `session.rs` (68): the tests that hold them are in the host (`src/host/hostd`), from before the move of M28-P07. The next phase reads which of those tests need only the kernel and the two ports and moves or rewrites them in the component, within the budget of tests of a turn; then `lico-creds` (10 of 102).

# M30 Handoff: A change checked in seconds (state after M30-P21, and the strategy)

- Status: handoff (2026-12-25, after `lico 0.10.20`)
- Version: 1.0.0
- Written for: whoever takes up this work next, an agent or the owner
- Covers: M30-P13 to M30-P21, and the phases that follow

## Why this document

The work on how long a change takes to check has run over nine phases in three days. This is where it stands, why each step was taken, what the next steps are and in which order, and what the whole approach rests on. Every number is from a log; the report of the phase that measured it is named.

## The goal, in the owner's words

Two remarks of the owner set the direction.

1. Before M30-P13, on the gate: when the kernel is changed and its contract is solid, most of the suite still runs, and that is the problem.
2. 2026-12-25: a phase does not change much, so a change should be done in about ten seconds with its build, not in about three minutes.

And one rule on the way there (2026-12-25): nothing is measured twice at a publication, and no test waits out a constant.

The measure of success is therefore one number: the seconds from an edit to the end of the gate, for a small change inside a file of a component. It is measured with a real change on the committed tree, every step timed (the trial scripts named below). No ratchet, limit or guard may be raised or passed to get there, and no test weakened.

## The strategy, in one paragraph

A change is slow because the tree cannot tell what the change can break, so it runs everything that depends on the changed file. The strategy is to make the tree able to tell, with proof, and then to stop paying for the proof more than once. First: prove, file by file, that the tests of a component notice every small fault of a source of that component; a change inside such a file can then be answered by the component's own tests alone. Second: make the proof itself cheap to keep true, because a proof that costs minutes after every edit has only moved the wait. Third: measure the whole path of one real change after each step, find the largest line of the table, and remove that line next. Each phase is one line of the table.

## The strategy, step by step

### 1. A file held by its own tests (M30-P13 to M30-P16, M30-P18)

- **The idea.** A source file of a component is called solid when every small fault put into it (one at a time, in a copy of the tree) makes a test of its own component fail. The faults are swaps: a comparison, `&&` and `||`, `true` and `false`, `+` and `-`, an `if !`, `is_some`/`is_none` and the like, a bare `return;`, `continue;`/`break;`. "Solid" means solid against these, no more.
- **The proof.** A record in `tests/solid.toml`: the hash of the file and of the test code of its component at the moment every fault was noticed. A guard refuses a commit that holds a record of another content.
- **What it buys.** For a change inside a solid file the selection (`suite select --changed`) runs the tests of the component and leaves out the tests of everything that uses it, as long as the record is of the file as it is, only bodies of functions changed, no text or number in them changed (no fault tries those), and no test line of the component was taken away.
- **The safety.** A fault in a check is what lets a test do what the check was there to stop. So every faulty source is built and run in a cage (`src/lico_measure/cage.py`): it writes only into its own build and scratch folders, a signal reaches only what was started inside, the home and the temporary folder are empty folders, each test program has a limit of memory and of time.
- **Where it stands.** 77 records. The kernel (`lico-core`): 13 of 17 files, 440 of 440 faults noticed (the other four have no fault to try). `lico-creds`: 86 of 86.

### 2. The proof is paid once (M30-P17)

The owner asked why a phase took thirty minutes. The answer was the routine, not the work: the publication measured every record again, and tests waited out constants. Since then the publication only asks that no record is stale (`solid list` says `0 to measure again`), and a faulty source runs the tests inside the library first and the rest only when those noticed nothing.

### 3. One real change, every step timed (M30-P19)

The owner then set the ten seconds. From here on each phase begins and ends with the same trial: one line changed inside a body of a held file, on the committed tree, then every step the routine asks before a commit, each one timed: the component's own tests, the program built, the selection asked, the record measured again, the receipts recorded, the gate. The change is put back at the end.

A small held file (`lico-creds`) came out at 16 s. The largest file of the kernel, `core.rs`, at more than four minutes. That file became the case to solve, because it is the worst one.

### 4. Remove the largest line, then measure again (M30-P20, M30-P21)

| Phase | What the table showed | What was done | Result |
|---|---|---|---|
| M30-P20 | The measure of `core.rs` was 198 s and did not say why | The measure prints the seconds of each part and of each fault. It showed: four faults held the tests for sixty seconds each, and two tests of the stop waited out the times of the host under every fault | Measure 198 s to 106 s; the kernel's own tests 2.7 s to 0.4 s |
| M30-P21 | The measure was still 106 s: a fault costs two seconds of one core, and more workers do not help because the machine is full | What a measure found of each fault is kept, and a fault runs again only when its own function changed | Measure 106 s to 6.9 s; a test added to the kernel 418 s to 7.4 s |

M30-P20 also found that the trial of M30-P19 had recorded one receipt of twelve. The trial since records all of them, which is why the totals of M30-P19 and later are not the same trial.

## Where a change stands now

One line inside a body of `core.rs`, from the edit to the end of the gate (M30-P21, `trial_1.log`):

| Step | Seconds |
|---|---|
| The kernel's own tests | 1.1 |
| The program built again | 9.2 |
| The selection asked | 4.6 |
| The record measured again (1 fault run, 99 taken from the last measure) | 6.9 |
| The receipts of the twelve components the change makes stale, one after another (two thirds of the whole) | 105.0 |
| The gate (its build 4.6 s, its tests 6.4 s, the rest not yet taken apart) | 28.7 |
| **From the change to the end of the gate** | **155.5** |

The same change at the start of this work ran most of the suite: a wide run is about 157 s of tests alone (843 tests, the first gate of M30-P20), on top of the build. So the path is not yet shorter than a whole run for the worst file; what changed is what it is made of. The tests and the measure of the changed component are now 8 s. The rest is bookkeeping that still treats the change as if it could break its users.

For a small held file the path was 16 s in M30-P19 and has not been timed since.

## What comes next, in the order of what each saves

### Next: the receipts (105 s) - proposed M30-P22

A receipt (`components/NAME/RECEIPT.json`) says that the tests of a component passed with these inputs: its files, the hashes of the components it depends on, the lock, the toolchain. A change of the kernel changes the hash of the kernel, so the receipts of the eleven components that depend on it, directly or not, are stale, and the routine records each again by running its tests.

What the receipts themselves say of their last runs (not yet timed inside a trial, so a reading, not a result): the tests of the twelve take about 24 s together (`lico-screen` 10 s, `lico-ssh` 7 s), their builds about 31 s when warm, and the rest of the 105 s is twelve separate starts of the tool, each of which reads and hashes the tree again.

Two ways, not exclusive:

- **A. Record them together.** One start of the tool for all stale components, one build for all of them, the test programs run side by side within the budgets. Nothing of what a receipt says changes. Expected, from the reading above: 105 s to somewhere near 30 s. This is the next phase as planned.
- **B. A change that the component's own tests hold leaves the receipts of its users.** This is the owner's first remark applied to the receipts as it was applied to the suite: when the change is inside a solid file and keeps its promise, the users are not asked. It would bring the 105 s to the one receipt of the changed component (about 5 s). But it changes what a receipt states: today a receipt means "these tests ran on exactly these inputs". With B it would mean "these tests ran on these inputs, or on inputs that differ only by a held change". That is a decision about the meaning of a proof, so it goes to the owner as a card before anything is built, with A already measured beside it.

The first step of the phase is to time where the 105 s goes inside the trial (starts, builds, test runs), because the reading above is from the receipts and not from a measurement.

### Then: the gate (28.7 s) and the build (9.2 s)

The program is built once by hand and once more by the gate (4.6 s when nothing changed since); the gate's own tests for this change are 6.4 s; where the other 18 s go is not known yet. To be taken apart with times, as the measure was in M30-P20, before anything is changed. The build of the program after a change of the kernel (9.2 s) is mostly the link of one large executable; whether a held change of the kernel needs the program built before the commit at all is a question of the same kind as B.

### Then: what was left open on the way

- Five faults of the kernel hold the tests for the whole patience of sixty seconds (four in `log.rs`, one in `session.rs`), and two wait a constant of twenty seconds inside `start_session`. With the kept results they cost only when their own function changes.
- One test of the kernel failed once in 320 runs under 64 copies at once (`a_line_that_could_not_be_written_to_the_agent_is_not_submitted`). The cause is not found. A reading, not shown: another thread's start of a process keeps the reading end of the pipe open for a moment, so the write succeeds; if so the test belongs in a process of its own.
- The other components with many faults unnoticed: `lico-chats` (150 of 375 noticed), `lico-screen-tools` (71 of 165), `lico-cli` (193 of 399). Each needs tests written, which is slower work than the tooling above, and each makes one more component whose changes are cheap.
- The owner's inspection of M30 (G3) is still open.

## What the approach rests on, said plainly

Each of these is a place where the tree trusts something it does not check every time. They are the price of the speed, and whoever continues should know them.

1. **Solid is solid against the swaps only.** A fault of another kind (a wrong text, a wrong number, a missing call) is not tried. The selection therefore widens again when a text or a number inside a body changes.
2. **A record of a file says nothing of the other files of its component.** It stands when another file of the component changes.
3. **Tests may be added without a new proof of the old ones.** The check is that no line of the tests was taken away or changed, counted as lines.
4. **Since M30-P21: a fault taken from the last measure is not asked whether the other functions of the file still lead the tests to it.** This is the second point one step further in, inside the file. For the change of the trial the short measure and the whole measure of the same tree gave the same answer; that is one change, not a proof.
5. **The kept results are private files of one working tree** (`private/build/solid/kept/`). A new clone pays the whole measure once (437 s for the kernel).

What holds all five is one command: `python -m lico_measure.solid verify` runs every fault of every record again and takes nothing from the last measure. It is not run at a publication, by the owner's word that nothing is measured twice. It is the thing to run when a doubt arises, and a reasonable thing to run once before a release that matters.

## The method, for whoever continues

- **Measure before changing.** Each phase began with a table of where the seconds go. Twice the table contradicted what had been written before (M30-P17 said no test of the kernel waits out a constant; the trial of M30-P19 recorded one receipt of twelve). Both are written down as mistakes in the reports.
- **One trial, repeated.** The same change, the same steps, on the committed tree, with nothing tracked touched while it runs. The columns of two phases are compared only when they are the same trial.
- **The largest line first.** No step was made faster that was not the largest line of the table at the time.
- **Do not do the work again, rather than do it faster.** Twice a faster arrangement of the same work was tried first (more workers; the build without debug lines) and gave nothing. What worked each time was not repeating work whose answer was already known, with the condition under which it is known written into the tool and its tests.
- **Every condition is tested by taking it out.** In M30-P21 each condition of the reuse was removed from the tool in turn to see the tool tests fail. One did not fail, and a test was added.
- **Say what was not reached.** Every report has its Limits and its Open section, and the next phase starts from them.

## Where things are

| What | Where |
|---|---|
| The measure, its kept results, the cage | `src/lico_measure/solid.py`, `solid_kept.py`, `cage.py` |
| Their tests | `tests/test_selection_solid.py`, `tests/test_cage.py`; the records are looked over in `tests/test_tab_press_rule.py` |
| The records | `tests/solid.toml` (written by the tool, never by hand) |
| The receipts | `components/*/RECEIPT.json`, `tools/xtask/src/components.rs`, `tools/xtask/src/runner.rs` |
| The guide of the commands | `tests/README.md`, the row of `lico_measure.solid` |
| The reports, newest first | `doc/reports/202612/20261225/`: `_14_` M30-P21, `_12_` M30-P20, `_10_` M30-P19, `_08_` M30-P18, `_06_` M30-P17 |
| The trial scripts and every log | `private/scratch/202612/20261225/00014_m30_p21_what_was_measured_is_not_measured_again/` (not tracked): `trial_change_4.sh N core`, `trial_added_test.sh N`, `survey.sh`, `finish.sh` |
| The routine of a publication | `private/scratch/202612/20261225/00015_publication_m30_p21/` (not tracked): `check.sh`, then `push.sh` |

Commands that are needed most:

```
python -m lico_measure.solid list                     # the records, and how many are to measure again
python -m lico_measure.solid again --times            # measure again what is stale (takes from the last measure)
python -m lico_measure.solid measure PATH --whole     # every fault of a file, nothing taken
python -m lico_measure.solid verify                   # every fault of every record
python -m lico_measure.suite select --changed         # what a change needs
cargo xtask stale                                     # the components whose receipt no longer matches
```

## State at the handoff

- The branch of M30-P21 holds `lico 0.10.20` and is published together with this document; the pull request is named in the report of M30-P21 by the first commit of the next phase, as every phase does.
- 77 records, none stale. Every receipt matches its inputs.
- Nothing is half done: the next phase (the receipts) is not begun. Its first step is the timing named above; its plan is not written yet.

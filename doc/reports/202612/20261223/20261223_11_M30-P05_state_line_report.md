# M30-P05 Report: The window writes its state line when it says something new

- Status: done
- Version: 1.0.0
- Plan: [20261223_10_M30-P05_state_line_plan.md](../../../plans/202612/20261223/20261223_10_M30-P05_state_line_plan.md) (1.0.1)
- Milestone: [M30](../../../milestones/202612/20261223/20261223_01_M30_a_conversation_lives_where_the_work_was_done_milestone.md)
- Branch: `phase/M30-P05-state-line`
- Base: `main` (`af956e8`, `lico 0.10.3`)
- Program version: `0.10.4`
- Approved: the owner's word of 2026-12-23 (go on as recommended, improve what was not done and the limits, and stop the lines of `lico gui` that say nothing new)

## What the owner saw, and what it was

His words: when `lico gui` leaves log lines, they keep coming though they do not differ from the one before, and that confuses.

The window of a person was started in a private folder, with a host of its own and one quiet conversation in front, and its output was read for 30 seconds (`probe_idle_lines.py`, `probe_idle_1.log`):

| | Lines in 30 quiet seconds | Different lines | The line that repeats |
|---|---|---|---|
| Before (`0.10.3`) | 32 | 4 | `{"ev":"state","why":"loaded",...}`, 29 times, once a second |
| Now (`0.10.4`, `probe_idle_2.log`) | 4 | 4 | none |

The cause: the window asks the host for its state once a second, and it wrote one line of its own state after every answer. The line was made for the measurements and the tests, which ask for it; in the window of a person it said the same thing for as long as nothing changed.

## What changed

| Step | What | Where |
|---|---|---|
| S2 | The window keeps the state line it wrote last. The line after an answer of the host is written when it differs from it. A line that answers a command on the input (`status`, `load`, `hoststatus`) or tells of an event (shown, hidden, a stream begun again) is written whatever it says | `src/host/gui/src/gui/state_line.rs` (new, 62 lines; the window's main module went from 797 to 787 lines) |
| S2 | The window's own model says how many state lines it formed and how many it wrote (`state_line`), so a test waits on a number and not on a clock | `src/host/gui/src/gui/ui.rs` |
| S4 | The guide says what the terminal shows; its title no longer carries a version (it said `0.9.26`) | `doc/manual_end_to_end.md` |

Nothing of the host changed, and the line itself is the same line.

## Verification

Every log named here is in the scratch folder of the phase (`private/scratch/202612/20261223/00012_window_repeated_lines/`).

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| Six red runs of the rule (`red_runs.py`, `red_runs.out`): the same line written again; an asked line held back; the line of an event held back; an asking never used up; another answer using the asking up; a written line not counted | the 2 unit tests, six times | **all six failed as they must**; the source was put back | |
| Two red runs of the wiring (`red_window.sh`, `red_window.out`): the window writes every line; a `load` command does not ask | the window test, twice | **both failed as they must** (lines where none may be; no line after `load` within 20 s) | |
| `cargo test -p lico-gui --lib state_line` (`unit_1.log`) | 2 unit tests | passed | |
| The window test (`files_2.log`): three more answers of the host with nothing new write no line; `load` gets its line; a change is told once and not again | `tests/test_view_lifecycle.py`, 2 tests | 2 passed | 15.0 s, 189.0 MiB |
| The receipts (`receipts_1.log`) | `cargo xtask stale`, `verify`, `cargo check --workspace --all-targets` | none stale, every receipt matches, no warning | |
| The gate of the changed files, `python -m lico_measure.suite run --changed --receipts` (`gate_1.log`, run `20261223-094159`) | 169 tests in 32 files on 5 workers, none skipped by receipt, and `cargo xtask verify` | **169 passed, 0 failed** | 41.1 s and the build of 72.1 s; highest 1,093.3 MiB of 1,536 |

## Mistakes of this phase, said as they are

- The first measure "after" still showed 32 lines: the measuring script started the program the last gate had built, not the one just compiled. The version line the script prints first showed it (the same build number as before). The second measure names the build it started (`build 60a6d2ed217fa235`).
- While looking for the right build, a gate run was started by mistake with its output thrown away. It was stopped at once (only its own group of processes), and it wrote nothing into the tree.
- The plan is in the same commit as the code: the hook that guards a commit refuses one while other changes of `src/` or `tests/` are in the tree, and the code was written before the plan was committed.

## Limits

- The line is still a line of JSON for programs. A person who starts `lico gui` from a terminal sees a few of them at the start and one whenever the window's state changes (another conversation in front, lines arriving in the one in front).
- The host's own log was looked at and not changed: each of its lines tells of something that happened (a page of the browser, a refused call of a tool). In the last 400 lines of the owner's log the most frequent one, `tool refused 401 reason=malformed`, stands 20 times; each is one refused call. Whether those calls should come at all is another question, not looked into here.
- What the owner meant by "log" was read as the lines on the terminal, because that is where a line was found that repeats without a change. If he meant another place, this phase did not reach it.

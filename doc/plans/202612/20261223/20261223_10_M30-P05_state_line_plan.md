# M30-P05 Plan: The window writes its state line when it says something new

- Status: done (2026-12-23, `0.10.4`; [report](../../../reports/202612/20261223/20261223_11_M30-P05_state_line_report.md))
- Version: 1.0.1
- Branch: `phase/M30-P05-state-line`
- Base: `main` (`af956e8`, `lico 0.10.3`)
- Target release: `0.10.4`
- Approved: the owner's word of 2026-12-23, after the close of M30: go on as recommended (the card OD-241 = A), improve what was not done and the limits, and improve this: when `lico gui` leaves log lines, they keep coming though they say nothing different from the one before, which confuses

## Problem

The owner's words name a thing a person sees: lines that repeat. What was found by starting the window of a person (`lico gui`) in a private folder with a host of its own and one quiet conversation, and reading its output for 30 seconds (`probe_idle_1.log` in the scratch folder):

- 32 lines in 30 seconds, 4 different ones. 29 of them are one line: `{"ev":"state","why":"loaded","session":"...","view_resident":true,"line_buffer_lines":0,"cursor":-1,"subscribed":true,...}`, written once a second.
- The cause: the window asks the host for its state once a second (the list of conversations, their activity), and after every answer it writes one line of its OWN state on its output. That line was made for the measurements and the tests, which ask for it. In the window of a person nobody asks, and the line says the same thing for as long as nothing changes.

Nothing else of the window repeats: its other lines are an answer to a command on its input, or an error said once.

## What is built

1. **The line is written when it says something new.** The window keeps the state line it wrote last. The line after an answer of the host is written when it differs from that one, and not otherwise.
2. **What was asked for still comes.** A line that answers a command on the window's input (`status`, `load`, `hoststatus`), and a line that tells of an event (a conversation shown, hidden, its stream begun again), is written whatever it says. The measurements that send `load` and wait for the line (`src/lico_measure/experiments.py`) get it as before.
3. **The window can say how many it held back**: its own model (`ui`) gets `state_line` with the number of lines formed and the number written. A test waits on these numbers, not on a clock.
4. **The guide**: what the terminal shows; the title of the guide no longer carries a version that nobody raises (it said `0.9.26`).

The window's main module is at 787 lines after the change (797 before: the line and its rule move to a module of their own, `gui/state_line.rs`).

## Personal data and security

Nothing new is written or read. Fewer lines reach the terminal; the line itself is unchanged (the id of the conversation in front and counters, no word of a conversation).

## Out of scope

- The host's own log (`host.log`): it writes a line for an event (a page of the browser, a refused call of a tool), not on a clock. Looked at on 2026-12-23: no line of it repeats without something having happened.
- What a person reads in the conversation itself.

## Checked by

| Criterion | Checked by |
|---|---|
| The same line after an answer of the host is written once; a different one is written; the old one after another one is written | `src/host/gui/src/gui/state_line_tests.rs` |
| An asked line and the line of an event are written whatever they say; one asking is one line; an answer of another kind does not use the asking up | the same tests |
| The real window: three more answers of the host with nothing new write no line; `load` gets its line; a change is told once | `tests/test_view_lifecycle.py` |
| Red runs: each rule taken away fails its test | kept in the scratch folder |
| The window of a person before and after, 30 quiet seconds | `probe_idle_1.log`, `probe_idle_2.log` |
| The limits of the suite hold | `suite run --changed --receipts` |

## Manual inspection

What the owner can look at: start `lico gui` from a terminal and leave it. The terminal gets a few lines at the start and then none while nothing changes.

## Progress

- [x] S1 the measure of the window of a person before the change
- [x] S2 `gui/state_line.rs`, 2 unit tests, 1 window test, 8 red runs
- [x] S3 the same measure after the change
- [x] S4 the guide, the changelog, the milestone note, `PLAN.md`, version `0.10.4`, gate, report

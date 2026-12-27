# M33-P18 Report: A Quiet Window

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #118, main at 2411472d
- Version: 1.0.1
- Plan: [M33-P18 plan](../../../plans/202612/20261227/20261227_21_M33-P18_a_quiet_window_plan.md) (1.0.0)
- Branch: `phase/M33-P18-a-quiet-window`
- Release: `lico 0.10.93`

## What there is now

- **`lico` and `lico gui` do the same at a terminal:** one line, a window of its own, and the terminal is free.
- **`lico gui --verbose`** (also `-v`, also `lico --verbose`) stays in the terminal and shows the window's own lines, as `lico gui` did.
- **Every text says who wrote it.** The record had a mark before the texts of other sessions and of the host, and before a text of the person only right after one of those. Now it stands before every text of the person, so no reader has to guess.

## Limits

- A conversation written before this version keeps its marks as they were.
- The first text of a session that an agent opened has no mark, for nothing stands before it.

## Checks

- The whole suite with the release build: 1149 tests in 216 files passed, 151.2 s, peak 2.5 GiB of all workers together. Two tests went over their time of 15 s (17.1 s and 15.6 s) while another build ran on the computer; alone they took 11.2 s and 12.0 s.
- The run before it had two failures and one component over its time. Three tests were corrected, none was weakened:
  - The new test of `lico gui` asked for the process of a window that had just closed; it passes over such a window now.
  - The stand-in for `codex` in the terminal tests began `sleep`; the shell `dash` loses a Ctrl+C that arrives at the moment it starts a program, so 8 of 200 runs stood 30 s. It reads a line instead: 0 of 200.
  - A test of a terminal tab waited 10 s for a text once. It did not happen again in 192 tries and the cause is not known; on a miss the test says now what the screen shows.
- 77 of 77 records of the design rules hold, every component receipt matches.

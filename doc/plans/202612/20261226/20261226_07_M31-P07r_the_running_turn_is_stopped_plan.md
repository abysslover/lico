# M31-P07r Plan: The Running Turn Is Stopped, and Background Tasks Are Counted

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07r-the-running-turn-is-stopped`
- Approved: the owner's words of 2026-12-26: the strip shall read `idle | BG: xx | ...`, and a turn could be cut and a word put in before he came to Lico
- Updated: 2026-12-26

## Why

- A session that is idle can still have tasks in the background; the strip did not say so.
- A text that is sent while the agent works reaches it, but there was no way to end the turn that runs. Closing the session was the only one.

## What the program does (measured)

The installed Claude program, 2.1.358, in an empty home, with a stand-in on the loopback address for its model:

| Case | What it did |
|---|---|
| `interrupt` in a turn | answers at once; the result has `terminal_reason` `aborted_streaming`, and says "error" though nothing failed |
| the same with a message that waits | the message is the next turn at once |
| the same while it waits for a permission | `control_cancel_request`, then a result with `aborted_tools` |
| the same with a background task | the task runs on to its end |
| `interrupt` when no turn runs | an answer, and nothing else |
| a background task ends | a turn begins by itself, with `init` |

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `session.interrupt`: Claude `interrupt`, Codex `turn/interrupt`, agy `session/cancel`, the local model's own flag | `tests/test_activity.py`, `tests/test_codex_adapter.py`, `tests/test_agy_session.py`, `components/agy/src/tests.rs`, `components/local/tests/contract.rs` |
| S02 | A stopped Claude turn reads `[turn stopped]`; a permission it waited for is gone | `tests/test_activity.py` |
| S03 | A Claude session is at work from `init` on, also when no text of the person began the turn | the same |
| S04 | The status has `background`; the strip and the header say `BG: n` | the same, `statusline_tests.rs` |
| S05 | The window: `Stop (Esc)` beside the working line, and Esc on an empty box | the same, `turn_stop_tests.rs` |
| S06 | The versions of seven components, `lico 0.10.55` | the gate of what changed |

## Not done

`BG` is shown for Claude only: Codex and agy do not say how many tasks they have in the background. There is no button to end a background task.

## Personal data & security

Nothing new is stored or sent. A stop allows nothing: an open permission is answered `cancelled` (agy) or taken back by the program (Claude).

## Manual inspection

Ask for something long. Press `Stop (Esc)` beside "working", or Esc with an empty box: the conversation says `[turn stopped]` and stays open. Write a text and send it while the agent works, then stop: the text is answered at once.

# M31-P07q Plan: What Was Written Is Shown Whole

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07q-what-was-written-is-shown-whole`
- Approved: the owner's report of 2026-12-26: a long text he writes loses a part in the conversation, and opening the block does not bring it back
- Updated: 2026-12-26

## Why

Four bounds cut a text, and none of them could be undone in the window:

| Where | Bound before |
|---|---|
| The window, each line of a conversation | 200 characters |
| The host, a person's input as it is recorded | 12 lines or 2 KiB |
| The host, a line of what the agent says | 4 KiB |
| A conversation that is brought back, each saying | 16 lines, with no word about the rest |

Of the last 25 typed inputs on this machine five were over the second bound.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The window keeps and draws the whole line; one of more than four rows is drawn row by row, so that the screen can begin and end within it | `long_line_tests.rs`, `scroll_oracle.rs`, `tests/test_scroll_after_return_window.py` |
| S02 | The host records all that a person typed | `components/core/src/echo.rs`, `tests/test_input_echo.py`, `tests/test_host_control.py` |
| S03 | The host records a paragraph of an agent up to 64 KiB | the same window test, the tests of `lico-agy` |
| S04 | A conversation that is brought back has whole sayings | the tests of `seed.rs` |
| S05 | `lico-core 0.0.20`, `lico-chats 0.0.13`, `lico-agy 0.0.5`, `lico 0.10.54` | the gate of what changed |

## Not done

What another session or the host sends is still recorded with its first twelve lines or 2 KiB and the count of the rest. A page above in a conversation of agy still has 16 lines for a saying; its last line now says how many are not there.

## Personal data & security

More of what a person types is in the log of the session, in the owner's folder, which a purge removes as before. Nothing new leaves the machine.

## Manual inspection

Write a paragraph of some thousand characters and send it. All of it is in the conversation; the wheel goes through it row by row, and a copy of it is the text as it was written.

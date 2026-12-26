# M31-P07n Plan: The Conversation Fills Its Screen

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07n-the-conversation-fills-its-screen`
- Approved: the owner's words and picture of 2026-12-25: a conversation he goes to is empty but for the line that it works; the last sayings should fill the window, the box to write in should stand at the bottom always, and a scroll bar should say where he is. And, after his first use of a decision card: the recommendation did not show, it should have another colour, and the dot had to be hit exactly
- Updated: 2026-12-26

## Why

The window opened a session with its last 40 lines and stopped reading after one page that showed nothing. The chat does not show the lines of the tools, and a program at work writes hundreds of them between two sayings. Over eight conversations of the day, the last 45 sayings took up to 2,167 lines.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A screen with room is filled: pages are read until it is full, nothing is above, or 4,000 lines are held | `scroll_rows_tests.rs`, `tests/test_agy_scroll_rows_window.py` |
| S02 | The box stands at the bottom, whatever was said and wherever the person looks; a message sent while looking up brings the end back | `chatbar_tests.rs`, the same window test |
| S03 | A scroll bar at the right edge, to press and to drag, that counts what was not read yet | the same, and the pixel comparison of `scroll_oracle.rs` |
| S04 | A decision with options is refused unless it says what speaks for or against each and which one the asker would take | `components/board/src/tools_decision/tests.rs` |
| S05 | The recommended option has its own ground and a green mark; every line of an option chooses it | `question_tests.rs`, `tests/test_dashboard_window.py` |
| S06 | `lico-board 0.0.2`, `lico 0.10.51` | the gate of what changed |

## Not done

A program that writes more than 4,000 lines of tools with no word between them still opens with less than a full screen; the wheel reads on.

## Personal data & security

Nothing new is stored. The measurement read the owner's live conversations through the host, counted lines and kept no text.

## Manual inspection

Go to a session that has worked for long: its last sayings fill the window. Turn the wheel up and type: the box is where it was.

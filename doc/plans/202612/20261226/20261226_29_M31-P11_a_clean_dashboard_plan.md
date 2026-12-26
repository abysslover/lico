# M31-P11 Plan: A Clean Dashboard

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P11-clean-dashboard`
- Approved: the owner's words of 2026-12-26, with a picture of the screen: as little text as can be, and a really clean look
- Updated: 2026-12-26

## Why

The screen said the counts twice (a line of words and the tabs), had a heading over four columns, a state in words, the whole path of the folder, instructions on how to answer, two lines about keys, and an input line far from the card. A card opened between the others, with every option of an answered card. In the light look the round choices were black.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The list: the tabs that hold something, a cross to close, a line for each card with its dot, title, answer, asker and age. An empty list says one sentence | `dashboard_ui_tests.rs`, `board_ui_tests.rs` |
| S02 | A press on a card shows that card alone, on the same page as a question that comes up by itself. `< Back` and Esc go back to the list | `dashboard_host_tests.rs`, `question_tests.rs` |
| S03 | The note is typed in its own box on the card. An answered card shows its answer alone | `tests/test_dashboard_window.py` |
| S04 | The host's list carries the words of the answer | `tabs_tests.rs`, `list_tests.rs` |

## Personal data & security

A row of the list has one more field, the words of the person's own answer (at most 160 characters), which `decision.get` gave to the same caller before. No new operation, no new file.

## Not in this phase

What a card holds and how it is told to the agent stay as they are.

# M33-P03 Plan: What A Conversation Waits For, Over The Input

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P03-waiting-over-the-input`
- Approved: the owner's message of 2026-12-26: some conversations of Claude do not say over the input whether they work or wait
- Updated: 2026-12-26

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The line is there also when the turn has ended and only a background task runs, with the time in minutes | `tasks_tests.rs`, `tests/test_activity.py` |
| S02 | The window is drawn again when the waiting begins, ends or is a minute older, not every second | `tasks_tests.rs` |
| S03 | The line of a goal that stands still, and the one of the helpers of agy, stay | `tasks_tests.rs`, `goal_tests.rs`, `helpers_tests.rs` |

## Personal data & security

The line says a number and a time, nothing of the command itself. Nothing new is read or sent.

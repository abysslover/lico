# M33-P02 Plan: Names In A Decision Card

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P02-names-in-a-card`
- Approved: the owner's message of 2026-12-26, handed on by the session that asked: with the pointer on the name of a picture in a decision card the picture is to be seen; the decision waits for it
- Updated: 2026-12-26

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The names in the words of a card are looked up on the rows as they were drawn, also over the end of a row | `cardlink_tests.rs` |
| S02 | The picture beside the name, over the question and in the Dashboard; the menu of a name by a click | `cardlink_tests.rs`, `tests/test_image_peek_window.py` |
| S03 | In the box of a choice the left button chooses and the right one opens the menu | `cardlink_tests.rs` |
| S04 | A part of a long background does not end in the middle of a path | `question_tests.rs` |

## Personal data & security

What an agent writes in a card is data: a name is looked at only when the pointer is on it, a picture is read by the same reader as in a conversation, and nothing is opened without a press and a choice in the menu.

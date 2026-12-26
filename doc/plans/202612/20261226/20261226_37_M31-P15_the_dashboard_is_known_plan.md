# M31-P15 Plan: The Dashboard Is Known

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P15-the-dashboard-is-known`
- Approved: the owner's request of 2026-12-26
- Updated: 2026-12-26

## Why

Sessions did not know that there is a Dashboard. They asked for a decision in the text of the conversation and stopped there. The owner found the question hours later and had to write each time that it belongs on the Dashboard.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Claude, Codex and agy are told at their start what the Dashboard (대시보드) is and that a question of the work goes there with the tool `decision` | the start words in the arguments of each program; the first prompt of agy |
| S02 | An answer that ends with a question to the person, with no card of the session open, brings one reminder to the session, and no second one until the person writes or a card is made | `test_a_question_left_in_the_text_is_told_once_...` in `tests/test_decision_cards.py` |
| S03 | The skill `lico` and the text of the tool begin with the Dashboard | `lico skill show lico` |
| S04 | A test job that hangs is stopped and is a failure; the reason of the one that hung is repaired | `tests/test_selection.py`, `lico-core` 400 times |

## Personal data & security

The last lines of an answer are looked at in the memory of the host and are written nowhere. The person's own `developer_instructions` of Codex stay as they are. A session over the person's limit is not woken.

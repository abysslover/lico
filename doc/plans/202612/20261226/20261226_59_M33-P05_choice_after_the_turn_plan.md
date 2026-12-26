# M33-P05 Plan: A Choice Made While The Agent Works

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P05-choice-after-the-turn`
- Approved: the owner's words of 2026-12-26: the effort is not changed while the agent works; "바꾸는 것을 대기열에 넣고 작업이 끝나면 즉시 반영되는 형태로 바꿔주고 안내하면 될 것 같은데.."
- Updated: 2026-12-26

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The host checks a choice made during a turn, keeps it, and says it (`chosen_next` in `session.choices`, `session.choose` and the status) | `choices_tests.rs`, `tests/test_session_choices.py` |
| S02 | The end of the turn carries it out, for Claude, Codex, agy and a local model; a program that ends first leaves it to the next start | the same |
| S03 | The window marks it, says when it is used, and says when it is in use; the strip says it with the window closed | `choices_ui_tests.rs`, `choices_cards_tests.rs`, `tests/test_model_effort_window.py` |

## Personal data & security

Nothing new is read or sent. The program gets the same request as before, at the end of its turn.

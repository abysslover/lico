# M33-P09 Plan: One Dialog To Reset A Session

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P09-one-dialog-to-reset-a-session`
- Approved: the owner's words of 2026-12-27: the right mouse button in the chat offers, besides the model and the effort, to compact, to exit, and to exit and go on with the conversation under the same name; the program of the new session can be chosen (claude, agy, codex, a local LLM), else it is the same one; one line of the menu opens one dialog where all of it is done; and no word of one person's naming (`-Critique`) is built in.
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `session.renew` takes `kind`: a new session of that program with the same name, folder and mode is told the last turns; the earlier one ends only when the new one has been told | `tests/test_continue.py` |
| S02 | A session without a name gets one: the project of its folder, with what the person writes before and behind the projects in at least two others | `continuation/naming.rs`, `tests/test_continue.py` |
| S03 | What the earlier session asked on the Dashboard belongs to the new one | `cards_tests.rs`, `tests/test_continue.py` |
| S04 | `Reset session...` is the last line of the chat's menu; the dialog of the square is the same dialog, with the other programs in it | `chatmenu_tests.rs`, `ctxask_tests.rs`, `tests/test_continue_window.py` |
| S05 | A local model is chosen in the steps of a local session; Back leads to the dialog | `ctxask_tests.rs`, `tests/test_continue_window.py` |

## Personal data & security

The last turns of a conversation go to the program the person presses, and nowhere before that. A local model gets no path of a file. A model on another computer over ssh gets the turns there: the person chooses that computer in the step before. Nothing is pressed by an agent.

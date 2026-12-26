# M31-P07y Plan: Every Effort, the List of a Slash, and the End at Once

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07y-effort-slash-and-bottom`
- Approved: the owner's words of 2026-12-26: the newest words must be there at once after scrolling up; Claude has `max` and Ultracode, Codex goes up to `ultra`, and `xhigh` keeps its name; a slash shows the skills that can be used
- Updated: 2026-12-26

## Why

1. After reading far up, the way back to the end went through the host in pages.
2. The window had neither `max` nor Ultracode, and showed no effort where none was chosen. A new Codex session could not begin with one.
3. The commands and skills of a program had to be known by heart.
4. A session that used Lico as a helper found faults in what sessions say to each other.

## Found

| What | Measured |
|---|---|
| Claude Code 2.1.358, a stand-in for the model, an empty home | the answer to `initialize` names the commands, and `max` among the levels; `get_settings` says the effort in use and whether Ultracode is on; both can be switched while it runs |
| Codex 0.180.0, no sign-in | `model/list` names efforts up to `ultra`; `skills/list` names the skills of a folder; the answer to `thread/start` says the effort in use |
| A person's input in the middle of an answer to another session | the answer went to nobody, and the call stayed open |

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The newest lines are put aside while older ones are read, in a queue that lets its oldest go. A line says that older words are shown, with a button | `newest_tests.rs`, `tests/test_scroll_after_return_window.py` |
| S02 | The efforts are those the program names; Ultracode is a switch; what was chosen is kept over a restart and used at the resume | `tests/test_session_choices.py`, `tests/test_model_effort_window.py`, `tests/test_folders.py` |
| S03 | `/` at the start of the box lists the commands and skills; Enter, Tab or a click writes the name | `slash_tests.rs`, `tests/test_model_effort_window.py` |
| S04 | An answer to another session survives an input of the person; one line in the chat view for such a turn; a stopped turn is said; steps are counted; `history` reads further back | `peer_turn_tests.rs`, `transcript_tests.rs`, `tests/test_tool_send.py`, `tests/test_peer_reply_copy_and_dir_nav.py`, `tests/test_tool_history.py` |
| S05 | A review of the change by a reader that did not write it | the report |

## Personal data & security

Nothing is sent. The names and descriptions of commands come from the program, are cut to a size and cleaned of control characters before they are shown.

## Manual inspection

Scroll far up and press `End`. Type `/effort` in a Claude session: the last picture is Ultracode. Type `/` in an empty box: the list opens, Enter writes the name.

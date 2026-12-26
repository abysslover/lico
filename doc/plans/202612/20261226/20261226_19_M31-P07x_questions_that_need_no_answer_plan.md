# M31-P07x Plan: Questions That Need No Answer

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07x-questions-that-need-no-answer`
- Approved: the owner's words of 2026-12-26: the Dashboard decisions are the only questions he wants to see, everything else is allowed by default; the control of his own screen asks for permission; the limit of a conversation follows the program's own setting, and is 300k for agy and Codex
- Updated: 2026-12-26

## Why

1. The question to compact came again and again. `/compact` went in, was not carried out, and was gone after an update of Lico.
2. The limit of 200k took no notice of Claude Code's own automatic compaction, which the owner had set to 300k.
3. A dialog asked before a session was made, before a picture of the screen and before the clipboard was read.
4. A click on a notice of the desktop did nothing.
5. An agy conversation in which nothing was said could not be archived.

## Found

| What | Measured |
|---|---|
| What becomes of a `/compact` sent during a turn (Claude Code 2.1.358, a stand-in for the model) | it waits in the program only. Its start is told by `command_lifecycle`, never by a replay of the message. A new program knows nothing of it |
| Where Claude Code compacts by itself | it says so in `get_context_usage`: 267,000 for a window of 300,000, and whether the number is the person's setting. A setting given with `--settings` counts as one |
| The empty agy conversation | the archive closes the session first, and a close that hides the tab is refused where nothing was said |

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | An input that waits for the end of a turn is kept until the program takes it, and is sent again when a new version replaced the host. The window says that the compaction waits, and does not ask again | `tests/test_host_replacement.py`, `tests/test_memory_guard_window.py` |
| S02 | The square follows the program's own point; without one the limit is 300k. A session of an account gets the person's two settings | `tests/test_memory_guard_window.py`, `tests/test_claude_adapter.py`, `components/chats/src/claude_home.rs` |
| S03 | No question by default for `create`, `capture`, `clipboard_read`, `clipboard_write`, `llm_endpoints`; the control of the real screen asks on a decision card with the reason | `tests/test_tool_create.py`, `tests/test_agent_tools.py`, `tests/test_llm_tool.py`, `tests/test_computer_use.py` |
| S04 | A click on a notice opens the session, in the window or in a new one | `tests/test_everyday_comfort.py` |
| S05 | An empty conversation is archived | `tests/test_agy_start_at_first_input.py` |
| S06 | A review by several agents, each from its own angle, and a check of what they found | the report |

## Personal data & security

Nothing is sent. Of the person's own Claude settings only the two values of the compaction are read. The control of the real screen needs a yes of the person each time, for 15 minutes at most, and `Ctrl+Alt+Esc` ends it.

## Manual inspection

Ask a session to make another session: no dialog. Ask for a compaction during a turn: the strip says `compacts after this turn`. Click a notice of the desktop: the window shows that session.

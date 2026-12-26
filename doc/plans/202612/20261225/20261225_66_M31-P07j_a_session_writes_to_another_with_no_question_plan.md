# M31-P07j Plan: A session writes to another with no question

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07j-a-session-writes-to-another-with-no-question`
- Approved: the owner's words of 2026-12-25: to send to another session and to read its conversation is allowed always, without a question, by default
- Updated: 2026-12-25

## Why

Each first `send` and `history` between two sessions brought an approval window. The owner wants no window for these.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The setting `agent_talk`, allowed by default: `send` and `history` go through at once | `tests/test_tool_send.py`, the new last test |
| S02 | `More > Settings > Talk between sessions` and `lico settings --agent-talk on/off` bring the question back | the same, `tests/test_menu_tree.py` |
| S03 | The tests about the question run with the question on | the seven test files that failed with the new default |
| S04 | `lico-calls 0.0.7`, `lico-host-fs 0.0.7`, `lico-cli 0.0.10`, `lico 0.10.47` | the gate of what changed |

## Not done

A new session, the screen, the clipboard, the mouse and the keyboard are asked each time, as before.

## Personal data & security

A session can now give another session text to act on, and read its records, with nobody asked. The header that names the sender is still written by the host only. A settings file that cannot be read means: ask.

## Manual inspection

In one session: "send hello to @NAME". No window; the text is in the other conversation.

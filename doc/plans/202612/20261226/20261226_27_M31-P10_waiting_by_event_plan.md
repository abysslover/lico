# M31-P10 Plan: An Agent Waits by Event

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P10-waiting-by-event`
- Approved: the owner's words of 2026-12-26: agents go on with `sleep` and with polling at guessed times; the tools and the skill should teach them the event, and `working` and `waiting` should be told apart on the screen
- Updated: 2026-12-26

## Why

An agent polls when nobody tells it that its work has ended. Measured on this machine:

| Program | A command left running ends | What the agent learns |
|---|---|---|
| Claude | the program begins the next turn by itself | everything |
| agy 1.6.4 | its turn stays open until then | everything, but the screen says `working` all the time |
| Codex 0.180.0 | only the client is told | nothing: it has to ask again and again |

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Codex: the host counts the commands left running, and tells the agent the end of each, which begins its next turn. An end the program told by itself is not told twice. After a turn the person stopped, and over the person's limit of the conversation, nobody is woken | `left_running.rs`, `tests/test_codex_adapter.py` |
| S02 | agy: a turn whose agent said its words while a call runs is `waiting` | `components/agy/src/tests.rs`, `tests/test_agy_session.py` |
| S03 | `waiting` in the status, the strip, the list and the last line; no warning that such a session has stalled | `status_tests.rs`, `row.rs`, `tests/test_activity.py` |
| S04 | `lico wait file`, `change`, `process`: the kernel wakes it (inotify, pidfd) | `wait_cli_tests.rs`, `tests/test_archive_cli.py` |
| S05 | Every agent is told so: in the words of the tool server and in the skill of Lico | `mcp.rs` |

## Personal data & security

What the agent is told is the end of the output of its own command, cleaned of control characters, each line marked as text of the output, at most 1,500 characters. `lico wait` reads no content: only whether a file is there, its size and its times. It asks the host nothing and needs no key.

## Not in this phase

Nothing stops an agent that uses `sleep` all the same: it is told, not forced.

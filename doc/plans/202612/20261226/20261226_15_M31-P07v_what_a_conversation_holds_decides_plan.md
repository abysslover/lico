# M31-P07v Plan: What a Conversation Holds Decides

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07v-what-a-conversation-holds-decides`
- Approved: the owner's words of 2026-12-26: a session over 200k tokens asks for a compaction or an end; memory is shown and decides nothing; a square beside the disc in the same colours; the ways Exit, Exit and Continue, and Compact; the idea written down in `doc/runbooks`, undated
- Updated: 2026-12-26

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The limit in tokens (200k; orange from 160k), from `memory.json` | `components/memguard`, `components/host-guard` |
| S02 | The square in the tabs, the Chats cards and the status strip; `Ctx:` in its colour | `src/host/gui/src/gui/ctxrow.rs`, `tests/test_memory_guard_window.py` |
| S03 | The question: Compact, Exit and Continue, Exit, Not now; memory asks nothing | `src/host/gui/src/gui/ctxask_tests.rs`, `tests/test_memory_guard_window.py` |
| S04 | `session.renew`: the same session with a new context and a hand-over | `tests/test_continue.py` |
| S05 | Compact for the three programs; it waits for the end of a turn | `components/calls/src/input.rs`, the doubles |
| S06 | The runbook | [ending and restarting a session](../../../runbooks/session_exit_and_restart.md) |

## Personal data & security

The hand-over file holds the conversation. It lies in the owner-only hand-over folder of the session, like the hand-overs before.

## Manual inspection

Open a session over 200k: the square is red and Lico asks. Try Exit and Continue: the same tab goes on with a small `Ctx`.

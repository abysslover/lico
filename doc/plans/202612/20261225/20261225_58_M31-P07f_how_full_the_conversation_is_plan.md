# M31-P07f Plan: How Full The Conversation Is

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07f-how-full-the-conversation-is`
- Approved: the owner's words of 2026-12-25 (urgent: he judged from it when to compact; and a conversation closed with `/exit` must stay in reach)
- Updated: 2026-12-25

## Why

The strip under a conversation showed what a session used in all and what is left of the allowance, and nowhere how full the conversation is. And a conversation closed with `/exit` was not in an open Chats list until the person went to Directories and back.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The host keeps the tokens of the last request of a conversation and the size of the model's window, as each program says them; a compaction sets the first; both outlive a restart | the unit tests of `tokens`, `agy` and `chats` |
| S02 | The strip shows `Ctx:62% (124k/200k)`: yellow from 70 %, red from 90 % | `tests/test_session_tabs_and_telemetry.py` |
| S03 | After a tab is closed an open Chats list is fetched again | `tests/test_session_comms_and_ux_fixes.py` |
| S04 | `lico-host-guard 0.0.3`, `lico-agy 0.0.4`, `lico-chats 0.0.10`, `lico 0.10.43` | the gate of what changed |

## Not done

Lico does not compact by itself and gives no advice when to. The Local LLM shows `Ctx:--`.

## Personal data & security

Two numbers of a conversation; no text of it.

## Manual inspection

Open a conversation: the strip names how full it is. After `/compact` the figure falls. Type `/exit` with the Chats list open: the conversation stays in the list and a click opens it again.

# M33-P08 Plan: Sessions Write To Each Other Without A Limit

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P08-no-limit-between-sessions`
- Approved: the owner's words of 2026-12-27, passed on by another session of theirs: "세션끼리 자동으로 주고받을 수 있는 횟수에 대한 것이 뭔지 모르겠는데 Pri-Lico-Critique에게 그런 제한 없애달라고 해줘."
- Updated: 2026-12-27

## What stood in the way

Two limits: 4 steps in a row of sessions that pass text on without a person (`chain_depth`: `send`, `create` and the send to an agent in a terminal), and 4 automatic rounds of a Call Room (`call_round_limit`).

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Both limits go; the steps and the rounds are still counted and shown | `calls/tests.rs`, `transfer/tests.rs`, `create/tests.rs`, `tests/test_tool_send.py`, `tests/test_tool_create.py` |
| S02 | **Hang up** holds. Before, the next send of an agent opened the room again; now it is refused until the person writes to the session that sends, or in the room | `calls/tests.rs`, `peer_turn_tests.rs`, `tests/test_call_rooms_and_mentions.py` |
| S03 | The window knows the head of a reply without a limit in it, and says what Hang up does | `gui-transcript`, `call_view` tests |

## Personal data & security

Nothing new leaves the computer. What is left against an exchange that runs away: Hang up, 20 calls a minute of one session, 4 running sessions made by one session and 8 in all. Two sessions that never stop use up the allowance of the account; the person sees the round in the Call Room and hangs up.

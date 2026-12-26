# M33-P08 Report: Sessions Write To Each Other Without A Limit

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #108, main at f574a6e2
- Version: 1.0.2
- Plan: [M33-P08 plan](../../../plans/202612/20261227/20261227_01_M33-P08_no_limit_between_sessions_plan.md) (1.0.0)
- Branch: `phase/M33-P08-no-limit-between-sessions`
- Release: `lico 0.10.83`

## What there is now

- Sessions write to each other, start sessions and write to agents in terminals as often as the work needs. The refusals `chain_depth` and `call_round_limit` are gone.
- The Call Room says `round 5` in place of `round 4/4`.
- **Hang up** (or closing the room) stops the two sessions for real: neither sends to the other until you write to the one that sends, or in the room. Before, the next message of an agent opened the room again.
- `[call done]` says that an exchange is over and no longer forbids an answer in the same turn.
- Found by the whole suite and mended with it: a word search gave its place back only after its answer was sent, so the next search could be refused as `busy`. The place is free first now.

## Limits

- 20 calls a minute of one session, and 4 running sessions made by one session (8 in all), stay.
- An exchange with an agent in a terminal tab has no Call Room and so no Hang up: stop the session or the program.
- Two sessions that never stop use up the allowance of the account.

# M31-P06b Report: An agy session has the tools of the sessions

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P06b plan](../../../plans/202612/20261225/20261225_56_M31-P06b_an_agy_session_has_the_tools_of_the_sessions_plan.md) (1.0.0)
- Branch: `phase/M31-P06b-an-agy-session-has-the-tools-of-the-sessions`
- Verdict: pending (the owner's try)

## What a person sees

An agy session of any place can list the other sessions, write to one by its name, ask to read one and read a file that was handed to it. One in a folder can also ask a decision as a card. The program is told so when it connects, together with `lico skill list`.

## The change

- `src/host/hostd/src/mcp.rs`: `Reach::Limited` (was `BotOnly`), `TALK_TOOLS`, what a limited key is told.
- `src/host/hostd/src/tools.rs`, `src/host/hostd/src/agy/mod.rs`: the key is made for every agy session.

## Test

38 unit tests of `mcp` and `tools`; `tests/test_agy_bot_tool.py`, 9 tests: an agy session in a folder lists the other session, is refused the tool `bot`, and has the four tools of talk and `decision`; every other tool is an unknown one through its key.

The gate of this change: 566 tests in 96 files passed, 91.2 s, peak 1,046.2 MiB; the unit tests of the host, 435 passed, 12 ignored (one of them pinned the old rule, failed in the gate and was turned over; the unit tests were then run whole again).

## Left

- Not tried with the real agy.
- What the program pays for the list of the four tools: 1,811 bytes at the start of a conversation.

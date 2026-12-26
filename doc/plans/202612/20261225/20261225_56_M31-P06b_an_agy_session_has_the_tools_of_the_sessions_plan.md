# M31-P06b Plan: An Agy Session Has The Tools Of The Sessions

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P06b-an-agy-session-has-the-tools-of-the-sessions`
- Approved: the owner's question of 2026-12-25 (does a session opened fresh in Lico know it) and his standing word to go on
- Updated: 2026-12-25

## Why

A Claude and a Codex session are given the tools of Lico at their start, and with them the text that says they run in Lico. An agy session in a folder was given nothing: it could not list the sessions, write to one, or know that Lico has skills.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Every agy session is given the tool server; its limited key reaches `sessions`, `send`, `history` and `read_handoff`, and `bot` and `decision` where the session is offered them, and no other tool | the unit tests of `mcp` and `tools`, `tests/test_agy_bot_tool.py` |
| S02 | What the server says of itself names the tools the key reaches and `lico skill list` | the same |
| S03 | `lico-bots 0.0.3` (a comment), `lico 0.10.42` | the gate of what changed |

## Not done

Not tried with the real agy. The tools that make a session, rename one, or use the screen stay out of the limited key: agy asks no permission for a tool of a server it started.

## Personal data & security

`send` and `history` ask the person in the window as they do for the other programs, unless the person allowed the pair. The credential stays in the file alone.

## Manual inspection

In an agy session in a folder, ask which other sessions there are: it answers from the tool `sessions`.

# M31-P04 Plan: The Program Of A Session Is Told The Id Of Its Session

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P04-a-session-knows-its-id`
- Approved: the milestone (the owner's words of 2026-12-25) and his standing word to go on
- Updated: 2026-12-25

## Why

An answer to a decision card is brought to the terminal that asked by a private tool. The tool learns which terminal asked from a name in the environment of the command that posts the card. In a session of Lico no such name exists: no program is told which session it runs in, so nothing it starts can say where an answer has to go. Lico can already put a line into a session by its id (`lico session send`); what is missing is the id on the asking side.

## What is built

- The programs of Claude Code, Codex and agy are started with `LICO_SESSION`, the id of their session. Each program keeps its own list of names; this one is added to each and nothing else changes. A session on another computer is not given it.
- `lico-agy 0.0.2`: `Begin` carries the id (`session`), because the component makes the command.
- `tests/testmap.toml`: `lico-agy` gets its line in `[component_areas]` (`agy`), so a change inside it runs its own area.

The tool that brings the answer is not in this repository. Who changes it is the owner's decision (card OD-244); this phase publishes Lico's side and does not wait.

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | `LICO_SESSION` for the three programs | the unit test of `lico-agy`; the end-to-end tests of the three programs |
| S2 | Version `0.10.30`, `lico-agy 0.0.2`, CHANGELOG, the manual, the component's specification, report | the gate, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | The process of a Claude Code, a Codex and an agy session has `LICO_SESSION` equal to the id of its session, with and without an account | `tests/test_claude_adapter.py`, `tests/test_codex_adapter.py`, `tests/test_agy_session.py`, the unit test of `lico-agy` |
| 2 | No other name is added to what a program gets | the allow lists of `tests/test_provider_isolation.py`, `tests/test_agy_session.py`, `tests/test_agy_accounts.py` |
| 3 | No file over 800 lines, suite budget unchanged, receipts match | the gate |

## Personal data and security

- The id of a session is a value of Lico's own that `lico status` already shows to the person. It is no key: the socket of the host is the person's alone, and a program that could reach it could already list the ids.
- Nothing of the host's environment is passed with it. The allow lists of the tests grow by this one name.

## Manual inspection

In the installed program: `echo $LICO_SESSION` asked of a session of each program answers the id `lico status` shows for it. Owed until the owner starts Lico again, with the inspections of M31-P01 to M31-P03.

## Progress

- [x] S1
- [x] S2

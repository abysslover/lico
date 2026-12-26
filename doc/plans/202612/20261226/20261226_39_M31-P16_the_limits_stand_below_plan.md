# M31-P16 Plan: The Limits Stand Below

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P16-the-limits-stand-below`
- Approved: the owner's request of 2026-12-26
- Updated: 2026-12-26

## Why

What is left of the weekly and the five-hour limit stood twice: in the strip under the conversation and on the last line of the window. The last line named accounts instead of programs, had no colour and no agy. The strip said `BG: 1` and not what runs.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The last line of the window shows the limits of Claude Code, Codex and agy at its right end, always, each part in the colour of what is left, with the time until it begins anew; the strip shows them no more | `limits_tests.rs`, `tests/test_session_tabs_and_telemetry.py` |
| S02 | The host asks agy for its limits with the program's own command `agy usage --json`, which is no turn, and keeps the last word of every program over a restart | `quota.rs`, `limits.rs`, `tests/test_agy_accounts.py` |
| S03 | The host knows what the background tasks of a session are: Claude, Codex, agy | `tasks.rs`, `left_running.rs`, `tests/test_activity.py` |
| S04 | A click on `BG: 1` opens a list of the tasks: kind, how long it runs or when it ended, the command | `tasks_tests.rs`, `tests/test_activity.py` |

## Personal data & security

`limits.json` in the state folder is readable by its owner only and holds percentages and times, no text of a conversation and no key. A command in the list is shown in the window of the person whose session started it, cut at 200 characters, and is written to no log. `agy usage` is asked at most every five minutes, and only while a session of agy is open.

# M33-P03 Report: What A Conversation Waits For, Over The Input

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #103, main at 1f69c2b4
- Version: 1.0.1
- Plan: [M33-P03 plan](../../../plans/202612/20261226/20261226_55_M33-P03_waiting_over_the_input_plan.md) (1.0.0)
- Branch: `phase/M33-P03-waiting-over-the-input`
- Release: `lico 0.10.78`

## Why the line was missing

The line needed an open turn. A conversation that starts a build and then ends its turn has none: the strip at the bottom said `waiting`, and over the input there was nothing.

## What there is now

- `… waiting for the task that it started (12 m)`, or `… waiting for 2 tasks that it started (12 m)`, whether the turn has ended or not. The time is the one of the task that runs longest; under a minute there is none.
- There is no `Stop` button when no turn runs, as before.
- A goal that stands still keeps its own line and button, and agy keeps the line of its helpers.

## Limits

- The time moves by minutes, so that a server that never ends does not make the window draw every second.

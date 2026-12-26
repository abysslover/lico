# M31-P07r Report: The running turn is stopped, and background tasks are counted

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P07r plan](../../../plans/202612/20261226/20261226_07_M31-P07r_the_running_turn_is_stopped_plan.md) (1.0.0)
- Branch: `phase/M31-P07r-the-running-turn-is-stopped`
- Verdict: pending (the owner's try)

## What a person sees

- `idle | BG: 2 | mode auto`: the session waits for a word and two tasks run in the background. No `BG` when there are none.
- While the agent works, `Stop (Esc)` stands beside "working". A click on it, or Esc with an empty box, ends the turn. The session, its background tasks and a text that waits stay.
- When nothing runs, Esc on an empty box goes to the start screen, as before.

## The change

- `components/calls/src/input.rs`: `interrupt`, the operation `session.interrupt`. When no turn runs it says `idle` and sends nothing.
- `src/host/hostd/src/claude.rs`, `codex.rs`, `components/agy/src/conn.rs`, `components/local/src/lib.rs`: how each program is told.
- `src/host/gui/src/gui/turn_stop.rs`: the button and the words of the answers.

## Found on the way

A turn that Claude begins by itself, because a background task ended or a message had waited, was shown as `idle` until it was over. It is `working` now.

## Test

The gate of what changed: 941 tests in 196 files, 940 passed in 215.2 s at a peak of 1,370.1 MiB. The one that failed counts the records of solid files: no test of `lico-core` itself noticed a wrong `background` in the status. With that test added the gate was run again: 23 passed, 218 skipped by their receipts, and every receipt matches its inputs.

## Left

- What a real Codex and a real agy do was not tried: Codex is told as its own schema says, agy as its protocol says. Claude's own program was tried with a stand-in for the model, not with a paid turn.

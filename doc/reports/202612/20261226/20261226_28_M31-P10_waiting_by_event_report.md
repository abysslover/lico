# M31-P10 Report: An agent waits by event, and the window says so

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #90, main at 25b24bd9
- Version: 1.0.1
- Plan: [M31-P10 plan](../../../plans/202612/20261226/20261226_27_M31-P10_waiting_by_event_plan.md) (1.0.0)
- Branch: `phase/M31-P10-waiting-by-event`
- Verdict: pending (the owner's try)

## What a person sees

- `waiting | BG: 1` in the strip and `waiting` in the list, when the agent only waits for something it started. `working` is left for an agent that thinks, writes or uses a tool. A session that waits is never called stalled, and it answers when you write.
- In Codex, a build or a test that goes on after the turn begins the next turn when it ends.

## What an agent gets

- Every agent that has the tools of Lico is told not to wait with `sleep` or by asking again and again.
- `lico wait file PATH`, `lico wait change PATH`, `lico wait process PID`, to be run in the background. The kernel wakes them. `--limit SECONDS` ends them with exit 124.

## The cause

Claude begins a turn by itself when its work ends. agy keeps its turn open, so it looked like work. Codex tells the end of such a command to its client alone: its agent never heard of it and had to ask. Lico now tells it, with the exit and at most the last 1,500 characters of the output.

## Limits

- An agent is told how to wait. Nothing stops one that uses `sleep` all the same.
- A server that an agent started and that never ends keeps the session at `waiting`.
- Codex counts only commands. After a turn that the person stopped, and over the person's limit of a conversation, the end of a command wakes nobody.
- agy 1.6.4 was measured with a stand-in model in an earlier step, and is tried here with a stand-in for the program.

## Test

- The whole suite: 967 tests in 196 files, all passed, in 205 seconds. 25 files kept the receipt of their last run, and every receipt matches its inputs. The unit tests of the window (810) and of the host (447) passed.
- The real Codex 0.180.0 under a private host, with a stand-in model: `working`, then `waiting` with one command, and the next turn began at once when the command ended (4.2 seconds after the start, for a command of 4 seconds).
- A first rule told Codex also the end of a command that the agent already knew. A test with a recorded turn found it. Now only a command that outlived its call is told.

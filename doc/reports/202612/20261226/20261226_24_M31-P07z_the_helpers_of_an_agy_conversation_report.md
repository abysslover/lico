# M31-P07z Report: The helpers of an agy conversation are shown under it

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #88, main at 5acacd55
- Version: 1.0.1
- Plan: [M31-P07z plan](../../../plans/202612/20261226/20261226_23_M31-P07z_the_helpers_of_an_agy_conversation_plan.md) (1.0.0)
- Branch: `phase/M31-P07z-agy-helpers`
- Verdict: pending (the owner's try)

## What a person sees

- When agy gives work to sub-agents or to a swarm, a line under the conversation says it: `2 helpers at work, 1 waits`.
- `Show helpers` lists them: the name, `at work`, `waits` or `done` with the time, and the last words or the work that was given. Esc or `Hide helpers` closes the list and stops nothing.
- The strip says `idle | BG: 2` when the conversation rests and two helpers go on, as for Claude.

## How it knows

The program says nothing of its helpers over its connection. It keeps them in files beside the conversation, and the host reads those every two seconds while the program runs. A sub-agent is still marked alive after its work has ended, so its own conversation decides: it is done when the newest step is a finished answer.

## Measured

agy 1.6.4 with a stand-in for the model, through a private host: two workers of a swarm and one sub-agent. Each changed from `at work` to `waits` or `done` when its command ended. After the program was closed and the conversation opened again, the helpers of before were not shown.

## Not proven

- A real turn with a real model was not run. The form of the files may change with a later agy; then the line is not shown, and nothing else changes.
- The helpers of an agy session on another computer are not shown.
- The list shows at most 40 helpers.

## Test

- The whole run: 963 tests in 196 files, all passed, in 198 seconds; 18 more parts kept their receipts. Every receipt matches its inputs.
- One test had failed before that when it ran beside another: both used the same conversation, and one of them held it open with a process. It has a conversation of its own now.

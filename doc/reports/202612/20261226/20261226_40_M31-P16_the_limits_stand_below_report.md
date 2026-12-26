# M31-P16 Report: The Limits Stand Below

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #96, main at 2d75fe0e
- Version: 1.0.1
- Plan: [M31-P16 plan](../../../plans/202612/20261226/20261226_39_M31-P16_the_limits_stand_below_plan.md) (1.0.0)
- Branch: `phase/M31-P16-the-limits-stand-below`

## What a person sees

- The last line of the window shows at its right end what is left of the limits: `claude Wk:87% (2d5h)  /  codex 5h:40% (1h12m) Wk:69% (3d2h)  /  agy 5h:98% (4h54m) Wk:86% (2d14h)`. Green is enough, yellow is under 25 %, red is under 10 %. It does not change with the conversation.
- `Wk:--` means that the program has not said it yet. `reset` means that the time of the limit has come and the program has not said a new number.
- A name in brackets stands beside the program only when it has more than one account.
- In a narrow window the times go first, then only the lowest limit of each program is shown. The hints of the keys take the room that is left.
- The strip under the conversation shows the limits no more. The room goes to the size of the context first, then to the program and the account.
- `BG: 2` in the strip is a button. It opens a list of what runs in the background: the kind, how long it runs, the command; below them the last five that ended. Esc or a second click hides it.

## Where the numbers come from

- Claude Code and Codex say their limits in the conversation, as before.
- agy says them only to its own command `agy usage --json`. The host asks it while a session of agy is open, at most every five minutes. It is no turn and uses nothing of the limit (measured: `num_turns` 0).
- The last word of each program is kept in `limits.json`, so the line is there at once after a restart.

## Limits

- agy tells the limits of its first group of models only through this line; the other groups are not shown.
- When the program gives no words for a task, the list says so.
- The list shows; it does not stop a task.

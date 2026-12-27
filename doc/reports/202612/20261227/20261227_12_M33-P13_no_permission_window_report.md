# M33-P13 Report: No Permission Window

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #113, main at e5239796
- Version: 1.0.1
- Plan: [M33-P13 plan](../../../plans/202612/20261227/20261227_11_M33-P13_no_permission_window_plan.md) (1.0.0)
- Branch: `phase/M33-P13-no-allow-window`
- Release: `lico 0.10.88`

## Why the window still came up

Lico's own questions were gone since `0.10.61`. What was left came from the programs. Claude Code, told to skip its permissions, still asks about three things, and Lico made a window of each: a question of its own (`AskUserQuestion`), the end of a plan (`ExitPlanMode`), and a removal whose target is built from a variable or a command.

## What there is now

In a session that skips prompts (the default) no window comes up:

| The program asks | The host answers |
|---|---|
| a question of its own | not shown; the agent is told to ask on the Dashboard, or to take the sensible default and say so |
| a removal whose target is not certain | not run; the agent is told to write the full path |
| anything else | allowed, and the conversation says `[auto-allowed] ...` |

- Codex is answered the same way when it asks.
- A conversation that began outside Lico and goes on in it started in the mode that asks; it now starts as every other new session.
- A session set to `Ask for approval` asks as before.

## Limits

- A Bot keeps the mode that asks before it writes: it only reads by the owner's earlier decision (OD-174), so a Bot that wants to write still brings the window.
- A request too large to be read whole is refused, as before.
- A command that has the word `rm` and is asked about for another reason is refused too; the agent can write it in another way.

## Measured with the real program

Claude Code 2.1.358 in the mode that skips permissions, with a stand-in model on the loopback, a fake key and an empty home of its own:

| What the model asked for | What the program did |
|---|---|
| `rm -rf "$X"/*` | asked, with `decision_reason: "Dangerous rm operation on critical path: ..."` and `decision_reason_type: "safetyCheck"` |
| `AskUserQuestion` | asked, with `requires_user_interaction: true` |
| `rm -f` with a full path, `ls` | ran, asked nothing |

A refusal with a message reaches the model as the result of the tool, word for word.

## Found on the way

The test `a_close_releases_the_watches_at_once_even_when_the_shell_is_slow_to_end` of `lico-terminal` failed now and then under load. The terminal may read the end of a line apart from the word before it, and that second change ended the watch before the close did. The script of the test writes no end of line now: 9 failures in 624 repeats before, none in 624 after.

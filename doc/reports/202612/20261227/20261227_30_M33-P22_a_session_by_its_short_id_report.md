# M33-P22 Report: A Session By Its Short Id

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #122, main at ced02634
- Version: 1.1.1
- Plan: [M33-P22 plan](../../../plans/202612/20261227/20261227_29_M33-P22_a_session_by_its_short_id_plan.md) (1.1.0)
- Branch: `phase/M33-P22-a-session-by-its-short-id`
- Release: `lico 0.10.97`

## What was wrong

The errors of Lico's tools in the newest records of the owner's Claude sessions since 2026-12-24:

| Error | How often | Cause |
|---|---|---|
| `unknown_session` of `send` | 5 times, in 4 sessions | **Lico.** Its headers show the first seven signs of an id, and the tool took the whole id alone |
| `busy` of `send` to an Agy session | 3 times | **Lico,** corrected in 0.10.94: the line of the session held 16 messages |
| `chain_depth` of `send` | 2 times | **Lico,** taken away in 0.10.83 |
| "the card is not open any more" of `decision` | 3 times | The agent wanted to replace a card that had its answer. The refusal is right; it did not say what to do |
| "note: 1 to 500 bytes" of `decision` | once | The agent's note was too long, and the refusal says so |

A Bot of agy put ten approvals for one question: eight for Lico's own tools, two for `git status` and `git log`. What agy 1.6.4 asks in the mode that asks, measured with the real program and a stand-in model:

| What it does | Asks |
|---|---|
| A tool of the server Lico gives it | yes, each time (an earlier version did not) |
| Any command, `ls` too | yes, each time |
| Writes a file | yes |
| Reads a file outside its folder | yes |

## What there is now

- `send` and `history` find a session by its short id, alone or behind its name, as a header shows it.
- A name or a short id that stands for more than one session is refused as `several_sessions`, not as "no such session".
- The refusals for an unknown session and for a closed card say what to do next.
- In the mode that asks, the host answers agy by itself for the tools of Lico and for a command that only reads the folder of the session. The same run with the real program: the tool and `cd FOLDER && ls -la | head -5` were not asked; `cat /etc/hostname`, `touch made.txt` and a written file were.

## Limits

- A reading command with a sign of the shell that is not on the list (a `*` without quotes, a `$`) is still asked.
- A link inside the folder that leads out of it is followed by a reading command without a question.
- The records of Codex of the same days have none of these errors. Those of Agy were not looked through; it uses the same tools and the same code.

## Checks

- The whole suite with the release build: 1150 tests in 216 files, all passed, 111.2 s, peak 2.5 GiB.
- The real agy 1.6.4 with a stand-in model through a private host: the table and the run above. No real model and no account was used.
- Not checked: a pinned Bot of the owner with the real model. The owner sees it after Lico is started again.

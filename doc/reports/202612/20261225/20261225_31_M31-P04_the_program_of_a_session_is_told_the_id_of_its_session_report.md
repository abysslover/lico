# M31-P04 Report: The program of a session is told the id of its session

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #71, main at ce222354
- Version: 1.0.2
- Plan: [M31-P04 plan](../../../plans/202612/20261225/20261225_30_M31-P04_the_program_of_a_session_is_told_the_id_of_its_session_plan.md) (1.0.0)
- Branch: `phase/M31-P04-a-session-knows-its-id`
- Verdict: pending (the inspection in the installed program is owed until the owner starts Lico again)

## What a person sees

Nothing in the window. A command run inside a session of Claude Code, Codex or agy can now read `LICO_SESSION`, the id of the session it runs in. A tool that is told this id can later put a line into that session (`lico session send ID ...`), which is how the answer to a question can come back to the session that asked.

## What was built

- `src/host/hostd/src/claude.rs`, `src/host/hostd/src/codex.rs`: the program of a session on this computer is started with `LICO_SESSION`.
- `components/agy/src/lib.rs` (`lico-agy 0.0.2`): `Begin` carries the id of the session and the command of the program is given it; `src/host/hostd/src/agy/mod.rs` fills it.
- `tests/testmap.toml`: `lico-agy` has its line in `[component_areas]`.
- `lico 0.10.30`.

## Evidence

Files under `private/scratch/202612/20261225/00031_m31_p04_card_answers_reach_a_session/`.

| What | Result | File |
|---|---|---|
| What the change selects | 48 test files; the change inside `lico-agy` selects its own area, the three modules of the host select theirs | `select_1.log` |
| The unit tests of `lico-agy` | 57 passed, 0.35 s: the command of the program has `LICO_SESSION` with and without an account, and no other new name | `gate_1.log` |
| The end-to-end tests | 256 tests in 48 files passed, 2 skipped by receipt, 42.5 s, peak 833.5 MiB: the process of a Claude Code, a Codex and an agy session has `LICO_SESSION` equal to the id of its session; the allow lists hold with this one name added | `gate_1.log` |
| The gate as a whole | 102.1 s, of which the release build 32.0 s | `gate_1.out` |

## The other half: the tool that brings the answer (the owner's answer A to OD-244, 2026-12-25)

The tool is private and outside this repository; this is the record of what was done to it and how it was checked. Nothing of this repository changed.

- A session of Lico is named there by `lico:` and its id. A process registers only the session it runs in, read from `LICO_SESSION`; every other name is a terminal of the other program and takes the way it always took.
- Before the line is given, Lico's own word is asked (`lico status`): the session runs, is idle and was last active 20 seconds ago or more. A session that works, does not run, or whose host does not answer is given nothing and stays registered; only a session the host no longer lists ends its registration.
- The line is given with `lico session send ID LINE`, the fixed pointer line and no other text. It is a turn of its own, so nothing is typed over a draft, and no screen is read.

| What | Result | Where |
|---|---|---|
| The new tests of the tool, against a fake `lico` | 16 passed, 9.1 s | `notify_lico_3.log` |
| The tests of the tool in its primary checkout, with the files there that are not committed | 121 passed, 70.9 s | `notify_primary_1.log` |
| The files of that checkout that are not committed | the same bytes before and after (status, changes, staged changes compared) | `primary_*_before.*`, `primary_*_after.*` |
| The real `lico` and a private host with the stand-in of Claude Code | idle and ready; not rung in the first 20 seconds; `session send` answered ok; the program received exactly the line; an unknown id is gone | `real_lico_boundary_1.log` |
| The host of the person, asked only its status | a session that does not run: not ready; an id it does not list: gone; with the short path of the tool's service too | `notify_real_screen_check.log` |

Not done: a real card answered for a real session of the person's programs. Every such session of his host is disconnected today, and a turn on his account is his.

## Limits

- The documents of the tool that name how a session registers still name the other program only: they are among the files of its checkout that are not committed, and were not touched.
- Between the question to Lico and the line there is a moment in which a turn can begin; what a program does with a text given during a turn is the program's, and it was not measured.
- A session on another computer is not told its id.
- Not measured with the real programs: that each hands its environment to the commands it runs. Claude Code and Codex are known to; for agy it is the program's and unknown. The tests read the environment of the stand-in processes.
- The inspection in the installed program (`echo $LICO_SESSION` in a session) is owed until the owner starts Lico again.

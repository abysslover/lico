# M31-P04 Report: The program of a session is told the id of its session

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #71, main at ce222354
- Version: 1.0.1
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

## Limits

- Lico's side only. The tool that brings the answer to a decision card is a private tool outside this repository; it is not changed here, and who changes it is the owner's decision (card OD-244). Until then an answer to a card of a Lico session is read at the next turn.
- A session on another computer is not told its id.
- Not measured with the real programs: that each hands its environment to the commands it runs. Claude Code and Codex are known to; for agy it is the program's and unknown. The tests read the environment of the stand-in processes.
- The inspection in the installed program (`echo $LICO_SESSION` in a session) is owed until the owner starts Lico again.

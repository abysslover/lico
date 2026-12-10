# M28-P04a Plan: Programs That Update Themselves Stop Breaking The Commit Gate (A Drift Check That Warns)

- Status: done (2026-12-11, report 1.0.0;  the owner's words of 2026-12-10 "go on with the recommendation" and of 2026-12-11 "if the drift-check plan has no problem, check it yourself and go on"; the guard holds the prefix `phase/M28-`; it is an inserted phase of M28 because it is about the gate that M28-P08 measures)
- Version: 1.0.1 (1.0.1: written again for M28, S3 dropped, the open question answered; 1.0.0: the first draft of 2026-12-10, `M27-Pxx`)
- Branch: `phase/M28-P04a-drift-check`, stacked on `phase/M28-P04-bots-component`
- Milestone: [M28](../../../milestones/202612/20261210/20261210_07_M28_thin_host_every_module_a_component_milestone.md)
- Follows: M25-P27 (the agy self-update that broke `test_agy_adapter`), the re-pin of agy 1.5.25 to 1.5.27 in `5cdf410`, and again 1.5.27 to 1.5.28 in `9307414`
- Version of the program: not raised; this is a tool of the test gate, the program does not change

## The owner's words (2026-12-10)

Each program (agy, codex, claude) updates itself, and every time something breaks, though for the person the use in bash (`agy`, `codex`, `claude`) does not change. Can the dependency be removed? The owner then said to go on with the recommendation.

## What I checked before writing this again (2026-12-11, SEEN IN CODE)

- Of all the tests, **one** asks a live program: `test_the_record_is_pinned_and_describes_what_the_installed_agy_answers_without_a_sign_in` in `tests/test_agy_adapter.py` (it runs `agy --version` and `agy acp` with an empty home and compares the keys, modes and error codes with `capabilities.json`). No test asks `codex` or `claude` for anything; `test_identity.py` and `test_single_executable.py` ask Lico's own `--version`. The other seven tests of the file use the simulator (a double) and cannot drift.
- The pin string `1.5.2x` lives in seven files (`capabilities.json`, `simulator.py`, three fixtures, the adapters README, the test), so a re-pin is a hunt today.

## The recommendation (what this plan carries out)

The commit gate must not depend on the version of a program that updates itself. What a test pins about a program is of two kinds: what Lico does with a **double** (a fixed input and output: it cannot drift and stays in the gate) and what the **live program** says today (it drifts without any change in Lico). The second kind leaves the gate and becomes a **drift check**: it runs when asked, writes what it saw, and **warns**; it never blocks a commit.

## Steps (each ends green, one commit)

| Step | What | Done when |
|---|---|---|
| S0 | The list above (one live test, no other program asked) is in the report, with the reason for each of the seven doubles that stay. | the report names them |
| S1 | `python -m lico_measure.drift check`: runs the live comparisons (the moved test, in `tests/live/`, a place the suite and a default `pytest` do not collect), prints one line per program (`agy 1.5.28 ok`, `agy 1.5.29 differs: ...`, `codex not installed`), writes the result to `private/drift/last.json`, and exits 0 whatever it finds. | a unit test with a fake program whose version differs shows `differs` and exit 0 |
| S2 | The live test leaves the commit gate: it moves, verbatim, out of `tests/test_agy_adapter.py` into `tests/live/live_agy.py`; the seven doubles stay. | a commit after an agy update passes the gate; `drift check` says what changed |
| S3 | **Dropped** (the window line "a program changed since the last check"): the person is not asked anything and the screens do not change; the owner said the screens are fine. | not built |
| S4 | `python -m lico_measure.drift accept agy`: rewrites the pin in the seven files from the live program and runs the check, so that following an update is one step. | on a copy of the tree the command turns a 1.5.27 pin into the live version and the check says `ok` |

## What stays the same

No limit of the suite is raised, no test is weakened (the live comparison moves, it is not deleted or loosened, and it still runs in the drift check and in the acceptance run before a publication), and what Lico does with a program's protocol is still pinned by the doubles.

## Answer to the open question

Not a timer in the host: the host has idle-resource limits and the check is a tool of the work cycle, not of the person. It runs when asked, and I run it before each publication.

## Personal data and security

No endpoint and no stored user data change. The check starts the installed program with an empty temporary home and a minimal environment, as the test did; it writes `private/drift/last.json` (untracked) with version words only.

## Manual inspection

Nothing on screen. The report shows one real `drift check` run and one `accept` run on a copy of the tree.

## Risks, said to the owner

- The moved test must still run somewhere: the acceptance run before a publication includes `drift check` and reports a difference as a warning in its summary, so a drift is seen at least at each publication.
- `tests/testmap.toml` may insist that every test file is declared; `tests/live/` is declared as inert or acceptance-only as the map allows, or the file is named so that the map's rule is met without a new rule.

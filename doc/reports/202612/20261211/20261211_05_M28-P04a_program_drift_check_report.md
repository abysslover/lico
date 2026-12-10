# M28-P04a Report: Programs That Update Themselves No Longer Stop A Commit (The Drift Check)

- Status: done (local; the owner's final check comes after M28)
- Version: 1.0.0
- Plan: [20261211_05_M28-P04a_program_drift_check_plan.md](../../../plans/202612/20261211/20261211_05_M28-P04a_program_drift_check_plan.md) (1.0.1)
- Branch: `phase/M28-P04a-drift-check`, stacked on `phase/M28-P04-bots-component`
- Program version: not raised (0.9.47); this is a tool of the test gate

## What was done

| Step | Result |
|---|---|
| S0 list the live tests | One test asked a live program: the `agy` one in `tests/test_agy_adapter.py`. No test asks `codex` or `claude`. |
| S1 `python -m lico_measure.drift check` | `src/lico_measure/drift.py`: one line for each program (`agy 1.5.28 ok`), saved to `private/drift/last.json` (ignored by git), always exits 0. |
| S2 the live test leaves the gate | The test was split into two. The static half (the record is pinned, the launch line never carries the permission bypass) stays in the daily run. The half that runs the installed `agy` carries the mark `live`; `pyproject.toml` leaves it out (`-m 'not acceptance and not live'`). |
| S4 `accept agy` | `python -m lico_measure.drift accept agy` rewrites the pin in the seven files that carry it, from what is installed, then checks. |
| Wiring | `suite acceptance` prints the drift check as a warning after the acceptance run and never fails on it. `tests/testmap.toml` declares `tests/test_drift.py` and the source rule for `drift.py`. |

## Measured (real runs)

- `python -m lico_measure.drift check` on this machine: `agy 1.5.28 ok`, exit 0.
- `python -m lico_measure.drift accept agy` on the real tree: `the pin is 1.5.28 in 0 files (it already was)`, then `agy 1.5.28 ok`.
- The first real run of `accept` found a defect that the unit tests had not reached (`check` was handed the program list in the place of the root); it is fixed and `test_the_command_line_accepts_in_the_tree_it_is_given_and_checks_afterwards` pins it.
- `tests/test_drift.py` 6 passed (a fake program, a copy of the seven pin files, so the real tree is never rewritten); `tests/test_agy_adapter.py` 8 passed in the daily run and 1 deselected (the live one); `tests/test_selection.py` green.

## Deviations, said plainly

1. S2 as written said "moved verbatim"; the test was split instead, so the part that cannot drift stays in the gate.
2. There is no timer in the host: the answer to the open question is that the check runs when asked and before each publication (`suite acceptance` shows it).
3. The live test is still run by hand with `drift check`; if `agy` changes its answer, the line says `differs` and the owner or I run `accept` after reading why.

## Not done

Nothing of the plan is left. `codex` and `claude` have no live test, so they have no line in the check yet; a program gets one by adding an entry to `PROGRAMS`.

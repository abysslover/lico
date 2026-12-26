# M31-P14 Plan: The Fast Loop

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P14-the-fast-loop`
- Approved: the owner's answer A to decision card 2 of 2026-12-26 (the order of the checks and the memory bound change together)
- Updated: 2026-12-26

## Why

The owner wants to try a change after about ten seconds. The whole suite was run again and again for one version, about five to six minutes each time.

## Measured first

- 77 runs of the gate in two days took 3.3 hours; 27 of them failed and were run again.
- Five files were tested at a time on a machine with 24 cores.
- What to run was found by comparing with the last commit, so a repair of one line ran everything the whole version touches.
- In the window tests 64 percent of the time is waiting, 19 percent is starting small programs for keys and the mouse, 10 percent is starting the window.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Fifteen files at a time; the bound of the memory of a run is 4 GiB (the owner's answer) | `tests/test_selection.py`, a cold run |
| S02 | A run of what changed leaves out what passed on the last tree and what no change since then needs (`src/lico_measure/lastpass.py`) | `tests/test_receipt_at_once.py` |
| S03 | What fails under the load is repaired at its cause | the failing test 60 times, 20 at a time |

## Personal data & security

No test is removed and no test is made weaker. The record of the last tree (`private/receipts/last_pass.json`) holds names of test files and stays on this machine.

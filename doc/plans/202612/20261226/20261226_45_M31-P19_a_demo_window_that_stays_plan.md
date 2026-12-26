# M31-P19 Plan: A Demo Window That Stays

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P19-resident-demo`
- Approved: the owner's messages of 2026-12-26 (a change should be seen in about ten seconds; a window that stays and shows what changed, as a web page does)
- Updated: 2026-12-26

## Why

To see a change, a window was started anew by a small program written for the occasion, with conversations made for it, each time. The owner asked for a demo that stays and shows a change at once.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `python -m lico_measure.demo run` keeps a window with sample conversations on a private virtual display; nothing is shown on the owner's screen | `tests/test_rig_teardown.py` |
| S02 | When the program is built again the window starts from the new build and the steps so far are done again, so the same view is seen | the same test |
| S03 | A page on this machine shows the picture and changes it without a reload | the same test |

## Personal data & security

The agents are the simulators of the tests; no real program, account or conversation is used. The page listens on the loopback address only and shows the picture, nothing else; the steps go through a socket that only the owner can use.

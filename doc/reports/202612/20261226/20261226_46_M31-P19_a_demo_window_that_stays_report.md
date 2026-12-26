# M31-P19 Report: A Demo Window That Stays

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P19 plan](../../../plans/202612/20261226/20261226_45_M31-P19_a_demo_window_that_stays_plan.md) (1.0.0)
- Branch: `phase/M31-P19-resident-demo`

## What there is now

- `python -m lico_measure.demo run` starts it once. It keeps a window of Lico with three sample conversations on a display that nobody sees, and says the address of its page.
- `python -m lico_measure.demo do '{"key": "ctrl+n"}'` does a step in it. After each step and each new build the picture is new, in `private/demo/now.png` and on the page.
- After a build the window is the new build's, in the same view: the steps so far are done again.

## Measured (24 cores, a load of 20)

| | Seconds |
|---|---|
| One changed line of the window, built (`gate`) | 8.9 |
| From the end of the build to the new picture | 1.0 |
| A step in the window with its picture | about 0.2 |

## Limits

- Only the program is watched: a changed test or simulator needs a new start of the demo.
- A step that is not possible in the new build is left out, and the demo says which.
- Most of the ten seconds are the build. A change of the look alone (colours, spacing, words) needs none when these are read from a file: the next phase.

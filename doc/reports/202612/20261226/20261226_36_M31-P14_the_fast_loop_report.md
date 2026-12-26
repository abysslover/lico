# M31-P14 Report: The Fast Loop

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #94, main at 60c622a6
- Version: 1.0.1
- Plan: [M31-P14 plan](../../../plans/202612/20261226/20261226_35_M31-P14_the_fast_loop_plan.md) (1.0.0)
- Branch: `phase/M31-P14-the-fast-loop`

## The new way of working

1. One request is one change and one install.
2. While working, only the tests that the change needs are run.
3. The whole suite runs once, in the background, before a publication.

## Measured

| What | Before | Now |
|---|---|---|
| The whole suite, cold | about 289 s | 118 s |
| A change of the schema and the host, then one more sentence in the host | about 325 s | 41 s |
| One test file changed | the whole version again | 14 s |
| The same run again with no change | the whole version again | 1 s |

A run of fifteen files at a time took 2.7 GiB at the peak.

## What the load showed

One window test failed now and then: a chat that is kept on another computer went out of the list when that computer went away while the list was read. It was a fault of Lico. The program that reads the list there answered "none are kept" when the home was gone, and the host took any failure for an empty list. Both say now that the computer is away, and the window keeps its cards. Run 20 at a time, the test failed in 39 of 60 runs, in 24 of 60 after the first half of the repair, and 0 of 60 after both.

## Open

- A window that stays open and takes over each new build, and the look of the window in a file it reads live.
- Input for the tests without a small program for each key.

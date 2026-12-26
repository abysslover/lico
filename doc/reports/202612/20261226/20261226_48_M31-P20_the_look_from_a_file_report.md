# M31-P20 Report: The Look From A File

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #99, main at fd2ad110
- Version: 1.0.1
- Plan: [M31-P20 plan](../../../plans/202612/20261226/20261226_47_M31-P20_the_look_from_a_file_plan.md) (1.0.0)
- Branch: `phase/M31-P20-live-look`
- Release: `lico 0.10.74`, `lico-gui-primitives 0.0.8`

## What there is now

- A file `look.json` in the state folder changes the colours and the space between the lines of the window while it runs. Nothing is built and nothing is started anew.
- Without the file the window looks as before. Taking the file away brings that look back.
- A file with a mistake changes nothing: the last good look stays, and the window says what is wrong.
- The demo window has the step `look`, which writes its own file: `python -m lico_measure.demo do '{"look": {"line_gap": 4}}'`.

## Measured

| | Seconds |
|---|---|
| A changed file to the new picture in the demo window, no build | 1.5 |
| A changed line of the program to the new picture (M31-P19) | about 10 |

## Limits

- The words of the window are not in the file, so that a button never says something else than it does.
- With more space between the lines the bars and their pictures grow too.
- A colour is named by itself: one that the program uses in two places changes in both.
- The pictures of files and of web pages keep their own colours.
- The file is looked at when the host says its status. While the host does not answer, a change waits.

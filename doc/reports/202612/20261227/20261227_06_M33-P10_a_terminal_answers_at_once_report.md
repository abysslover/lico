# M33-P10 Report: A Terminal Answers At Once

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #110, main at c5277024
- Version: 1.0.2
- Plan: [M33-P10 plan](../../../plans/202612/20261227/20261227_05_M33-P10_a_terminal_answers_at_once_plan.md) (1.0.0)
- Branch: `phase/M33-P10-terminal-answers-at-once`
- Release: `lico 0.10.85`

## What was slow

The host was not: from a key to the answered screen it takes 0.4 to 0.7 ms. The window was: after eight frames within a second it drew only ten a second, whoever asked. A frame costs about 2 ms.

Median time from a key to the changed pixel, on a private screen of 1200 x 800:

| Program in the terminal | Keys a second | 0.10.84 | 0.10.85 | gnome-terminal |
|---|---|---|---|---|
| changes a block | 3 | 3.0 ms | 2.6 ms | 2.6 ms |
| changes a block | 12 | 99.8 ms | 2.5 ms | 2.8 ms |
| draws all of its screen in colours | 12 | 100.0 ms | 3.2 ms | 4.3 ms |
| draws by itself 20 times a second | 3 | 147.9 ms | 2.5 ms | 9.8 ms |
| draws by itself 20 times a second | 12 | 200.0 ms | 2.1 ms | 9.1 ms |

200 000 lines of output take 0.25 s in both terminals.

## What there is now

- A key, the wheel, the pointer and a terminal in front are drawn as fast as a frame costs: at least 8 ms and twice the cost of the last frame lie between two frames, so that drawing takes a third of one processor at the most. What an agent writes while nobody touches the window is still drawn ten times a second.
- A notice of the window stands in the row under the grid, and the header is one row. What an agent did there and the key that stops it are never cut: a long folder or title gives way. Before, `Copied 1 line.` took a row of the grid, and the program inside drew all of itself again, twice.

- Found by the whole suite on the way: a Claude, Codex or agy that is ending has no folder and no command line any more while it gives back its memory (up to 128 ms measured), and was taken for a program that cannot be read. The chat it held was refused for about two seconds. The kernel says that a program is ending; it is now asked.

## Tests

The last whole suite ran on a busy machine (load about 60): 1144 of 1146 passed. `test_picture_input` counted before the program had read the picture (corrected). `test_local_ssh_window` (a kept conversation is started again with Ctrl+R) did not reach `running` in 10 s once; it passed 22 of 22 times when run again, up to 18 at the same time, and that one failure is not explained. The remote scan test, the reader test of the terminal and the picture test now compare or wait instead of measuring the load.

## Limits

- Measured on a private screen without a compositor and with a stand-in program, not on the owner's screen and not in a real Claude or Codex.
- A larger window costs more for each frame, because the whole window is drawn for each change in a terminal.
- For the wheel and for typing in a conversation the new pace is held by unit tests; its time was not measured.

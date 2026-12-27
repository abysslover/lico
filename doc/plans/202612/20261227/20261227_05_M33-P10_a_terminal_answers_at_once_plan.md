# M33-P10 Plan: A Terminal Answers At Once

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P10-terminal-answers-at-once`
- Approved: the owner's words of 2026-12-27: programs started in a terminal of Lico are to answer as fast as the same programs started in an ordinary bash.
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Measure the time from a key to the changed pixel, and the time of 200 000 lines of output, in Lico's terminal and in gnome-terminal, each on a private screen | the report |
| S02 | The limit of ten frames a second holds only for what nobody asked for; the person's keys, wheel and pointer and a terminal in front are drawn as fast as a frame costs, with a third of one processor at the most | `pace_tests.rs`, `tests/test_first_view.py` |
| S03 | A key asks for no frame of its own: the answer of the program is what is drawn | `view_tests.rs`, `tests/test_terminal_tab.py` |
| S04 | A notice and a long title take no row of the grid | `statusline_tests.rs`, `tests/test_terminal_tab.py` |

## Personal data & security

Nothing new is read, stored or sent.

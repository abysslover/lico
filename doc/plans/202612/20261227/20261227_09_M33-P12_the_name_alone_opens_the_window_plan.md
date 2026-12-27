# M33-P12 Plan: The Name Alone Opens the Window

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P12-the-name-alone-opens-the-window`
- Approved: the owner's words of 2026-12-27: `lico` alone opens the window, the commands are seen only by those who ask (`lico help`, `lico -h`), and an agent must still learn that the program has a command line.
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `lico` with nothing after it: the window for a person at a terminal with a screen, the common commands for an agent, a script or a pipe | `components/cli/src/bare.rs`, `tests/test_single_executable.py` |
| S02 | The window is a process apart from the terminal | the same test |
| S03 | `lico -h` is short, `lico help` has every command, and each command of the short text is in the long one | `components/cli/src/bare.rs` |

## Personal data & security

Nothing new is read, stored or sent. Five names of the environment are looked at (set or not), their values are not used.

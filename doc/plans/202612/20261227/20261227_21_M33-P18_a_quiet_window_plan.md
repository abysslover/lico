# M33-P18 Plan: A Quiet Window

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P18-a-quiet-window`
- Approved: the owner's words of 2026-12-27: `lico gui` shows logs where `lico` says one line, so the lines should mean that verbose is on; and what the person writes and what sessions write should not be mixed up
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `lico gui` at a terminal does what `lico` does, with its own arguments; `--verbose` (`-v`) stays and shows the lines; a program that reads a pipe gets them as before | `components/cli/src/bare.rs`, `tests/test_single_executable.py` |
| S02 | The mark `[person]` stands before every text of the person | `components/core/src/session_rules_tests.rs`, the adapter tests |
| S03 | What was asked for and is not begun is written in the milestone; a milestone for Windows | the milestone papers |

## Personal data & security

Nothing new is kept and nothing is sent. The lines of the window are no longer left in the scroll-back of a terminal unless they are asked for.

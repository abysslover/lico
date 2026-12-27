# M33-P13 Plan: No Permission Window

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P13-no-allow-window`
- Approved: the owner's words of 2026-12-27: the Allow window still comes up; only what is asked on the Dashboard is to be seen. The principle is of 2026-12-26.
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Claude in the mode `auto`: the host answers what the program still asks. A question goes to the Dashboard, a removal that cannot be told before it runs is not run, everything else is allowed and said | `src/host/hostd/src/claude/unasked.rs`, `tests/test_permission_mode.py` |
| S02 | Codex in the mode `auto`: a request is allowed and said, as with agy | `tests/test_permission_mode.py` |
| S03 | A conversation from outside Lico goes on in the mode of every other new session | `tests/test_continue_records.py` |
| S04 | The mode `Ask for approval` asks as before | `tests/test_claude_adapter.py`, `tests/test_codex_adapter.py`, `tests/test_activity.py` |

## Personal data & security

Nothing new is read, stored or sent. The one thing that is not allowed by itself is the removal the program cannot tell: with an empty variable it could be the home folder.

# M33-P21 Plan: The Dashboard In Numbers

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P21-dashboard-in-numbers`
- Approved: the owner's words of 2026-12-27: the Dashboard may show the tokens used by each agent by day, week and month as pictures, the state of the search index, and how many sessions are active, finished and archived
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A component `lico-usage` counts the tokens of each day from the records of Claude and Codex; a record is read once, later only what was added | `components/usage` |
| S02 | Agy and local models keep no such record: what a turn used is added as it ends | `components/agy`, `components/local`, `src/host/hostd/src/agy/tests.rs` |
| S03 | The host says it in one operation, `numbers.read`, which holds an ask until something changed | `src/host/hostd/src/ipc/numbers_tests.rs` |
| S04 | A tab `Usage` in the Dashboard: four numbers, columns by day, week or month, a table | `src/host/gui/src/gui/numbers_ui_tests.rs`, `tests/test_dashboard_window.py` |

## Decisions

- The columns show what was new to the model or written by it. What was read again from the cache is ten to thirty times as much and would hide everything else, so it stands in the table alone.
- The colours of the four programs were checked for people who tell colours apart badly, on the dark and on the light ground, and always stand in the same order.

## Personal data & security

Only numbers, days, paths and offsets are kept, in two files of the owner alone in the state folder. Nothing of what was said is kept, no provider is asked, and nothing is sent.

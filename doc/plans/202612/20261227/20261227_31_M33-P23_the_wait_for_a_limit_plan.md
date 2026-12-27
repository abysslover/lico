# M33-P23 Plan: The Wait For A Limit

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P23-the-wait-for-a-limit`
- Approved: a session of Codex that waited hours for its five-hour limit was shown as working; the owner was told on 2026-12-27 that its state would say until when it waits
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A turn that is silent while at most 10 percent of a limit is left says when that limit comes back | `src/host/gui/src/gui/row.rs` |
| S02 | The header, the line over the input and the list say it, in English and in Korean | the same, `components/gui-primitives/src/lang_tests.rs` |

## Decisions

- Only the window changes: the host already says that a turn is silent, what is left and when it comes back.
- 10 percent, not 0: an agent stops itself a little before the end, and the number the host knows is some minutes old.
- The limit of the week is looked at first, because it holds longer.

## Personal data & security

Nothing new is read, kept or sent.

# M33-P04 Plan: Plain Words In Place Of Codes

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P04-plain-words`
- Approved: the owner's words of 2026-12-26: "코드를 쉬운말로 수정"
- Updated: 2026-12-26

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | One table of plain words for the codes of the host, in `lico-gui-primitives` | `words.rs`, `tests/test_sidebar_heals.py` (no code of the protocol is without words) |
| S02 | Every place of the window that passed a code through asks the table | the unit tests of those places |
| S03 | In the narrow left column the sentence takes as many rows as it needs | a picture of the window |

## Personal data & security

Only words change. The host answers the same codes, and nothing new is read or sent.

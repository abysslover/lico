# M31-P07h Plan: The Wheel Reaches The Earlier Sayings

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07h-the-wheel-reaches-the-earlier-sayings`
- Approved: the owner's report of 2026-12-25 (after a visit to another conversation the earlier sayings do not come with the wheel)
- Updated: 2026-12-25

## Why

A window that comes back to a conversation holds its end only and reads the pages above when the person looks up. A page of 100 lines that put no row on the screen (tool lines the chat does not show, or one long folded answer) ended the reading for good.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A step of the person reads page after page until a row is added, at most 1,200 lines for a step; the frame by itself still stops at a page that shows nothing | the unit tests of `scroll_rows` |
| S02 | A step up that moves nothing is no return to the bottom; the place on the screen is kept when the newest lines are let go | the same |
| S03 | The owner's case in a real window | `tests/test_scroll_after_return_window.py` |
| S04 | `lico 0.10.45` | the gate of what changed |

## Not done

The window still holds at most 2,000 lines of a conversation.

## Personal data & security

Nothing new is read or kept: the pages are the log of the same conversation.

## Manual inspection

Go from a long conversation to another and back, and turn the wheel up.

# M31-P17 Plan: A File Name Asks What to Open

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P17-a-file-name-asks-what-to-open`
- Approved: the owner's request of 2026-12-26
- Updated: 2026-12-26

## Why

A click on the name of a file in a conversation opened the file at once. The person often wants the folder it is in, and only pictures had a menu.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A click on the name of a file, left or right, opens one menu for every kind of file: `Open file`, `Open folder`, `Copy path` | `filelink_tests.rs`, `weblink_tests.rs`, `tests/test_file_link_window.py` |
| S02 | `Open file` does what the click did: the viewer, at the line the name carries, or the person's own program for a picture, a page, a film or a document | `tests/test_file_link_window.py`, `tests/test_image_peek_window.py` |
| S03 | `Open folder` shows the list of the folder, standing on the file | the same two files |

## Personal data & security

Nothing new is read or sent. A script or a program is still never handed to the system: `Open file` shows it in the viewer, which only reads.

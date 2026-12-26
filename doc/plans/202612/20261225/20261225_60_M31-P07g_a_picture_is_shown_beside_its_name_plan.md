# M31-P07g Plan: A Picture Is Shown Beside Its Name

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07g-a-picture-is-shown-beside-its-name`
- Approved: the owner's words of 2026-12-25 (the picture while the pointer is on its path; a left click on the path for a menu with copy path and the default app)
- Updated: 2026-12-25

## Why

An agent names a picture it made, and the person had to look for the file to see it.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `lico-screen`: a picture file made no larger than a room, off the window's thread, within the limits of a pasted one | the unit test of `fit` |
| S02 | The picture stands beside its name while the pointer is on the name, with its size | `tests/test_image_peek_window.py` |
| S03 | A left click on the name of a picture opens a menu: Copy path, Open with default app, Show in folder; any other name opens as before | the same, `tests/test_file_link_window.py` |
| S04 | `lico-screen 0.0.7`, `lico 0.10.44` | the gate of what changed |

## Not done

A progressive JPEG, a WebP, a GIF, a BMP, a TIFF and an SVG are not drawn: the popup says so and the menu opens them. A path with a space in it is not found as a name, and a session on another computer has no names (both as before).

## Personal data & security

The picture is read on this machine and nothing of it is kept or sent. A program of the system is started only by the line of the menu.

## Manual inspection

Ask an agent for the path of a PNG and put the pointer on it.

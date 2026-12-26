# M31-P20 Plan: The Look From A File

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P20-live-look`
- Approved: the owner's message of 2026-12-26 (a window that stays and shows a changed local setting at once, as a web page does)
- Updated: 2026-12-26

## Why

After M31-P19 most of the ten seconds from a change to its picture are the build. A change of the look alone needs none when the window reads the look from a file while it runs.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `look.json` in the state folder: `colors` (a colour of the program, and the one to paint in its place) and `line_gap` (0 to 12 pixels more between two lines) | `gui/look_tests.rs`, `lico-gui-primitives` `look_tests.rs` |
| S02 | The window looks at the file with each status of the host, about once a second, and reads it only when it is another one; without the file it looks as it is made | the same tests |
| S03 | A file that cannot be used changes nothing, and the window says why | the same tests |
| S04 | A step `look` of the demo window | `tests/test_rig_teardown.py` |

## Left out on purpose

The words of the window. A file that can change what a button says could make `Allow` and `Deny` change places; a change of a word needs a build.

## Personal data & security

The file holds colours and one number. It is read only when others cannot write it, up to 64 KiB, and an unknown name in it is refused.

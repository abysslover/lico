# M31-P07k Plan: A Web Page Opens In The Browser

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07k-a-web-page-opens-in-the-browser`
- Approved: the owner's words of 2026-12-25: he clicked an HTML file and expected the browser, and it was shown as text; a film (mp4) is to open in a program of the system at least
- Updated: 2026-12-25

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A click on the name of an `.html` or `.htm` file in a conversation opens it in the person's browser, as the list of folders does; a name with a line number (`page.html:12`) is read as text at that line | `tests/test_file_link_window.py` |
| S02 | A film, a sound, a PDF, an office file and an archive open in the person's own program too; a program (`.exe`, `.AppImage`, `.deb`, `.so`...) never does | the unit test in `filelink_tests.rs` |
| S03 | `lico 0.10.48` | the gate of what changed |

## Not done

A film is not played inside Lico: that needs a decoder, which the small window does not carry.

## Personal data & security

A page an agent wrote can run its scripts in the browser. It opens only on the person's click, never by itself.

## Manual inspection

Click the name of an HTML file in a conversation.

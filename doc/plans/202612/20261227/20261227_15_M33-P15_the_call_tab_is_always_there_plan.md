# M33-P15 Plan: The Call Tab Is Always There

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P15-the-call-tab-is-always-there`
- Approved: the owner's words of 2026-12-27: the Call tab stands fixed before the count of sessions at the right, seen without a press and without any call, so that one notices that a session can be called by `@`; a telephone icon, first of the icons about what is shown at the top right, hides and shows it; shown by default. And of the same day: the line that says a conversation was compacted is seen in another colour, light green.
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | One Call tab before the box at the right end of the tab row, also with no call | `src/host/gui/src/gui/call_column_tests.rs`, `tests/test_call_rooms_and_mentions.py` |
| S02 | The page of no call says how to call; a message there with `@NAME` begins the call | `call_column_tests.rs` |
| S03 | A column at the left: the calls, who is in the open one or who can be called | `call_column_tests.rs` |
| S04 | The telephone icon and the setting `call_tab` | `call_column_tests.rs`, `components/host-fs/src/host_settings/theme_tests.rs`, `tests/test_toolbar_icons_and_bottom_rows.py` |
| S05 | `[compacted]` and `[new context]` on a band of light green, seen in every view | `components/gui-transcript/src/transcript_look_tests.rs` |

## Personal data & security

Nothing new is kept but whether the tab is shown. A call from the page of no call is the call the host always made (`call.start`, `call.say`), begun by the person.

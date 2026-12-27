# M33-P11 Plan: Calls Between Sessions Can Be Read

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P11-calls-can-be-read`
- Approved: the owner's words of 2026-12-27: the chat keeps the short line of a message of another session, a click on it opens the call in its own tab; that tab has the fixed name Call and is seen only in the sessions it belongs to.
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The line of a message of another session is a link; the Call tab of the two opens at that message, which is marked | `call_link_tests.rs`, `tests/test_call_rooms_and_mentions.py` |
| S02 | The reader of a call has the one line too (nothing told of it before) | `transcript_tests.rs`, the same window test |
| S03 | The right-click menu of the chat opens the calls of the session | `chatmenu_tests.rs` |
| S04 | The tab is called Call, is seen in its two sessions only, and gives back the conversation it was opened from when it is closed | `folder_tabs_tests.rs`, the same window test |

## Personal data & security

Nothing new is read, stored or sent. The names of the sessions in the heads of the messages lose their brackets, so that a name cannot look like the head of another message.

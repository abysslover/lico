# M33-P14 Plan: Who Is Spoken To Is Seen

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P14-who-is-spoken-to-is-seen`
- Approved: the owner's words of 2026-12-27: it cannot be told whether an agent speaks to the person or to the other agent. White is said to the person, teal came from the other agent, pale yellow is what our agent sent to it, pale orange (more striking) is what the person wrote; and the agents are told to keep the two apart.
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | What a session sends to another one is recorded in its own history, under the lead `<< ` | `components/core/src/echo.rs`, `components/calls/src/transfer/tests.rs`, `components/calls/src/calls/tests.rs` |
| S02 | It is a yellow card in the chat, a link to the call, and the paragraph `@NAME text` it was sent by is not shown a second time | `components/gui-transcript/src/transcript_tests.rs`, `transcript_look_tests.rs`, `src/host/gui/src/gui/call_link_tests.rs` |
| S03 | The band of the person is pale orange | `components/gui-primitives/src/theme_tests.rs` |
| S04 | An agent is told who reads what it writes: in the instructions of the tools, in the skill `lico`, and under each answer of another session | `components/calls/src/calls/tests.rs`, `tests/test_agent_tools.py` |
| S05 | `>>` stands only where a click opens or folds something, `\|` in front of every other line (the owner's words of the same day) | `components/gui-transcript/src/marks_tests.rs` |
| S06 | In a call the names of files open, from the folder of the one who wrote, and a long message folds | `src/host/gui/src/gui/call_link_tests.rs` |
| S07 | A menu that was open while an agent worked leaves nothing of itself on the screen (the owner's picture of the same day) | `src/host/gui/src/gui/chatmenu_tests.rs` |

## Personal data & security

The first 12 lines (2 KiB) of what a session sent are kept a second time, in the history of the session that sent them, which is on this machine and is deleted with the session. Nothing leaves the machine. A line that poses as one of the host's is tagged as every line of an agent is.

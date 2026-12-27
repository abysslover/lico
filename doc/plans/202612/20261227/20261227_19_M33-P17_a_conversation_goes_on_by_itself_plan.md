# M33-P17 Plan: A Conversation Goes On by Itself

- Status: done
- Version: 1.0.0
- Milestone: [M33](../../../milestones/202612/20261226/20261226_02_M33_markdown_is_shown_in_its_shape_milestone.md)
- Branch: `phase/M33-P17-a-conversation-goes-on-by-itself`
- Approved: decision card 7, answer A of 2026-12-27: near the limit, when an answer has ended, Lico goes on by itself. Not approved: deleting an earlier conversation, cutting background work without a word, using the login of another account
- Updated: 2026-12-27

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The rule: from how many tokens on, and when a session rests | `components/calls/src/continuation/smooth.rs` |
| S02 | The hand-over of the last 20,000 tokens, kept in an owner-only file and given with the next message, once | `components/calls/src/continuation/handoff.rs`, `tests/test_continue.py` |
| S03 | The change of the program; what is written meanwhile waits and is delivered; when no new program starts the earlier conversation is taken up again | `components/calls/src/input.rs`, `tests/test_continue.py` |
| S04 | The setting, on by default; no question where the conversation goes on by itself | `tests/test_menu_tree.py`, `tests/test_memory_guard_window.py` |
| S05 | `Esc stop` leaves the line of the keys, for the button above the input box says it (the owner's words of 2026-12-27) | `src/host/gui/src/gui/telemetry.rs` |
| S06 | The Dashboard icon in the middle of the width of the window, no bigger than before; each group of icons on a slightly different ground (the owner's words of 2026-12-27) | `src/host/gui/src/gui/toolbar.rs`, `src/host/gui/src/gui/ui_tests.rs` |

## Not in this phase

A conversation with work in the background waits for its end. To let the earlier program live on until that work has ended is the next step.

## Personal data & security

The hand-over is a part of the record Lico keeps already. It stands in the state folder, `0600` in a `0700` folder, until the turn that got it has ended, and goes to the same program and the same login as the conversation itself. The host line in the log names numbers only. No earlier conversation is deleted.

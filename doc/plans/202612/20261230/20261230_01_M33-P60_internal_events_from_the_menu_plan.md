# M33-P60 — the internal events are shown from the menu only, and the window says so (2026-12-30)

> Status: in_progress
> Approved: card 63 of the Dashboard, answer A: no shortcut Ctrl+Shift+E; `Internal events` only from the menu; while they are shown the speech bubble says so and a press on it ends them. Not approved with it: another default of the chat view (it stays chat only), a move to `main`, a push to GitHub, a release.
> Motivation: Ctrl+Shift+E is beside Ctrl+E, the files. Pressed by accident it showed every internal line and all tools. The setting `chat only` counts for nothing then, but the button went on saying "chat only", so that nothing told the person what had happened.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | Ctrl+Shift+E does nothing, in the conversation and with a panel open (the files, a new name): it shows no events, opens no files and writes no letter. The line of the menu `More`, group `Show`, stays and names no key | `window/chat/internal_events.rs`, `transcript_host_tests.rs` |
| S02 | While the events are shown the button `chat_verbosity` is lit, has the picture `chat_events` (a solid speech bubble with `[-]` cut out of it) and says `Internal events: shown (click to hide)`; the box under the pointer says what a click does | the same, `icons_tests.rs`, `hovertip_tests.rs` |
| S03 | One press ends the events, also with a panel open. Chat only stays chat only, detail stays detail, and nothing is asked of the host. The second press of a double click belongs to the first and does not go on to the chat view | the same, once for each chat view |
| S04 | The note at turning on says where they are turned off. All new words are there in Korean | `transcript_host_tests.rs`, `hovertip_tests.rs` |

## Left out

- The events are not kept: a window that is opened anew begins without them, as before.
- With the files open in a narrow window or at a large text size the buttons at the right edge give way, the speech bubble too. They are there again when the files are closed.

## Manual inspection

Press Ctrl+Shift+E in a conversation: nothing. Take More, Show, `Internal events`: the speech bubble turns solid. Press it: the conversation is as it was.

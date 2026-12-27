# M33-P15 Report: The Call Tab Is Always There

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #115, main at 327ad75a
- Version: 1.0.1
- Plan: [M33-P15 plan](../../../plans/202612/20261227/20261227_15_M33-P15_the_call_tab_is_always_there_plan.md) (1.0.0)
- Branch: `phase/M33-P15-the-call-tab-is-always-there`
- Release: `lico 0.10.90`

## What there is now

- **One tab `Call`** with a telephone, at the right end of the tab row before the box with the count of sessions. It is there in every conversation and with no call at all; a dot says that a call runs. The tabs of conversations never take its place.
- **A press** opens the call of the conversation in front (the one that runs, else the newest). A conversation without one gets the page that says how to call: write `@` and choose a name.
- **A column at the left** lists the calls and, under them, who is in the open one with what each does. On the page of no call it lists who can be called; a press writes the name into the box.
- **A message with one name** goes to that session from the conversation the person came from; **with two names** the two talk with each other. With no name nothing is sent, the text stays and the window says what is missing.
- **The telephone icon** is the first of the four at the top right (also `More`, `Show`). It hides and shows the tab, and the choice is kept. A call that is opened from a line of a conversation has its tab all the same while it is in front.
- **Where a conversation was compacted** is a line on a band of light green, the same in the dark and the light look, also in the view that shows the conversation only, and also when it happened while another session was answered.
- **What the person writes is seen, whoever writes at the same time.** The host puts the note `[person]` before words of the person that would follow the words of another session or of the host at once, and the window ends the hidden part there. A message of another session in the middle of a turn of the person hides itself only, not the answer. Found by the owner on 2026-12-27 in a session of agy; the text had reached the agent and was answered. Records written before have no such note: there the text is seen with the internal events shown.
- **The line of the keys** at the bottom, and the start screen, say `Ctrl+Q quit`. `Ctrl+A accounts` and `Ctrl+Shift+S send to session` are not named there any more; the keys work as before and stand in the menus.

## Limits

- A call is between two sessions; the room of several is the next phase.
- A window whose right side is narrower than 632 units has no column; there the two buttons to the sessions stand in the title as before.
- The icons of the toolbar are 30 pixels instead of 33 in a window of 1200 pixels while the files are open, because there is one more.

## Checks

- Whole suite on the final state: 1146 tests in 216 files, 1144 passed, 2 failed. Both failed for what they expected and not for the program: the count of the entries of `More` (28 with `Call tab`), and four tabs side by side in a window of 1200 pixels, where the Call tab now takes the place of the last. Both were corrected and pass alone (4 tests and 1 test).
- 77 records of SOLID and the receipts of all components match.

# M33-P11 Report: Calls Between Sessions Can Be Read

- Status: done (2026-12-27)
- Published: 2026-12-27, pull request #111, main at 9e081257
- Version: 1.0.1
- Plan: [M33-P11 plan](../../../plans/202612/20261227/20261227_07_M33-P11_calls_can_be_read_plan.md) (1.0.0)
- Branch: `phase/M33-P11-calls-can-be-read`
- Release: `lico 0.10.86`

## Why they could not be read

- The chat hides the text of a message of another session on purpose and shows one line of it. That line was a link only when it held the number of the call, and the usual line (`[from session ...]`) does not hold it.
- A session that was asked in a call saw nothing of it at all.
- The tab of an open call was drawn in every conversation. Its title was cut to the first of the two names, so that it was taken for a session that followed the owner about.

## What there is now

- A click on the line of a message of another session opens the Call tab of the two, with that message at the top, marked. The line does not hold the number of the message: it is found by the session, the size and the time.
- The reader of a call has the one line too.
- **Calls with other sessions** in the right-click menu of the chat; with several calls it asks which one.
- The tab is called `Call` (`Call 1`, `Call 2` when a session has several open), stands only in the two sessions of the call, and closing it gives back the conversation it was opened from.

- Found on the way: a conversation of a Local LLM on another computer could end the moment it was started (once in 24 runs of its window test; it was seen and not explained in M33-P10). The port of the tunnel is chosen free and is let go for a moment; when another program takes it then, that program answers there, `ssh` ends, and Lico took the answer for its tunnel. It now looks whether its own `ssh` holds the port, and takes another one if not.
- Found on the way: Hang up did not hold when a message of an agent was under way at that moment (allowed before it, written into the call after it): the call was open again. The message is now kept in the call, which stays ended until the person writes.

## Tests

The last whole suite passed: 1146 of 1146. The run before it had five failures: the conversation over ssh told above (corrected, with a unit test that fails without the correction), two unit tests that waited 30 ms for the file system, a count of idle frames that took the row of the memory for the row of the path, and the comparison of two scans, whose bound now leaves room for a busy machine (a defect would add 300 ms, the bound is 250).

## Limits

- Two messages of the same session, of the same size and in the same minute cannot be told apart by the line: the later one is marked.
- The person's own messages in a call have no size in their line: of several in one minute the last is marked.
- A call that was deleted, or a message sent before the call was kept, has no tab to open.

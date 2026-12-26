# M33-P04 Report: Plain Words In Place Of Codes

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #104, main at 2954aeb7
- Version: 1.0.1
- Plan: [M33-P04 plan](../../../plans/202612/20261226/20261226_57_M33-P04_plain_words_plan.md) (1.0.0)
- Branch: `phase/M33-P04-plain-words`
- Release: `lico 0.10.79`

## What there is now

- The window says `That folder is not there any more.` where it said `Cannot read (folder_missing)`, and the sentence takes several rows in the left column instead of being cut.
- The same table answers in the Chats list, the files window, the account screens, the model and effort window, the Dashboard, the Call Room, the browser, a terminal that is not opened, stopping, resuming and sending.
- A lost login or a reached limit is said in words at the bottom: `account: sign in again`, `account: the usage limit is reached`.
- Places that had a better sentence of their own keep it.

## Limits

- A code that the table does not have is said as `Something went wrong (code)`, so that it can be told to somebody who helps.
- The lines that are written into a conversation (`[account issue] authentication_failed`) are part of its record and stay as they are; so do the answers of the command line, which programs read.
- When a folder that is listed already cannot be read again, the old list stays and nothing is said, as before.

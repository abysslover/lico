# M29-P23 Plan: The window opens in one folder

- Status: done
- Version: 1.0.0
- Branch: `phase/M29-P23-one-folder-at-start`
- Base: `main` (`4876fe8`, `lico 0.9.98`)
- Target release: `0.9.99`
- Approved: the owner's chat message of 2026-12-22 with two pictures of his window. The first picture is the window as it opened: the left side lists a folder of another computer, and the strip has two tabs, the one in front a conversation of a project of this machine. The second is the window after a press on the other tab: the first tab is gone. His words: from the start only one folder can be chosen, yet a setting from before stays; closing and opening the window gives the first picture again; this is not intuitive and not understood. And his word of the same day to push and merge without waiting for an approval.

## Problem

Since M29-P19 the strip shows the tabs of the folder the left side lists. A window that opens put two things back independently: the left side at the place it listed last (its way back and forward, kept by the host), and the conversation that was in front last. When the two were of different folders the window opened with a conversation of another folder in front, as a tab among the tabs of the folder on the left; the first press on another tab took it away. Nothing the person did in that window explained it.

## What was found

Read from the owner's running host (read only) and tried in a private host and window (`repro_start.py`, `repro_1.log` in the scratch folder of this phase):

- The host remembered the conversation of a project of this machine as the last one in front, and the place of the left side as the other computer. The window opened with exactly that pair. The same pair was made in a private host with two folders: the window opened with the conversation of the first folder in front and both as tabs, and a press on the tab of the second folder left one tab.
- Why the first picture came back after every closing: the window sent the conversation in front and its folder to the host in one request, and the host takes a folder only when it is a folder of this machine. The folder of a conversation over ssh is none, so the host refused the request whole, and a conversation of another computer was never remembered as the one in front. The next window opened with the older conversation of this machine again.

## Deliverables

1. A window opens in one folder: the one the left side listed last. The conversation that was in front comes back when it is of that folder (or of no folder); otherwise the conversation of that folder that spoke last comes to the front; a folder with no conversation opens with none in front.
2. The window puts no conversation in front before the left side has answered, so a conversation of another folder is not shown for a moment either. A left side that cannot say its folder (an older host, a computer that does not answer) leaves the window as it was: the remembered conversation in front.
3. The left side keeps its place, its page and its way back and forward, as before.
4. The conversation in front is remembered by itself, and its folder after it; a folder of another computer is not sent as a folder of this machine. A folder the host does not take no longer takes the conversation with it.
5. The state the tests read says whether the window still waits for the left side (`tabs.folder.front_waits`).

## Personal data and security

Nothing new is stored or sent. The host's rule for the remembered folder (a folder of this machine that exists) is unchanged; the window stops sending it a folder that is none.

## Out of scope

- A person who goes to another folder on the left while a conversation is in front: that conversation keeps its tab until another one is taken (the rule of M29-P19). Not changed here.
- The order of the tabs and the box of the conversations elsewhere.

## Checked by

| Criterion | Checked by |
|---|---|
| Which conversation a window opens with, for a folder, for no folder word, for a folder with none | `folder_tabs_tests.rs` (unit test of `front_at_start`) |
| The conversation waits for the answer of the left side, and a person who went somewhere meanwhile is left there | `folder_tabs_tests.rs` |
| A real window opened three times: a conversation of the folder on the left in front and no tab of another folder; the remembered one again when it is of the folder; none for a folder with no conversation; the left side at its place | `tests/test_workspace_restore.py`, pictures kept |
| A conversation whose folder the host refuses is remembered all the same | `tests/test_workspace_restore.py` (same test) |
| A conversation over ssh is remembered, its folder is not written as a folder of this machine, and the next window opens with it, on that computer, as the one tab | `tests/test_local_ssh_window.py`, picture kept |
| Both tests are red on the code before | `red_without_the_change.log`, `red_remember_in_one_request.log` |
| The limits of the suite hold | `suite run --changed --receipts` |

## Progress

- [x] S1 the cause, read from the running host and reproduced in a private one
- [x] S2 the start of the window and the remembering
- [x] S3 unit tests, the two tests with a real window, the red runs
- [x] S4 version, documents, receipts, gate, report

# M29-P19 Plan: The strip shows the tabs of the folder

- Status: done
- Version: 1.0.0
- Branch: `phase/M29-P19-tabs-of-the-folder`
- Base: `main` (`432c692`, `lico 0.9.94`)
- Target release: `0.9.95`
- Approved: the owner's chat message of 2026-12-22 (the biggest problem now: the tabs of other work places are all shown together; once the folder is decided, the sessions that belong to it are to be shown, the browser tabs and the terminals included, where a terminal opened there may stand in another folder inside; today sessions that have nothing to do with it stay open beside them), and his message of the same day to push and merge without waiting for an approval.

## Problem

The strip of tabs shows every open conversation, every browser tab and every terminal of the host, whatever folder the person works in. With a few projects open the strip is a row of tabs that have nothing to do with the folder on the left side, and the person cannot tell which belong to the work at hand.

## What was found

- The left side already decides where things start: a new session, a terminal and the Dashboard take its folder. A conversation that comes to the front already takes the left side to its folder. So "the folder of the left side" is the one place the window has for "where the person is".
- One project is one git root (one Bot, one Dashboard: the board's notion). A person who walks into a sub-folder of the project on the left side is still in that project, so the tabs are told by the root of the project, not by the exact folder.
- The window reads no disk for its tabs and must not start to: the host knows the folders, so the host says the word and the window compares two words.
- A terminal and a browser tab have no folder of their own to tell them by: the shell goes where the person takes it, a page is in no folder. Only the one that opens the tab knows where it stood.
- A session of another folder that waits for an approval would wait unseen once its tab is not drawn.
- A plain folder (no repository at or above it) is its own project, so a conversation in it is not drawn when the left side walks into one of its sub-folders, unless it is in front. A rule "at or below the folder" would draw a conversation started in the home folder in every project, which is the complaint.
- A session of no folder (a Bot of the Bots place, a chat with a local model) has no place on the left side that a person could go to: the Directories tab has no row for it. Its tab also carries the switch that slides it into the folder on the left (M25-P37), which only works while the person stands in that folder and sees the tab. A first build that drew such a tab only "in the place of no folder" was tried against the window tests and given up for these two reasons (67 of 898 tests failed, among them every test of the switch).

## Deliverables

1. The host says, in one word (`workspace`), the folder a tab belongs to: nothing for a session in no folder (the place of the Bots), the root of the project for a folder of this machine (the nearest folder at or above it that holds `.git`, else the folder itself), `HOST:` for every folder of another machine (the machine is one place). It says it on every status line of a session (of the repository a worktree was made from, else of the session's folder), in the answer of `folder.list`, and on every line of a terminal and of a browser tab.
2. A terminal and a browser tab belong to the folder in which they were opened: `terminal.open`, `browser.open` and `browser.reopen` take `workspace` from the one that opens the tab, and the host keeps it beside the tab for as long as the tab lives. A tab an agent opens with its tool `pane` belongs to the folder of that agent's session. The terminals and the browser themselves are not changed.
3. The window draws, in the strip, the tabs whose word is the word of the folder the left side lists: conversations, browser tabs and terminals. Two kinds of tab are drawn whatever the folder: the tab in front, so the conversation the person looks at never loses its tab, and a tab of no folder, which is of every folder. The list of the left pane without the strip is as before.
4. A change of folder on the left side changes the strip at once; a conversation of a folder that comes to the front takes the left side to its folder (as before), so a press on a card of the Chats tab or a line of the Bots tab shows that folder's tabs.
5. Nothing waits unseen: when conversations of other folders wait for the person, a small box at the right end of the strip says how many (those that ask for an approval first), and a press goes to the first of them.
6. An older host that says no `workspace` gets the strip as it was: every tab.
7. The manual, the change log and the protocol notes say it.

## Personal data and security

`workspace` is derived from what the caller can already read: the folder of a session is on its status line (`cwd`), the folder listed is in the answer of `folder.list` (`cwd`). The word a caller sends with an open is kept and said back, nothing is done with it on the disk; it is refused when it is longer than a path with the name of a machine or holds a control character. The host looks for `.git` at and above a folder it was already asked about (a session's folder, a listed folder) and nowhere else. No new operation; an agent's tool gets the word from the host, never from the agent.

## Out of scope

- Whether a tab of no folder is drawn in every folder (as built) or only while a conversation of no folder is in front: a card for the owner.
- A setting that shows the tabs of every folder again (not asked; the list of the left pane and the Chats tab show every conversation).
- The tabs of a Call Room: they are of several sessions and stay drawn everywhere.
- A linked git worktree walked into on the left side is its own root (its `.git` is a file there); a session made in a worktree by Lico belongs to the repository it was made from.
- Folders of another machine are not told apart: the tabs of that machine are drawn whatever folder of it the left side lists. A session is given its folder there as it was written (`~/work`) and the left side lists the folder as that machine resolved it, so the two could not be compared without asking the machine for every status line.
- `lico browser open` on the command line says no folder, so that tab is of no folder and is drawn in every folder.
- A session made by someone else (the command line, an agent's tool, the socket) in another folder is no tab until the left side goes there or it asks for the person (the box).

## Checked by

| Criterion | Checked by |
|---|---|
| The word of a folder: root of the project, another machine, no folder, a folder that is not there, a repository made since | `src/host/hostd/src/workspace_tests.rs` |
| The status line, `folder.list`, the lines of terminals and browser tabs say it; an open keeps it; a closed tab is forgotten; a bad word is refused | `src/host/hostd/src/workspace_tests.rs`, `tests/test_folders.py` (real host) |
| Which tab is drawn for which folder, the tab in front, the tab of no folder, an older host, the list without a strip | `src/host/gui/src/gui/folder_tabs_tests.rs` |
| Conversations elsewhere are counted, approvals first | `src/host/gui/src/gui/folder_tabs_tests.rs` |
| With a real host and window: two folders with their conversations, a terminal and a browser tab; the strip of each folder; the box and the press on it | `tests/test_tab_place.py`, pictures kept in the scratch folder |
| The limits of the suite hold | `suite run --changed --receipts` |

## Progress

- [x] S1 the host: the word, the status line, `folder.list`, the tabs of terminals and browser, their tests
- [x] S2 the window: the strip of the folder, the box of conversations elsewhere, the unit tests and the test with a real window
- [x] S3 version, documents, receipts, gate, report

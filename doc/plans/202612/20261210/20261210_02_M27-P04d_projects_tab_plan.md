# M27-P04d Plan: The Projects Tab (A Navigator Of Work Directories In The Left Side)

- Status: draft (2026-12-10; written from the owner's chat words of the same day; no code; the prefix `phase/M27-P04d-` is not given; it is built after P04c, which gives it the board)
- Version: 1.0.0
- Branch: `doc/M27-P04c-plan` (the plans travel together; local, not pushed)
- Follows: [P04c](20261210_01_M27-P04c_board_ui_plan.md) 1.2.0 (the board and its list contract), [P04](../20261209/20261209_01_M27-P04_project_window_plan.md) (a directory is a project), M25-P34 and P35 (the chats of the programs' own files, the index of 100,000 records)
- Version of the program: not fixed; the next free patch when it is built
- Waits on: P04c, the owner's reading of the texts, the owner's word for the prefix

## The owner's words (2026-12-10, in the chat)

The overview of all projects is **not one merged page**. The project is **the directory that was last worked in**, so the left side gets a **Projects icon (tab)** with the **same board look** and the **accordion**: each row is a **directory path**; a click opens, as many as the space allows, the **conversation sessions that were held there**, each of which **goes straight to that session when clicked**. It is a **navigator**: **Chats** stays the plain **list in time order**; **Projects** keeps that same time order but **groups it under the directory** and lets the person go back to the work that was done just before; **Directories** is used to **look for a new work directory** (a new project).

## What this phase is for

A person who comes back to the machine sees the directories they worked in, the one they used last on top, and gets back into the right conversation with two clicks (the directory, then the conversation) and no search.

## Decisions (the lead's reading; the owner may change any)

| # | Decision | Why |
|---|---|---|
| D1 | **The left side has four tabs: Directories, Chats, Projects, Bots** (the order is the owner's to change). Projects has its own icon, as the other tabs have. | the owner's words |
| D2 | **A row is one directory**: its path (shortened from the left when long, the whole path in the accordion), how many conversations it holds and when the last one was held. The rows are in the time order of Chats: a directory stands where its newest conversation stands. | Chats' order, grouped |
| D3 | **A click on the path opens the accordion** under it: the conversations of that directory, newest first, each line as a line of Chats (the program's picture, the title, the age); **as many as the height allows**, then `More` for the rest. A click on a conversation goes to it as a click in Chats does (`chats_activate`); a live session is brought forward. One directory is open at a time. | the owner's words |
| D4 | **A directory is a project** (as P04): the same row has a small `Dashboard` button that opens that directory's Dashboard, so the navigator also goes to the cards. | the Dashboard belongs to the directory |
| D5 | **Chats and Directories do not change**: Chats is the time list, Directories is where a new work directory is looked for. | the owner's words |
| D6 | **The backend is the contract of P04c** (B1 to B4): the host answers the list of directories (path, count, newest time) with a cursor, and the conversations of one directory with a cursor; the window sends the revision it saw and is told of a change (B4). The directory and the newest time come from the index of the chats that the host already keeps (to be checked in S0: that the index holds the folder of each conversation for all three programs, also the compressed Codex records of P34). | one place does the grouping; the window holds a page |

## Steps (each ends green, one commit)

- **S0** this plan; the owner's word for the prefix; **the check that the chats index gives the folder of every conversation** and **the measure** of the grouped list (100,000 records: the first page, the next, the accordion of one directory).
- **S1** the host: the grouped list and the conversations of a directory under the contract, with the revision; tests and a hand mutation.
- **S2** the window: the fourth tab, its icon, the board of directories and the accordion of conversations on the painter of P04c; the click that goes to a conversation.
- **S3** the pictures for the owner, the measure, the report, the version, the release binary relinked.

## The texts of the window (word for word)

Tab: `Projects`. Column names: `Directory  Chats  Last`. Accordion: the lines of Chats; `More` and `Back` as in the board. A directory with no conversation left: `Nothing was held here yet.`. Row button: `Dashboard`. Empty tab: `No work directory yet. Open one in Directories.`

## Acceptance

- The Projects tab lists the directories in the time order of Chats, the newest on top, and a click on a directory opens its conversations under it with no change of screen.
- A click on a conversation opens it exactly as a click in Chats does (a live session comes forward; a recorded one opens as now).
- Chats and Directories behave as before (their tests pass unchanged).
- The grouped first page at 100,000 records in 50 ms or less; an idle tab wakes nothing.

## Personal data and security

No new data; the paths and titles are what Chats already shows, cleaned by the host as now.

## Risks, said to the owner

- The same conversation may be held in a folder that was moved or deleted: its row says the folder is gone and still opens the conversation.
- A worktree is a directory of its own in the index: the lead groups it under its repository (as the Directories tab does), which the owner may change.

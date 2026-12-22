# M29-P17 Plan: A tab keeps its place

- Status: done (published 2026-12-22 as pull request #35; `main` at `93f1973`)
- Version: 1.0.2
- Branch: `phase/M29-P17-tabs-keep-their-place`
- Base: `main` (`a59c5ad`, `lico 0.9.92`)
- Target release: `0.9.93`
- Approved: the owner's answer of 2026-12-12 to the card OD-227 (the place of a tab is fixed in the order of opening, only the pin of a Bot may go to the front, dragging a tab if possible, so that nothing changes by itself), and the owner's chat message of 2026-12-22 (push and merge without waiting for an approval, and go on).

## Problem

The tab strip is ordered by what the sessions do: the running ones first, and among them the one that spoke last. Every answer of any session can therefore move every tab. A person who reaches for the third tab finds another one there, and `Alt+3` opens a different session from one minute to the next. The owner said on 2026-12-12 that the place of a tab is to be fixed.

## What was found

- The host keeps its sessions in one list in the order in which they were made. `status` answers in that order, `sessions.json` is written in it and read back in it after a restart. The order the owner asks for is already there; the window sorts it away.
- A tab is opened again in five places of the host and in three of the window, and two of the window's ways tell the host nothing until the person types. A rule "a tab opened again takes the last place" needs the host to be told of every opening, and an operation of the host that changes the order of its list. That operation is the one dragging a tab needs. It belongs to the next phase.

## Deliverables

1. The window: the tabs stand in the order of the host's list. The pinned Bots stay the first tabs, the newest pin first. Nothing else moves a tab: not an answer, not the end of a session, not a state.
2. The list of the sessions (shown when the tab strip is not) keeps the same order, lines and headings, so that the number before a line is the number of its tab.
3. A tab that is closed and opened again comes back to its own place (the order of opening of its session).
4. The tests that pinned the order by activity say the new rule; the test rig's words about why a place is read from the settled window are brought up to date. The rule of the rig stays: a place still changes when a tab is opened, closed or pinned.
5. The record of the publication of M29-P05..P16 (pull request #34) in the tracked documents that still said the work was held.

Added while working (1.0.1), found by the first gate run:

6. Two tests that this change does not touch failed and were mended: `tests/test_times_follow_the_screen.py` flung the wheel once and counted on the speed of the build for how far it went, and `tests/test_ssh_sessions_and_files.py` read the header before the window had the list that names the new session. The causes and the measures are in the report.

## Personal data and security

Nothing is read or written that was not before. No operation of the host changes; the order was already said by `status` and kept in `sessions.json`.

## Out of scope

- Moving a tab by dragging it, and where a tab that is opened again should stand if not at its own place: the next phase (M29-P18), which gives the host an operation that changes the order of its list.
- The order of the cards in `Chats`, of the names after `@` and of the Bots on the left: lists to choose from, not tabs.

## Checked by

| Criterion | Checked by |
|---|---|
| The tabs are in the order of the host's list whatever a session says or does; a closed tab leaves and comes back to its own place | `src/host/gui/src/gui/attn.rs` (unit tests) |
| The pinned Bots are the first tabs, the newest pin first, and a Bot let go returns to its own place | `src/host/gui/src/gui/attn.rs`, `tests/test_bot_switch_window.py` |
| The strip follows the active tab when a pin moves it | `src/host/gui/src/gui/attn.rs` |
| With a real window: a session that speaks keeps its tab where it is, and a press at the settled place reaches it | `tests/test_tab_place.py`, pictures kept in the scratch folder |
| A session that ends, a first prompt and a later prompt move no tab; `Ctrl+Tab` goes on to the first tab after the last | `tests/test_toolbar_and_nav.py` |
| The host says and writes its sessions in the order of opening, also after a restart | `tests/test_recovery.py` |
| The limits of the suite hold | `suite run --changed --receipts` |

## Progress

- [x] S1 the window and its unit tests
- [x] S2 the window tests and the order across a restart
- [x] S3 version, documents, receipts, gate, report

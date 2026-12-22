# M29-P22 Plan: A picture at the front of every tab

- Status: done
- Version: 1.0.0
- Branch: `phase/M29-P22-tab-pictures`
- Base: `main` (`0c248ce`, `lico 0.9.97`)
- Target release: `0.9.98`
- Approved: the owner's chat messages of 2026-12-22. The first: as work after the gate, each tab should show at its very front a small picture of the agent of its session, the terminal and the browser tabs likewise, and for a browser tab the favicon of its page if that is not heavy. The second: if a favicon can be abused, the browser picture stands in its place. And his word of the same day to push and merge without waiting for an approval.

## Problem

A tab said the kind of its session with one letter and a slash before the name (`C/name`, `X/name`, `A/name`, `L/name`, `B/name`), a browser tab with a globe written as a character, a terminal tab with the text of a prompt. A person who reads little has to learn the letters. The cards of Chats and the pictures of New session already show each program as a picture.

## What was found

- The window has the pictures (the spark of Claude, the chevron of agy, the brackets of Codex, the chip of a Local LLM, the robot, the browser, the terminal). They are drawn from rectangles, need no file and no memory of their own, and a terminal tab already drew the picture of an agent that runs in it.
- A favicon is chosen by the page. To show it the window or the host would have to take a picture file from a stranger and decode it (ICO, PNG, SVG and more), and a page could put a picture that looks like one of Lico's own (the spark, a key, a lock) into the strip the person trusts as Lico's. Both are ways of abuse. By the owner's second message no favicon is fetched or drawn.

## Deliverables

1. Every tab of a session begins with a small picture of its kind, where the letter and the slash were: the picture of its program in the colour it has on its card in Chats, the chip for a Local LLM session, the robot for a Bot session (in the Bots place or pinned in a folder). The caption is the name alone.
2. A terminal tab always has a picture: the one of the agent that runs in it, else the one of a terminal. No text says terminal.
3. A browser tab has the picture of a browser where the globe was written; a tab of this machine alone (a local tab) has it in the colour of its bar, where a letter said so.
4. The state the tests read says the picture of every tab by its name and where it was drawn.
5. Component: `lico-gui-terminal 0.0.2`.

## Personal data and security

Nothing is fetched, stored or sent that was not before. No picture of a page is taken: the pictures are the window's own. The favicon was left out for the two ways of abuse named above.

## Out of scope

- The favicon of a page (decided: not shown).
- The tab of a Call Room: it keeps its sign and the two names.
- The size of the pictures of the toolbar and of the cards.

## Checked by

| Criterion | Checked by |
|---|---|
| The picture and its colour for each kind of session; the caption is the name alone | `src/host/gui/src/gui/tabs.rs` (unit test) |
| A terminal tab has the picture of its agent, else of a terminal, and the state says its name | `components/gui-terminal/src/view_tests.rs`, `components/gui-terminal/tests/contract.rs` |
| The caption of a browser tab is the title alone, also for a local tab | `browser_view_tests.rs`, `browser_strip_tests.rs` |
| A real window: three session tabs, a Bot tab among them, a browser tab and a terminal tab each have their picture drawn at the front of the tab | `tests/test_tab_place.py`, picture kept in the scratch folder |
| A real window: a terminal tab has the terminal picture, the agent's while one runs, the terminal's again after | `tests/test_terminal_tab.py` |
| The limits of the suite hold | `suite run --changed --receipts` |

## Progress

- [x] S1 the terminal component and the strip of the window
- [x] S2 the tests brought along and the check with the real window
- [x] S3 component version, version, documents, receipts, gate, report

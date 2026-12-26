# M33-P06 Report: The Language Of The Window

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #106, main at e8236934
- Version: 1.0.1
- Plan: [M33-P06 plan](../../../plans/202612/20261226/20261226_61_M33-P06_language_plan.md) (1.0.0)
- Branch: `phase/M33-P06-language`
- Release: `lico 0.10.81`

## What there is now

- `More > Settings > Language (언어)`: a press changes the words of the window from English to Korean, the next press changes them back. It works at once, and the host keeps it for every window.
- The menus, the buttons, the panels, the notices, the questions and the lines at the bottom are said in the language. The table has about 1550 texts.
- What is not the window's own stays as written: conversations, names, files, addresses, terminals and the text of a decision card.
- Found on the way: when the keys went to the page of the browser, no new frame was asked for, so the bar could go on showing the whole address. It is asked for now.

## Limits

- A text that the table does not have is shown in English.
- The desktop's notifications and the command line stay English.
- A third language is one more table and one more line in `Lang`.
- The words were checked in the real window in a private display, by pictures and by running the window tests with Korean switched on; nobody but the author has read all of the table.

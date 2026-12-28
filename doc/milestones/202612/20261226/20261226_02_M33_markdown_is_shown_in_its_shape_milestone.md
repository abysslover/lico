# M33 - Markdown Is Shown In Its Shape

- Status: in_progress
- Version: 1.0.29
- Project: Lico
- Updated: 2026-12-28
- Follows: M32
- Approved: the owner's message of 2026-12-26: the window that `Open folder` shows becomes a simple files window that opens files with the program of the system, a basic view of Markdown files, each as a milestone and a component of its own
- Next gate: G3 (owner inspection in the installed window)

## Goal

A Markdown file opened in Lico is shown as it is meant to be read: headings, bold and italic words, lists, tables, code and links, and not their signs.

## Done when

1. Headings, bold and italic words, lists, quotes, tables, code blocks and lines between parts are shown in their shape.
2. A link to a file or an address opens as the same link in a conversation does.
3. The text as it is written stays one key or click away.
4. A file that is not well formed is shown as far as it can be and never stops the window.

## Out of scope

- HTML inside Markdown, pictures loaded from the network, formulas, an editor.

## Phases

| Phase | What | What the owner can inspect | Status |
|---|---|---|---|
| M33-P01 | The component `lico-markdown` and the view in the files window | a `.md` file of a project | built (`lico 0.10.76`), the inspection is open |
| M33-P02 | The names in a decision card are links and show their pictures (added by the owner's message of 2026-12-26) | a question that names a picture | built (`lico 0.10.77`), the inspection is open |
| M33-P03 | The line over the input says what a conversation waits for, also after its turn (added by the owner's message of 2026-12-26) | a conversation with a background task | built (`lico 0.10.78`), the inspection is open |
| M33-P04 | The codes of the host are said in plain words (added by the owner's words of 2026-12-26) | a refusal of the host | built (`lico 0.10.79`), the inspection is open |
| M33-P05 | A model or an effort chosen while the agent works is used when the turn ends (added by the owner's words of 2026-12-26) | a turn that runs | built (`lico 0.10.80`), the inspection is open |
| M33-P06 | The words of the window in English or Korean, changed by one press (added by the owner's words of 2026-12-26) | the window's own words | built (`lico 0.10.81`), the inspection is open |
| M33-P07 | Words typed in any new browser tab are searched (added by the owner's words of 2026-12-26) | the tab for this machine | built (`lico 0.10.82`), the inspection is open |
| M33-P08 | Sessions write to each other without a limit, and Hang up holds (added by the owner's words of 2026-12-27) | `calls`, `core` | built (`lico 0.10.83`), the inspection is open |
| M33-P09 | One dialog resets a session: compact, exit, or go on in the same or another program (added by the owner's words of 2026-12-27) | `calls`, `board`, `cli` | built (`lico 0.10.84`), the inspection is open |
| M33-P10 | A program in a terminal tab answers as fast as in an ordinary terminal (added by the owner's words of 2026-12-27) | `gui-terminal`, the window | built (`lico 0.10.85`), the inspection is open |
| M33-P11 | A message of another session opens the call in its own tab, seen only in the two sessions (added by the owner's words of 2026-12-27) | a conversation that another session wrote to | built (`lico 0.10.86`), the inspection is open |
| M33-P12 | `lico` alone opens the window; an agent gets the common commands (added by the owner's words of 2026-12-27) | the command line, the window | built (`lico 0.10.87`), the inspection is open |
| M33-P13 | No permission window in a session that skips prompts: only the Dashboard asks (added by the owner's words of 2026-12-27) | the host | built (`lico 0.10.88`), the inspection is open |
| M33-P14 | The colour says who speaks to whom, and an agent is told who reads what it writes (added by the owner's words of 2026-12-27) | the history, the window, the tools | built (`lico 0.10.89`), the inspection is open |
| M33-P15 | The Call tab is always there, with a telephone icon to hide it; a compaction is a line on light green (added by the owner's words of 2026-12-27) | the tab row, the window | built (`lico 0.10.90`), the inspection is open |
| M33-P16 | Claude may use the person's own Chrome, a page opens there from a browser tab, and every agent knows what "browser" means (added by the owner's words of 2026-12-27) | the window, the tools, the skill | built (`lico 0.10.91`), the inspection is open |
| M33-P17 | A long conversation goes on by itself in an empty context instead of being compacted (the owner's decision card 7 of 2026-12-27) | the host, the settings | built (`lico 0.10.92`), the inspection is open |
| M33-P18 | `lico gui` opens the window as quietly as `lico`, and `--verbose` shows what it does; every text of the person has its mark in the record (added by the owner's words of 2026-12-27) | the command line, a conversation another session writes to | built (`lico 0.10.93`), the inspection is open |
| M33-P19 | The front of the repository: README in 13 languages, a film, the sponsor file and a first release (the owner's instructions of 2026-12-27); what the person writes is always taken and a draft outlives the window; pictures for agy and Codex | the page of the repository, the draft of the release, a session with many messages waiting, a text in the box over a restart, a picture pasted into an agy session | built (`lico 0.10.94`), the inspection is open |
| M33-P20 | The session of a project, opened under its own name by an agent or in the window; an offer of an agent is a question for the Dashboard; a script runs from its name (added by the owner's words of 2026-12-27) | an agent asked to open a project's session, the new-session window, the menu of a `.sh` file | built (`lico 0.10.95`), the inspection is open |
| M33-P21 | The Dashboard shows numbers: the tokens each program used by day, week and month as pictures, the sessions, the search index (the owner's words of 2026-12-27) | the tab `Usage` of the Dashboard | built (`lico 0.10.96`), the inspection is open |
| M33-P22 | An agent reaches a session by the short id that Lico's own headers show, and a Bot of agy asks only for what may write (the owner's words of 2026-12-27) | the tools `send` and `history`, a Bot of agy | built (`lico 0.10.97`), the inspection is open |
| M33-P23 | A conversation that waits for its limit says when the limit comes back (seen by the owner on 2026-12-27) | the state in the header, over the input and in the list | built (`lico 0.10.98`), the inspection is open |
| M33-P24 | A conversation with background work goes on by itself too, without a compaction (card 7, the owner's answer A of 2026-12-27) | the program stays, its conversation is emptied, the end of the work comes to the new one | built (`lico 0.10.99`), the inspection is open |
| M33-P25 | A short README with pictures that move; only the English one stands in the root, `exp` is not in the repository any more (the owner's words of 2026-12-28) | the page of the repository | built (documents only), the inspection is open |
| M33-P26 | From Python to Rust, the first part: the scripts of old measurements and the reference host go, the hostile requests are tests in Rust (the owner's words of 2026-12-28; [plan](../../../plans/202612/20261228/20261228_02_M33-P26_from_python_to_rust_plan.md)) | the tests | built (tests only), the inspection is open |
| M33-P27 | The sign-in page of a command-line tool comes up in the person's own browser, and a session is told of the skills it does not load (met by another session on 2026-12-28; the owner had it passed on) | `lico browser own URL`, the end of `lico skill list` | built (no new version number: 0.11.0 is kept for Windows), the inspection is open |
| M33-P28 | The sessions of an account may read the entries of the keyring the person chose for it, for reading alone (card 23, the owner's answer A of 2026-12-28; the first of two steps) | the screen `Keyring` of an account, `lico account keys` | built (no new version number), the inspection is open; the second step (register, renew, check) is next |
| M33-P29 | A key is registered and renewed in the window (card 23, the second of two steps), and a picture named alone in a decision card is found (a report of the owner of 2026-12-28) | `Add or renew a key...` in the screen `Keyring`, `lico account keys ID entries NAME` | built (no new version number), the inspection is open |
| M33-P30 | What a session hands to another is kept in the project it came from (the owner's words of 2026-12-28 and card 27: `.lico/doc/handoffs` is the place, not in git) | long messages, records and histories under `.lico/doc/handoffs/YYYYMM/YYYYMMDD/`, each saying the project and the session it is from | built (no new version number), the inspection is open |
| M33-P31 | A button leads back from every screen (the owner's words of 2026-12-28: a key named `Esc` is not how one finds the way) | `Back` in front of the title of Accounts, New session, Files and the others | built (no new version number), the inspection is open |

## Asked for and not begun

In the order they are to be built; each gets its own phase, branch and install.

| What | The owner's words | What the owner can inspect |
|---|---|---|
| Work in the background goes on while a long conversation gets its empty context | card 7 of 2026-12-27 | a conversation near its limit with a task that runs |
| The Dashboard says what each session sent out of this computer, where that can be seen | 2026-12-27 | the Dashboard |
| A call of more than two agents: who takes part, seen at the left; `@name` reaches anyone from anywhere; a renamed session is still known; what was asked goes along when a conversation goes on | 2026-12-27 | the Call tab |
| Drawings in Markdown, the most used first: character drawings, pictures, `<br>` and folded parts, then Mermaid flowcharts, sequences, states and tables of data | 2026-12-27 | a `.md` file of a project |
| An arrow back and a cross in every screen that only `Esc` leaves | 2026-12-27 | the panels |
| A smaller peak of memory, fewer and shorter tests; Python tests become Rust tests that catch the same faults (card 6) | 2026-12-27 | the measured numbers |

Windows is a milestone of its own: [M34](../20261227/20261227_01_M34_lico_on_windows_milestone.md).

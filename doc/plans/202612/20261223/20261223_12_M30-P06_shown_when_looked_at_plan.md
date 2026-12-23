# M30-P06 Plan: A chat kept on another computer is shown when its tab is looked at

- Status: done (2026-12-23, `0.10.5`; [report](../../../reports/202612/20261223/20261223_13_M30-P06_shown_when_looked_at_report.md))
- Version: 1.0.1
- Branch: `phase/M30-P06-shown-when-looked-at`
- Base: `main` (`8a91191`, `lico 0.10.4`)
- Target release: `0.10.5`
- Approved: the owner's word of 2026-12-23, after the close of M30: go on as recommended, improve what was not done and the limits, then go to the next step

## Problem

A Local LLM chat over ssh is kept in the home of the computer where its work is done (M30-P01), and no file of this computer holds a line of it (M30-P02). After the host is started again, the tab of such a chat shows one line: where the conversation is, and that it is shown again when the person types or presses Ctrl+R. That was written as a limit when M30 closed: a person who opens the tab to READ what was said sees nothing of it, and has to know a key or to say something to the model first.

## What is built

1. **A look that holds nothing.** The record component gets a third way to reach a record on the other computer: `look`. It reads the record as it is, takes no lock, and makes and changes nothing there. Whoever holds the record writes on, and nobody is kept from holding it. (`hold` and `open` take the lock for as long as the conversation is open.)
2. **The tab that is looked at shows the conversation.** When a view of such a session is asked for (the window attaches one for the tab in front, `view.attach`; a program that follows a session asks with `subscribe`) and the conversation is not on the screen, the host reads the record there on a thread of its own and shows it whole, with the times the record says, before the person types. The session is not started for it and the model is asked nothing.
3. **Nothing is shown twice, nothing is missed.** The host remembers how many messages the look showed. When the conversation goes on, the start holds the record and reads it again: what another computer said since the look is shown then, and only that. The model is sent the whole conversation, as before.
4. **A look that fails says why once.** The other computer does not answer, the record is no longer there, or it is not a plain file of the person: one line in the tab. Looking again tries again and says nothing more; typing or Ctrl+R works as before.
5. **A record an earlier Lico kept on this computer** (a session that was never told the name of a record there, and has none there): the look shows it from here and moves nothing. The start moves it, as before.
6. The line of the tab after a restart now says: `[this conversation is kept on HOST: what was said is read from there when this tab is opened]`.

## Why a look without the lock

A look that held the record would keep a second computer of the person from opening the conversation for as long as the tab is in front, which is the reverse of what the record there is for. Without the lock, what is read while its holder writes may end in half a line: that end is cut in the copy in memory (the record component does this for every record it opens), and the start reads the record again while it holds it.

## Personal data and security

- The look runs the same script on the other computer as `hold` and `open`, with the same checks before a byte is read: the folder and the file are the person's own, closed to others, and plain files. It opens the record for reading only.
- Nothing new is written on this computer: the lines stay in memory, as M30-P02 made them.
- Nothing is written, made or removed on the other computer by a look.

## Out of scope

- Lines of tool calls and notices of the host are not in the record as sayings and are not shown again (a stated limit of M30).
- A tab that is in front while another computer writes does not follow the record as it grows: the look reads once, and the start shows the rest.

## Checked by

| Criterion | Checked by |
|---|---|
| A look reads the record while another holds it, holds nothing itself, makes nothing | `components/ssh/src/ssh_record_tests.rs` |
| After a restart a look shows the conversation whole, in order, the session not started, the model asked nothing, the record unchanged and free | `src/host/hostd/src/local/kept_lines_tests.rs` |
| A later start shows nothing twice and the model is sent the whole conversation | the same tests |
| What another computer said after the look is shown by the start, and only that | the same tests |
| A computer that does not answer is said once; a look after it answers shows the conversation | the same tests |
| A record that is gone is said; an earlier record of this computer is shown from here and not moved by a look | the same tests |
| The real window: after a restart of the host a click on the tab shows what was said, nothing typed; a second Lico opens the chat that was only looked at | `tests/test_local_ssh_window.py` |
| The same over a real `ssh` to the shared server with the model server that runs there, and nothing left there | `measure_e2e_p06.py` in the scratch folder |
| Red runs: each rule taken away fails its test | kept in the scratch folder |
| The limits of the suite hold | `suite run --changed --receipts` |

## Manual inspection

What the owner can look at: a Local LLM chat on another computer, Lico closed and its host ended, Lico started again, a click on the tab of the chat. What was said is there after a moment, and nothing was typed.

## Progress

- [x] S1 `look` of the record component and its test
- [x] S2 the host: the look of a tab, what a start shows after it, the tests
- [x] S3 the real window, red runs, the real measure
- [x] S4 the guide, the changelog, the milestone note, `PLAN.md`, version `0.10.5`, gate, report

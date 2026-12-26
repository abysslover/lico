# M31-P07y Report: Every effort, the list of a slash, and the way back to the newest words

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #87, main at 9fd1df0e
- Version: 1.0.1
- Plan: [M31-P07y plan](../../../plans/202612/20261226/20261226_21_M31-P07y_every_effort_and_the_list_of_a_slash_plan.md) (1.0.0)
- Branch: `phase/M31-P07y-effort-slash-and-bottom`
- Verdict: pending (the owner's try)

## What a person sees

- However far up they read, `End`, the wheel at the bottom or the button `Newest words (End)` shows the end at once, from the window's own memory.
- Claude has the effort `max` and the switch Ultracode; Codex has `max` and `ultra`. The effort is shown also when none was chosen, and a choice holds over a restart. A new Codex session can begin with a model and an effort.
- `/` at the start of what is written lists the commands and skills of the program of that conversation. Enter, Tab or a click writes the name; nothing is sent by it.
- An answer to another session is not lost when the person writes in the middle of it. The chat view has one line for such a turn, says when a turn was stopped and counts the steps of a turn that works. The tool `history` reads further back with `before`.

## The review

One agent that had not seen the work read the whole change: 12 findings, all of them right, all fixed, 11 with a test.

- **Whose question a turn answers (4).** The host kept the questions of other sessions and the turns in two lists that could drift apart. After a stopped turn, or after words of the person, an answer meant for the person could go to another session, or a question got the answer of another one. Each turn now holds the question it took.
- **The window (4).** A page of older lines that came late, after the end was back, was put above the newest lines and left out what lay between without a word; the reply now says what it answers. In the list of `/`, Enter on a name written whole could take a longer one, the mark stayed on a line of the word before, and two drafts that both begin with `/` showed the names of one conversation only.
- **The choice for Codex (4).** A renewed conversation lost its model. A model chosen while no program ran took back an effort that it takes. An effort that was taken back stayed in force in the program. A new session was refused when the program had not said in time what it has.

## Not proven

- The programs themselves were measured with a stand-in for the model (Claude Code 2.1.358, Codex 0.180.0). Codex and agy in the window were tried with the simulators.
- That the program answers the person first in the middle of long work is an instruction to it (since 0.10.60), not something the host can force.
- A turn that Claude begins by itself, at the end of a task in the background, still takes the place of a question that waits at that moment. It was so before.
- Not part of this version: words shown while they are being written, and telling the session that asked that a turn was stopped.

## Test

- The first whole run had 962 tests in 196 files: 957 passed, 5 failed. Four showed a fault of the window: a page more than needed was read when the wheel went on while one was on its way; the effort of the program pushed the account out of the strip below the conversation; the strip said the level of an agy model twice; a list of chats that was asked for before a deletion named the deleted session as open. All four are fixed. One test counted the rows without the new line about older words and was brought up to it.
- The second run: the same 962 tests in 196 files, all passed, in 208 seconds; 27 more parts kept their receipts. Every receipt matches its inputs.

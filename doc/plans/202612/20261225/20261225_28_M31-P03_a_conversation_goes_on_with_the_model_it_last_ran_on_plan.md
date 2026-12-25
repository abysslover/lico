# M31-P03 Plan: A Conversation Goes On With The Model It Last Ran On

- Status: done
- Version: 1.0.1
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P03-model-of-a-conversation`
- Approved: the milestone (the owner's words of 2026-12-25) and his standing word to go on
- Updated: 2026-12-25

## Why

A conversation that Lico takes over is started with `--resume` and no model, so the program takes the default of the home it runs in. The homes differ: the trial of 2026-12-25 found `sonnet` in the person's own home and `opus` in the profile of the other program. A conversation that ran on one model went on with another, and nothing said so.

## What is built

- `components/chats/src/chats/model.rs` (new, private to the component): the model of the last answer in a Claude Code record, read backwards from the end in pieces of 256 KiB, at most 16 MiB. Only an answer of the conversation itself counts (not one of a sub-agent in the same record, not a line the program made up), and only a name that can be given to the program.
- `chats::model_of` (public): the record of a conversation in the home of an account, then the above.
- `claude.rs` (the start of the Claude program): a session that takes a conversation up again with no model chosen gives the program the model of the record. The choice of the session stays none, so the new-session screen offers again only what the person chose, and the same holds at every later start of that session (after a restart of the host too).
- The selection (`src/lico_measure/inside.py`): a change of a component that only adds to what other crates can name is the same to every module that was a user before, so it runs the component's tests and the tests of its area, as a change inside does. A line that was shown and is gone or is another still asks every user. With the lookup placed in `claude.rs` and not in `new_session.rs` (which most modules of the host use) this change selects 40 test files, where the first form of it selected 193.

Codex is not in this phase: its program is given a model with each turn, not at the start, and what it does at a resume is not measured yet (M31-P07 measures Codex).

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | `model.rs` and `chats::model_of` | the unit test of the file |
| S2 | `claude.rs`; the selection of a change that only adds | the end-to-end test; `tests/test_selection_inside.py` |
| S3 | End-to-end test: the model of the last answer, a chosen model, a record that names none, a conversation of the own home | `tests/test_running_elsewhere.py` |
| S4 | Version `0.10.29`, `lico-chats 0.0.6`, CHANGELOG, the manual, the component's specification, report | the gate, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | The program is started with the model of the last answer of the conversation; a line the program made up, a sub-agent's answer, a name that reads as an option and a line cut short do not count | the unit test, the end-to-end test |
| 2 | A model the person chose stays, and is what the new-session screen offers again; a model read from a record is not offered again | the end-to-end test |
| 3 | A record that names no model: no model is given | the end-to-end test |
| 4 | A conversation of the person's own home, named with no account, takes its model too | the end-to-end test |
| 5 | The choice of the session (`session.choices`) stays what the person chose | the end-to-end test |
| 7 | A new public function of a component selects the component's tests and the tests of its area; a public line taken away or changed selects as before | `tests/test_selection_inside.py` |
| 6 | No file over 800 lines, suite budget unchanged, receipts match | the gate |

## Personal data and security

- The record is a file of the person's own conversation that Lico already lists and shows; one more value of it is read, the name of a model. It is given to the program at its start and kept nowhere.
- The name is given to the program as an argument: it is taken only when it is made of letters, digits, `.`, `_` and `-`, begins with a letter or digit and is at most 60 long, so it can never read as an option. The record is opened without following a link.

## Manual inspection

In the installed program: a Claude conversation that ran on a model other than the default of the home is continued from the chat list, and the strip names that model. Owed until the owner starts Lico again, with the inspections of M31-P01 to M31-P02a.

## Progress

- [x] S1
- [x] S2
- [x] S3
- [x] S4

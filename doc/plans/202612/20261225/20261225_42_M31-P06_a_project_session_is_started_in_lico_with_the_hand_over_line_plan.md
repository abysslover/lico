# M31-P06 Plan: A Project Session Is Started In Lico With The Hand-over Line

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P06-a-project-session-started-in-lico`
- Approved: OD-245, A (2026-12-25): a separate small command in the owner's tools repository, a new file with tests against a fake `lico`; the launcher file, its changes that are not committed and the Orca path are not touched
- Updated: 2026-12-25

## Why

The owner starts a project session with one command of his tools repository: it finds the project and its earlier conversation, opens a tab of the other terminal program with the chosen agent and gives it the hand-over line (the name of the project, its folder, the documents that are there, the last turns of the earlier conversation). Lico lacked nothing for this (a session is made with a name in a folder, a text is sent to it), only the command that does it in Lico.

## What is built, and where

Nothing in this repository changes. In the owner's tools repository, one new file and its test:

- the command resolves the project and the earlier conversation with the launcher's own functions, so the name of the session and the hand-over line are the ones he has today;
- it asks Lico three things: `lico status` (is there a session of that name already), `lico session create --kind PROGRAM --cwd FOLDER --name NAME [--model] [--effort] [--account] [--mode] [--resume ID]`, and `lico session send ID -` with the hand-over line on standard input;
- with the option to go on with the earlier conversation of the same program, the session is made with `--resume ID` and the only text sent is the person's own prompt, when one is given;
- a name the host already lists starts nothing and ends with 3; nothing is closed, moved or typed into another session.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The command and its test | 6 tests against a fake `lico` (a script that writes down what it is asked) |
| S02 | The command against a real host of Lico that is private, with the simulator of `agy acp` as its agy | the session of the host, the first turn the program got, a second run |
| S03 | The documents of this milestone | the document guards |

## Personal data & security

The command prints the id of the session and the length of the text, never the text; what it shows of the hand-over line in a dry run goes through the launcher's own scrubbing of keys. Under a test runner the default `lico` is refused, so a test cannot reach a real host.

## Manual inspection

The owner's own first use: from a folder of a project, the command with the program he wants; the session is in the window under the name of the project and its first turn is the hand-over line.

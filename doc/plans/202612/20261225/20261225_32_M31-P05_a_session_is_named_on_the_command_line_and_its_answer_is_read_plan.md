# M31-P05 Plan: A Session Is Named On The Command Line And Its Answer Is Read

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P05-a-session-is-named-on-the-command-line`
- Approved: the milestone (the owner's words of 2026-12-25) and his standing word to go on
- Updated: 2026-12-25

## Why

The host already carries a text from one session to another and writes the header that says who sent it (`transfer.send`). The command line reached it only with the full ids of both sessions, and it could not wait for the answer of a text sent that way. A program that wants to ask another session had to know a 17-character id and then read the other session's record itself.

## What is built

All of it is in the component `lico-cli`; the host and its requests are as they were.

- `session_name` (new, private): a session is named by its id, by its name, or by the first 7 or more characters of its id (what a header shows). The id wins over a name, a name over a part of an id. A name that two sessions have is refused with their ids.
- `session send`: the receiver and `--from` take such a word. The names are read from `status`, and only when a word is not an id, so a command that names ids asks what it asked before.
- `session send ... --from ID2 --wait [--timeout S]`: the answer of the turn the text starts is printed, as `--wait` prints it for a plain input.
- `tests/testmap.toml`: `lico-cli` gets its line in `[component_areas]` (`cli`, `host_tools`).

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | `session_name`, the two uses of it, `--from` with `--wait` | the unit tests of `lico-cli` |
| S2 | End-to-end: a Claude session and a Codex session ask each other by name | `tests/test_transfer.py` |
| S3 | Version `0.10.31`, `lico-cli 0.0.7`, CHANGELOG, the manual, the usage text, the specification, report | the gate, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | A Claude session asks a Codex session by name and the command prints the answer; the Codex program received the text under the header that names the sender | the end-to-end test |
| 2 | The same the other way, the receiver named by the part of its id the header showed | the end-to-end test |
| 3 | A name of two sessions, and a name of none, send nothing and end with 2; the first lists the ids | the end-to-end test, the unit test |
| 4 | A command that names ids behaves as before | the tests of `tests/test_transfer.py` that were there |
| 5 | No file over 800 lines, suite budget unchanged, receipts match | the gate |

## Personal data and security

- Nothing new reaches a program. The command asks the host what a person at the socket could already ask (`status`), and the socket is the person's alone.
- A session bound to an account of Lico is given no way to the host and stays so: this command does not work there.
- The header is still written by the host from the id of the sender, never from the text.

## Manual inspection

In the installed program: in a session of one program, `lico session send NAME --from "$LICO_SESSION" --wait "say one word"` with the name of a session of another program prints that session's answer, and the other tab shows the line under the header. Owed until the owner starts Lico again.

## Progress

- [x] S1
- [x] S2
- [x] S3

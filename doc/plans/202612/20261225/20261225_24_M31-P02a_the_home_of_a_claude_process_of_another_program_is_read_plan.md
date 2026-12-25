# M31-P02a Plan: The Home Of A Claude Process Of Another Program Is Read

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P02a-home-of-a-process`
- Approved: OD-243, answer A (2026-12-25 13:30)
- Updated: 2026-12-25

## Why

M31-P02 reads Claude Code's own record of each of its processes, and so knows which conversation a process holds. It reads the records of the home that keeps the conversation. A Claude Code of another program may use a home of its own that shares the conversations by a link and keeps its records apart (the Claude sessions of Orca do). Of such a process Lico knew only its folder, so two things stayed:

1. While it runs in a folder, every conversation of that folder written in the last 180 seconds, or after that process started, is refused. A session ended a moment ago in the same folder cannot be continued in Lico.
2. A conversation older than the process that the process took up again with `/resume` is listed free, though the process holds it: no command line and no write says so.

Which home a process uses is written only in the environment it was started with. Reading that is a new kind of reading; the owner allowed it with its bounds (OD-243, A).

## What is read, and what is not

| | |
|---|---|
| Of which process | a `claude` process of the same user, not started by this host, that runs in the folder of the chat being judged and has no record in the chat's own home |
| What | the values of two names of its environment: `CLAUDE_CONFIG_DIR`, else `HOME` (then `.claude` under it) |
| How | the environment is read in pieces of 4 KiB into one buffer; only the bytes of those two values are copied out of it; at most 4 MiB, a value of at most 4,096 bytes |
| Kept | the home, in memory, while that process is in the process list (a process keeps the environment it was started with, so each is asked once) |
| Written | nothing: no log, no record, no answer of the host holds a value or the home |
| Then | one file of that home is opened, the record of that very process (`sessions/<pid>.json`), and it counts only when it names the same number and the same start |

Not approved, and not done: the environment of any other process, any other name of it kept or shown, a value written anywhere, anything sent to a running process of another program.

The cautious side stays the default: an environment or a record that cannot be read, a name that is there and names no absolute path, a process that ended while it was asked: each leaves the process told by its folder, as before.

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | `held.rs`: `home_in` (the two names out of an environment), `home_of` (of a running process), `of_process` (the one record of a process in a home) | the unit test of the file: names that only look alike, the first entry counts, an entry across two reads, too long, not absolute; a record of another start, of another process, counted elsewhere |
| S2 | `live.rs`: a Claude process in the folder of a chat with no record in the chat's home is asked once for all the items of a listing; its home is kept while it runs | the end-to-end test |
| S3 | End-to-end test with a fake `claude` that is given another home and a value of another name; red against `lico 0.10.26` | `tests/test_running_elsewhere.py`, the red run |
| S4 | The real Claude Code in a profile home that shares the conversations by a link, before and after | the two logs of the measure |
| S5 | Version `0.10.27`, `lico-chats 0.0.5`, CHANGELOG, the manual, the position text of the README, the component's specification, report | the gate, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | A fake `claude` in the folder whose record is in the home its environment names: the conversation the record names is `process_has_session`, the other conversation of the folder written seconds ago is free and resumes | the end-to-end test |
| 2 | With no record of it there, and after its record is gone, the folder rule holds as before (`process_in_folder`) | the same test |
| 3 | An old conversation the record names is held (`process_has_session`) | the same test |
| 4 | A record of another process in that home says nothing of this one | the same test, the unit test |
| 5 | No file of the host (state, log) holds the value of another name, or the home | the same test (a made-up value of another name in the environment of the fake) |
| 6 | The test fails against `lico 0.10.26` | the red run |
| 7 | With the real Claude Code in a profile home: before, the conversation left by `/clear` stays refused; after, it is free | the measure |
| 8 | No file over 800 lines, suite budget unchanged, receipts match | the gate |

## Personal data and security

- The bounds of OD-243 are the table above; the manual, the CHANGELOG and the position text of the README state them.
- A process of the same user could show Lico a home of its choosing. From that home one file is read, by a fixed name under `sessions`, never through a link, at most 64 KiB, and only the conversation's number is taken from it when it names that very process. The worst such a process can do is free or hold a conversation of its own folder in Lico's list, which a process of the same user can do in simpler ways.
- No test reads the environment of a process the test did not start; the fake is given made-up values.
- The measure with the real program ran in a private home with a made-up key and an address of this machine that nothing answers; no home, sign-in or conversation of the owner was used, and no running session of his was touched.

## Manual inspection

What: in the installed program, with a Claude session of Orca running in a folder: a throwaway conversation made and ended in a terminal in the same folder opens in Lico at once. It needs the owner to start Lico again (the live host is never restarted by an agent), as the inspections of M31-P01 and M31-P02 do.

## Progress

- [x] S1
- [x] S2
- [x] S3
- [x] S4
- [x] S5

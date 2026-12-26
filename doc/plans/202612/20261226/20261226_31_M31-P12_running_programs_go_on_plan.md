# M31-P12 Plan: Running Programs Go On Through a New Version of Lico

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P12-programs-go-on`
- Approved: the owner's words of 2026-12-26: go on with the work that is left (the last of the list of the next phases)
- Updated: 2026-12-26

## Why

A new version of Lico meant a new host, and a new host ended every program of every session. Each was started again and told to go on: the turn that ran was cut, an approval that waited was lost, a terminal lost its shell, and the window had to wait up to a minute for turns before it dared to begin.

## How

The host replaces its own program in place (`execve`). The process stays, so its children stay its children, and the pipes, the terminals, the socket and the tool connection stay open. Measured on Linux 6.8: the parent-death signal of a child follows the thread that made it, so the thread that starts every program is the main thread from now on, and is the one that replaces the program.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `lico-procs`: the main thread starts the programs; gates for the doors and for the pipes; a reader stops only at the end of a line and a writer only after its last one; the change itself; words in memory that no file holds | `components/procs/tests/hand.rs` |
| S02 | What a session holds in memory (its turn, approvals, inputs, the exchange with another session) in words, and made again from them | `session/handed.rs` |
| S03 | The links of Claude, Codex and agy in words, and made again | `codex/served.rs`, `components/agy/src/tests/handed.rs`, `tests/test_host_replacement.py` |
| S04 | A terminal with its screen, its earlier lines and its shell | `components/vt/tests/kept.rs`, `components/terminal/tests/hand_over.rs` |
| S05 | `host.renew`: the order of the change, and the new build that takes over; a refusal touches nothing | `renew_tests.rs`, `tests/test_host_replacement.py` |
| S06 | The window asks for it instead of a stop, waits for no turn, resumes only what could not go over, and says so in one line | `update_tests.rs`, `tests/test_host_replacement.py` |

A program that cannot go over (it does not come to the end of its line in time, or its work is in the host itself, as a `local` session's is) is ended and brought back as every one was before. When no build can be started the host ends, and the window starts one.

## Personal data & security

`host.renew` is on the owner-only socket alone, not on the loopback door. It names a program by its place and by its content; the host opens it once, checks the owner, the rights and the content of what it opened, and starts that open file. The words between the builds hold the keys of the tool connection and what the person was asked: they are in memory behind a descriptor and in no file.

Only what this host itself started goes over. A program that runs outside of Lico is not adopted and nothing is put into it, as before (SES-07).

## Not in this phase

- The change from 0.10.66 to 0.10.67 is of the old kind: a host that does not know the request is stopped. From 0.10.67 on the programs go on.
- The browser of Lico, the virtual displays and the sessions of a `local` model begin anew; a yes to the control of the real screen is asked again.
- A connection that is open during the change is cut, and a tool call that takes longer than two seconds loses its answer.

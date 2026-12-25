# M31-P01 Plan: A Session Of Your Own Home Reaches The Desktop Session

- Status: in_progress
- Version: 1.0.1
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P01-own-home-session-names`
- Approved: the owner's words of 2026-12-25 (the limits found are repaired as the next milestone); the card OD-242 was withdrawn as decided by them, built as its option A
- Updated: 2026-12-25

## Why

The host starts Claude Code and Codex with an emptied environment and gives back `PATH`, `LANG` and the home. That was right for a session bound to a Lico account: its key reaches the program through a private broker and it gets no part of the keyring's bus. A session with no account is another matter: it runs in the person's own home with the person's own sign-in, hooks and skills, and the same person's work there needs what a terminal has. Measured on 2026-12-25 in a Claude session of the host: the keyring bus (exit 1), a user scope (exit 1) and the heavy-job wrapper (exit 78) fail; the same three answer 0 in an agy session of the host (the program finds the bus by itself) and in an Orca session. So the keyring-only skills and every build of the personal projects cannot run in a Claude session of Lico.

## What changes

A session of Claude Code or Codex **with no account** (the person's own home, "Native") is given three more names of the host's environment, when the host has them, unchanged:

| Name | What it is |
|---|---|
| `XDG_RUNTIME_DIR` | the runtime folder of the login session |
| `DBUS_SESSION_BUS_ADDRESS` | the session bus (keyring, user services) |
| `SSH_AUTH_SOCK` | the socket of the ssh agent |

They are three of the names a Terminal tab is already given (`components/terminal/src/ops.rs`). Nothing else of the host's environment is passed: no display, no token, no key, no proxy address.

What does not change:

- A session bound to a Lico account (with or without a registered key) gets none of the three, as before.
- A session over ssh is started on the other computer and is not touched.
- agy is not touched: it is already given the person's own places with no account and finds the bus.

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | The three names in the list of what a session with no account is given, at the start of Claude Code (`claude.rs`) and of Codex (`codex.rs`): each program's own list, as the two programs name each other nowhere (a guard of the architecture holds that) | the adapter tests: the process of a session with no account holds the three with the host's values, the process of a session bound to an account holds none of them (the existing line of the Claude test stays as it is); the allowlist test of the provider environment is brought to the new contract and keeps its canaries |
| S2 | The real measure again with the built program: a private host with the real home is not allowed, so the measure is the installed program after the publication, on a throwaway conversation. The live host is not restarted by an agent, so until the owner starts Lico again the measure is a shell with exactly the names the host gives, before and after | the three probes answer 0 in a Claude session (owed until the host runs the new program); in the shell they answer 0 with the three names and not without; kept in the scratch folder |
| S3 | Version `0.10.25`, CHANGELOG, the specification lines that state what a program is given, report | the gate, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | A Claude session with no account has the three names with the host's values | `tests/test_claude_adapter.py` |
| 2 | A Codex session with no account has them too | `tests/test_codex_adapter.py` |
| 3 | A session bound to an account has none of the three | both tests |
| 4 | With one of the tests' conditions taken out of the new code, a test goes red | run by hand, written in the report |
| 5 | In the installed program a Claude session answers 0 to the keyring bus, a user scope and the heavy-job wrapper | the scratch measure after the publication |
| 6 | No file over 800 lines, suite budget unchanged, receipts match | the gate |

## Personal data and security

- What is opened: the agent of a session of the person's own home can talk to the session bus, so to the keyring and the user services, and can use the ssh agent. That is the reach the same program has in a terminal and in Orca, and the reach agy already has under the host. It is the owner's decision (his words of 2026-12-25; option A of the withdrawn card OD-242).
- What stays closed: a session bound to a Lico account. Its test keeps the line that the bus is absent.
- The hosts of the two new tests are given made-up values under the test's private folder, and nothing listens behind them; no test reaches the real session bus, the real keyring or the real ssh agent. The host of the changed allowlist test inherits the environment of the run, as it did: its stand-in program may hold the three real names and uses none of them.
- No value of the three names is written to a log, a record or an answer of the host.

## Manual inspection

What: the three probes in a Claude session of the installed program (`lico session send ... --wait` on a throwaway conversation). Looks right when: three lines ending in `exit=0`. Generating command: the scripts of the scratch folder `00025_lico_takes_over_from_orca` (`claude_1_make.sh`, `claude_2_take_over.sh`, `claude_3_services.sh`).

## Progress

- [x] S1 (the two adapter tests, the allowlist test; red against a program built before the phase)
- [ ] S2 (the shell measure is done: 1, 1, 78 without the three names and 0, 0, 0 with them; the measure inside a session of the installed program is owed until the owner starts Lico again)
- [x] S3 (`lico 0.10.25`)

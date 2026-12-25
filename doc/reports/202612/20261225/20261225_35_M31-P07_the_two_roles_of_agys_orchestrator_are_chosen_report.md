# M31-P07 Report: The two roles of agy's Orchestrator are chosen

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #74, main at 3cc2b159
- Version: 1.0.1
- Plan: [M31-P07 plan](../../../plans/202612/20261225/20261225_34_M31-P07_the_two_roles_of_agys_orchestrator_are_chosen_plan.md) (1.0.0)
- Branch: `phase/M31-P07-the-two-roles-of-agys-orchestrator`
- Verdict: pending (the inspection in the installed program needs a turn on the owner's account)

## What a person sees

For an agy session, `lico session choices ID` shows the planner and the executor of its Orchestrator under `roles`, and the values a role may take. `lico session choose ID --planner gemini-4-neon-high --executor gemini-helium-high` sets them; `default` gives a role back to the program. The window does not show them yet.

## What was built

- `components/offered/src/roles.rs` (new): the pure part. `lico-offered 0.0.2`.
- `src/host/hostd/src/ipc/roles.rs` (new): the settings file of the home a session runs in, read for `session.choices` and written for `session.choose`. `ipc.rs` takes `planner` and `executor`, `ipc/choices.rs` adds `roles` to the reply of an agy session, `host.rs` says the person's home once at the start.
- `components/cli/src/choices_cli.rs`: `--planner`, `--executor`. `lico-cli 0.0.8`.
- `src/lico_protocol/v1.py`: the two fields of the request and `roles` of the reply.
- `lico 0.10.32`.

## Evidence

Files under `private/scratch/202612/20261225/00034_m31_p07_the_two_roles_of_agy/`.

| What | Result | File |
|---|---|---|
| What agy 1.6.4 offers over its protocol | 3 options (model with 8 values, thinking level, mode); with an Orchestrator chosen only the mode; 8 ids for a role each answered `Unknown config option` | `agy_roles_1.json` |
| What an agy session beside this one says its own `/model` wrote | `orchestrator.planner` and `orchestrator.executor`, each a label with its level | `helper_reply_1.json` |
| A settings file written before the start | the answers of the program are the same with and without it | `agy_roles_seen_1.json` |
| What the program does with a role value at its start | an id, its own label and a name that is no model are all left as written, and nothing is said of them | `agy_role_values_kept_1.json` |
| The unit test of `roles` | 1 passed | `gate_2.log` (lico-offered: 41 passed) |
| Gate 1 | 608 tests in 124 files: 607 passed, 1 failed, 110.8 s, peak 1,108.7 MiB; and one failed guard of the tools | `gate_1.log` |
| The failed guard: only the start of the host may name the glue of agy | the file was first put under that module; it is a part of `ipc` now | `gate_2.log` |
| The failed test: the records of the solid files of `lico-cli`, stale because a file of it changed | measured again: 5 of 5 files solid, 23 of 23 changes noticed | `solid_again_1.log` |
| Gate 2 | 605 tests in 123 files passed, 7 skipped by receipt, 108.1 s, peak 1,207.7 MiB | `gate_2.log` |
| The host test of this phase | passed within gate 2 (`tests/test_agy_accounts.py`, 3 tests, 0.7 s) | `gate_2.log` |

The gate was wide (123 files) because the schema of the protocol is read by 101 test files and `ipc.rs` belongs to the areas of the host's control; the change adds two optional fields and one arm.

## The other figures of this phase's row

| What | Result | File |
|---|---|---|
| Memory of agy 1.6.4 with a large conversation (a copy of the largest one, 728.9 MiB, in a private home, no turn) | 200.1 MiB idle, 741.4 MiB after `session/resume` (1.3 s), 770.4 MiB after `session/load` (1.9 s, 2,712 messages) | `agy_memory_1.json` |
| What that means in Lico | the limit of a session is 500 MiB (warning at 400): such a conversation is over it as soon as it is opened | the same |
| How many conversations are that large | of the conversations of agy on this machine, 5 are over 300 MiB and 33 over 100 MiB | the same |

## A finding that is not of this phase: the sign-in of an agy account

The private homes of these measures were empty, and the program still answered with the plan of the person's account. It goes to the session bus of the login at its default place when no bus name is given; with the bus name pointed at an empty folder the same start answers `Authentication required` (`agy_tier_seen_1.json`). Lico starts a session bound to an agy account the same way, so an agy account of Lico has settings and conversations of its own and the sign-in of the person. The documents since M25 said such a session reads nothing of the person; for the sign-in that is not so. Whether this is left as it is or cut is the owner's (card OD-246). Claude Code and Codex accounts are not affected.

## Limits

- Not known: whether the program uses the two keys at all when it is started for a session of Lico, whether a running session takes a change, and what it does with a value it does not know. Without a turn the program shows none of it. The values Lico writes are ids of the program, which its documents allow beside the labels.
- The window has no part of this yet.
- For a session with no account the file is the one of the person's own home; agy outside Lico reads the same file.
- A role is chosen only for a session that is running and idle, as its model is.
- Codex and the click on a card were not measured with the real programs: the tests of both use the stand-ins. The measure needs turns on the owner's account.
- The stand-in of agy offers no Orchestrator; that an Orchestrator is never a role is held by the unit test.

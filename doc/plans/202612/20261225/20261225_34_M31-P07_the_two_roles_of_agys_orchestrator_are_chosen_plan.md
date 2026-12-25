# M31-P07 Plan: The Two Roles Of agy's Orchestrator Are Chosen

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07-the-two-roles-of-agys-orchestrator`
- Approved: the milestone (the owner's words of 2026-12-25) and his standing word to go on; the design is decision D10 of the [M25-P14 plan](../../202611/20261127/20261127_06_M25-P14_model_and_effort_picker_plan.md) with the owner's answer of 2026-11-27 (the settings are changed in the home)
- Updated: 2026-12-25

## Why

An Orchestrator model of agy works with two other models, a planner and an executor. In the program's own window they are chosen with `/model`. A session of Lico speaks to the program over its protocol, and the protocol has no option for them, so a person who works in Lico could not choose them at all. This was left as sub-phase P14d of M25 and is item 7 of the milestone.

## What was found first (the installed agy 1.6.4, private homes, no turn)

- `session/new` offers three options: the model (8 values, two of them Orchestrators), the thinking level and the mode. With an Orchestrator chosen only the mode is left. Eight ids for a role were tried with `session/set_config_option`; each is answered `Unknown config option`.
- The program's own documents name the place: `orchestrator.planner` and `orchestrator.executor` of the settings file of the home, each a label or an id of a model, empty for the role's own default.
- An agy session beside this one was asked what its own `/model` wrote there: the label with the level, such as `Gemini Neon (High)`.
- A settings file written before the start changes nothing in what the program answers over the protocol, and the program leaves the file as written: an id, its own label and a name that is no model alike.

## What is built

- `lico-offered` gets a module `roles` (pure): what a settings text says of the two roles, what a role may be set to (every model that is not an Orchestrator with each of its levels, as the program's own ids), and the settings text with a role changed and every other key kept.
- The host (`ipc/roles.rs`): the reply of `session.choices` for an agy session carries `roles` (what the file names now, and the values); `session.choose` takes `planner` and `executor`, in a call of their own, and writes the file of the home the session runs in: the home of its account, else the person's own. `default` gives a role back to the program.
- The file is the only record of the choice. D10 planned a second record in Lico that is applied to the home at every start. It is not built: each account already has a home of its own, so each has its own file, and a second copy would undo what the person sets with the program's own `/model`.
- The command line: `lico session choose ID --planner NAME --executor NAME`.
- `tests/testmap.toml`: `lico-offered` gets its line in `[component_areas]` (`host_providers`, `agy`), and the new module of the host its areas.

## Not in this phase

- The window (two more groups in `Model and effort`, and the two models in the strip): the next phase, M31-P07b.
- Codex and the click on a card measured with the real programs: they need turns on the owner's account.

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | `roles` in `lico-offered` | its unit test |
| S2 | The host and the command line | `tests/test_agy_accounts.py` (the stand-in of agy, an account home) and the unit test of `lico-cli` |
| S3 | Version `0.10.32`, `lico-offered 0.0.2`, `lico-cli 0.0.8`, CHANGELOG, the guide, the specifications, report | the gate, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | An agy session lists the two roles as the settings of its home name them, and the values a role may take, none of them an Orchestrator | the host test, the unit test |
| 2 | A chosen role is in the file, every other key is as it was, the file is the owner's alone and no part file is left | the host test |
| 3 | A value that is not offered, and a role asked for with a model, change nothing | the host test |
| 4 | `default` takes the key away; a file that is not settings is not written over | the host test, the unit test |
| 5 | The person's own home is not written for a session of an account | the host test |
| 6 | No file over 800 lines, suite budget unchanged, receipts match, the glue of agy is named by the start of the host only | the gate |

## Personal data and security

- The host writes one file of a home, two keys of it, and only on a request of the person at the socket. Nothing of the file is sent to a program or kept in a log except the value that was asked for.
- What the file names is shown cleaned (letters, digits and a few marks, 60 characters): the program writes it, and it is not trusted.
- No sign-in is read. The settings file holds none.

## Manual inspection

In the installed program, in an agy session whose model is an Orchestrator: `lico session choices ID` shows the two roles, `lico session choose ID --planner VALUE --executor VALUE` with two of the listed values changes the file, and a turn of a session started after that runs with them. Whether a session that was already running takes them is what this inspection finds out. Owed until the owner starts Lico again; the turn is on his account.

## Progress

- [x] S1
- [x] S2
- [x] S3

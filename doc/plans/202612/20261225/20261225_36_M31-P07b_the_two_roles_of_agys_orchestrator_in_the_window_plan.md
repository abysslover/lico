# M31-P07b Plan: The Two Roles Of agy's Orchestrator In The Window

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07b-the-two-roles-in-the-window`
- Approved: the milestone (the owner's words of 2026-12-25) and his standing word to go on; the design is decision D10 of the [M25-P14 plan](../../202611/20261127/20261127_06_M25-P14_model_and_effort_picker_plan.md) (two more groups in the same window, Main (Planner) and Subagent (Executor))
- Updated: 2026-12-25

## Why

Since `0.10.32` the two roles are chosen on the command line ([M31-P07 report](../../../reports/202612/20261225/20261225_35_M31-P07_the_two_roles_of_agys_orchestrator_are_chosen_report.md)). A person who works in the window does not type a command with an id of a model. The window `Model and effort` already shows the models as cards and the levels as pictures; the two roles belong there.

## What is built

- The window keeps its two rows, the cards of the models and the pictures of the levels. For an agy session whose model is an Orchestrator there is one more row above them, three cards: Session, Main (Planner), Subagent (Executor), each with what it is on. A pick in that row asks the host nothing: it says whose model and level the two rows under it show.
- A role is one value, a model with a level. Under a role a card writes the model with the level the role has (when the model takes it, else the first level of the model), and a picture of bars writes the model the role is on with that level. The first card of a role is the program's own choice (the host's `default`).
- The cards of a role are the models the host lists a value for: an Orchestrator is none of them. A role written as a label of the program's own `/model` is shown as written and no card is ticked.
- The window asks the host with the request of `0.10.32` (`session.choose` with `planner` or `executor` alone); nothing of the host, the protocol or the command line changes.
- One more click target in `lico-gui-primitives` (`Action::ChoiceWho`), `0.0.4`.

## Not in this phase

- The two roles in the strip under the conversation. The strip is drawn from `status`, which would have to read a settings file for every agy session at every call; it waits until it is known that the program uses the keys.
- Any claim about when the program takes a change. Card OD-247 asks the owner whether one real turn is run to see it.

## Steps

| Step | What | Checked by |
|---|---|---|
| S1 | The state of the window (`choices_roles.rs`, `choices_ui.rs`) | one unit test against a host that answers from a script |
| S2 | The pictures and the click (`choices_cards.rs`, `Action::ChoiceWho`) | one unit test of the painted frame |
| S3 | Version `0.10.33`, `lico-gui-primitives 0.0.4`, CHANGELOG, the guide, report | the gate, the real window with a stand-in of agy, the publication checks |

## Acceptance

| # | Criterion | Checked by |
|---|---|---|
| 1 | Only an agy session on an Orchestrator has the row of three; every other window is as it was | the unit test of S1, the tests of the window that were there |
| 2 | A pick in the row of three asks the host nothing and the rows under it show that one | the unit test of S1 |
| 3 | A pick under a role asks the host for that role only, as one value of a model and a level | the unit test of S1 |
| 4 | The three cards are painted in one row above the models and each is a click target | the unit test of S2 |
| 5 | In the real window the row is there, a click writes the settings of the home of the session, and the sentence says what is written | the run with the stand-in, with pictures |
| 6 | No file over 800 lines, suite budget unchanged, receipts match | the gate |

## Personal data and security

Nothing new leaves the window: it sends the request of `0.10.32`. What the settings name is shown as the host cleaned it.

## Manual inspection

In the installed program, in an agy session: `/model`, choose an Orchestrator, and the row of three appears. Click **Main (Planner)**, then a model and a level; the sentence says what is written. Whether a turn then runs with them is what card OD-247 is about.

## Progress

- [x] S1
- [x] S2
- [x] S3

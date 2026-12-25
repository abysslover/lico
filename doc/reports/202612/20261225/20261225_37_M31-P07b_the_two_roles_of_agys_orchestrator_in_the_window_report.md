# M31-P07b Report: The two roles of agy's Orchestrator in the window

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #75, main at d543a8fb
- Version: 1.0.1
- Plan: [M31-P07b plan](../../../plans/202612/20261225/20261225_36_M31-P07b_the_two_roles_of_agys_orchestrator_in_the_window_plan.md) (1.0.0)
- Branch: `phase/M31-P07b-the-two-roles-in-the-window`
- Verdict: pending (the owner's look at the window; whether the program takes the roles is card OD-247)

## What a person sees

In the window `Model and effort` of an agy session whose model is an Orchestrator there is one more row above the models: three cards, **Session**, **Main (Planner)** and **Subagent (Executor)**, each with what it is on under its name. A click on one makes the cards of the models and the pictures of the levels show that one. Under a role a click on a model or on a level writes the role, and the first card, **The program's own choice**, gives it back to the program. The sentence says what is written to the settings of the program. Every other session has the window it had.

## What was built

- `src/host/gui/src/gui/choices_roles.rs` (new, 145 lines): what the host says of the two roles, the cards of a role, the value a pick asks for, the sentence.
- `src/host/gui/src/gui/choices_ui.rs`: a third row for the keys (`Group::Who`), the pick that shows a role and asks nothing, the request under the name of the role.
- `src/host/gui/src/gui/choices_cards.rs`: the three cards painted in one row, two lines each, as click targets; the dump names them.
- `components/gui-primitives`: `Action::ChoiceWho`, `0.0.4`.
- Nothing of the host, the protocol or the command line changed. `lico 0.10.33`.

## Evidence

Files under `private/scratch/202612/20261225/00035_m31_p07b_the_two_roles_in_the_window/`.

| What | Result | File |
|---|---|---|
| What the change selects | 51 test files (the last phase: 124) | `select_1.txt` |
| The unit tests of the window, with the two new ones | 53 passed | `unit_1.log` |
| Gate 1 | 235 tests in 52 files passed, 4 skipped by receipt, 48.0 s, peak 1,094.6 MiB | `gate_1.log` |
| The real window, first run: the text of a card of the row was cut at its right end | the cards were made two lines tall (the name, and what it is on under it) | `window_roles_2_planner.png` |
| Gate 2 (after that change) | 126 tests in 29 files passed, 27 skipped by receipt, 31.4 s, peak 1,105.0 MiB | `gate_2.log` |
| The real window (a private display, host and home; a stand-in of agy with an Orchestrator added) | the row of three is painted; a click on Main (Planner), on `Gemini 4 Carbon` and on `high` leaves `orchestrator.planner = gemini-4-carbon-high` in the settings of the private home, mode 0600; the sentence is `Main (Planner) is written to the settings of the program: Gemini 4 Carbon, high.`; the only option asked of the program is the model of the session | `window_roles_1.json`, `window_roles_1_session.png`, `window_roles_2_planner.png` |

## Limits

- Not known, as before: whether the program uses the two keys when it is started for a session of Lico, and whether a running session takes a change. The window claims neither. Card OD-247 asks the owner whether one real turn is run to see it; if not, it is his look with the real program.
- The run in the real window used a stand-in of agy (the one of the repository has no Orchestrator; one was added to a copy in the scratch folder). The real program was not started for this phase; its answers for the roles were measured in the last one.
- The strip under the conversation does not name the two roles: `status` would have to read a settings file for every agy session at every call. It waits until the keys are known to be used.
- A level picked under a role whose model is the program's own choice is refused with a sentence, since a level alone is no value.
- A typed word (`/model sonnet`) is for the session's own model, not for a role.

# M31-P07c Report: What one real turn of agy shows of the two roles

- Status: done (2026-12-25)
- Published: 2026-12-25, pull request #79, main at 60e420bf
- Version: 1.0.1
- Plan: [M31-P07c plan](../../../plans/202612/20261225/20261225_44_M31-P07c_what_one_real_turn_of_agy_shows_of_the_two_roles_plan.md) (1.0.0)
- Branch: `phase/M31-P07c-what-one-real-agy-turn-showed`
- Approved: OD-247, A (2026-12-25)
- Verdict: pending (the owner's look at the sentence, after Lico is restarted)

## The answer

**The records of a turn do not say whether the two roles are taken.** In the one real turn every answer is recorded under the Orchestrator's own name, in the main conversation and in the subagent's. The models chosen for the two roles are named only where they were written (the settings file) and where the program lists what it offers. So the turn neither shows that the roles were used nor that they were not: the program keeps no record, on this computer, of the model a role ran on.

## The turn

One turn, agy 1.6.4, started by a private Lico host in a private home and a private folder, signed in as the person (the program finds that sign-in itself, M31-P07a).

| What | Value |
|---|---|
| Model of the session | `gemini-pro-orchestrator` (the program's label: Orchestrator (Carbon)) |
| Roles, written before the session of the turn was started | planner `gemini-4-carbon-low`, executor `gemini-4-hydrogen-low` |
| Question | one line that asks for one subagent to count the files of the folder |
| End | `[turn completed]` after 150.9 s; one subagent was started, with the model argument `inherit` |
| Settings of the private home after the turn | both roles as written |
| The owner's own settings file | the same time and size before and after |

## What the records name

| Record of the program | Under which model | The models of the roles |
|---|---|---|
| Main conversation, 4 answers | `gemini-pro-orchestrator`, 4 of 4 | not named |
| Subagent's conversation, 4 answers | `gemini-pro-orchestrator`, 4 of 4 | not named |
| The stores of the two conversations | `gemini-pro-orchestrator` in every request record | 11 and 8 times, each time inside the list of the models the program offers |
| What the program sent to Lico during the turn: 27 thought parts, 2 answer parts, 3 tool calls, 5 usage updates | no model in any of them; a usage update holds token counts only | once, inside the list of offered models |
| Lico's own log and history | the model the session started on and the switch to the Orchestrator | not named |

The line of the main conversation that reads as a change of the model selection to "Orchestrator (Carbon)" is the program's label of the session's model and says nothing of the planner.

## What changed in Lico (`0.10.36`)

The sentence after a role is picked was `Main (Planner) is written to the settings of the program: Neon, low.` It is now `Main (Planner) is written to the settings: Neon, low. A turn's record names only the Orchestrator.` The guide (1.68.11) says what was seen and what stays unknown.

## Tests

| Test | What it pins |
|---|---|
| `an_orchestrator_of_agy_has_a_row_of_three_and_a_pick_under_a_role_asks_the_host_for_that_role_only` (`choices_ui_tests.rs`, changed) | the sentence after a pick of a role, for a model and for the program's own choice |

The gate of this change: 51 tests in 12 files passed, 12.9 s, peak 819.0 MiB. In the real window on a private display (a stand-in of agy that offers an Orchestrator) the sentence is shown whole, on two lines, under the pictures of the levels.

## Left

- Not known, and not to be read from a record on this computer: whether the service behind the Orchestrator works with the two models the settings name. Only the maker of the program can say; a second turn would show the same records.
- Whether a session that is already running takes a change of a role, or only the next one.
- The two roles in the strip: the strip could show what the settings hold, never what a turn ran on.
- The owner's look at the sentence in the real window.

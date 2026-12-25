# M31-P07c Plan: What One Real Turn Of Agy Shows Of The Two Roles

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07c-what-one-real-agy-turn-showed`
- Approved: OD-247, A (2026-12-25): one short turn with the real agy in a private host and a private folder; the window then says what was seen
- Updated: 2026-12-25

## Why

Since M31-P07 Lico writes the planner and the executor of agy's Orchestrator to the settings of the home a session runs in. Whether the program takes them was not known: it says nothing of them when it starts, and Lico's tests use a stand-in. The owner allowed one real turn to read what the turn's own records name.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | Three rehearsals against the stand-in, then one real turn: a private host, a private home, a private folder, an Orchestrator model, both roles written before the session of the turn starts, a one-line question that asks for one subagent | the records of the turn, kept private |
| S02 | The records read: which model each answer is recorded under, and where the models of the two roles are named | the counts in the report |
| S03 | The sentence of a role in the window says what was seen; the guide says what was seen and what stays unknown; `lico 0.10.36` | the test of the sentence, the gate of what changed |

## Not done

No second turn, no turn in a session of the owner, no sign-in read or copied, no change of the owner's own settings (their file has the same time and size before and after).

## Personal data & security

The records of the turn stay in the private scratch folder. Public files hold model names and counts only.

## Manual inspection

The sentence under the cards after a role is picked in `Model and effort` of an agy session on an Orchestrator, after Lico is restarted.

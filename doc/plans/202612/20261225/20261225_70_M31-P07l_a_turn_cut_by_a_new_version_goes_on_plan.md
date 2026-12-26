# M31-P07l Plan: A Turn Cut By A New Version Goes On

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07l-a-turn-cut-by-a-new-version-goes-on`
- Approved: the owner's words of 2026-12-25: nobody will use a Lico whose working sessions stop when it is started again, and he asked whether he has to speak to each of them
- Updated: 2026-12-25

## Why

Closing the window ends no session. A new version replaces the host: the sessions came back, but a turn that ran for more than a minute was cut and its session waited for the person.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A session that was in the middle of a turn, or waited for an approval, when the host was replaced is told by the host to go on; an idle one is left alone | `tests/test_recovery.py` (the doubles of the three programs), `tests/test_host_replacement.py` |
| S02 | The line in the window says that the cut turns go on by themselves | the same |
| S03 | `lico-calls 0.0.8`, `lico 0.10.49` | the gate of what changed |

## Not done

The turn is still cut: a command the agent was running ends with it and is started again by the agent. To keep the programs running through a new version, the new host would have to take their connections over from the old one. That is a phase of its own. A restart of the computer resumes nothing by itself.

## Personal data & security

The notice has no text of the conversation. It is sent only for a session that worked at that moment.

## Manual inspection

Give a session a long task, install a new version, start `lico gui`: the session goes on.

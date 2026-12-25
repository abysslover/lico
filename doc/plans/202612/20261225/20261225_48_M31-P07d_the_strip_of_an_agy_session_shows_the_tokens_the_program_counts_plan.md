# M31-P07d Plan: The Strip Of An Agy Session Shows The Tokens The Program Counts

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07d-the-tokens-of-an-agy-session`
- Approved: the owner's word of 2026-12-25 (the limits found in the take-over are repaired in this milestone); he saw the empty figures in his own use of that evening
- Updated: 2026-12-25

## Why

The strip under a session shows `Tok: in:... out:...` for Claude and Codex. For a session of agy it showed `Tok: in:-- out:--`: the program reports what a turn has used (`usage_update`, seen in the one real turn of M31-P07c) and Lico dropped that update.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The component of agy makes an effect of a usage update that counts the turn (`lico-agy 0.0.3`) | one unit test of the reading |
| S02 | The host keeps the count of the turn that runs and adds it to the total at the end of the turn (`lico-host-guard 0.0.2`) | the host's test of a turn's end, extended |
| S03 | `lico 0.10.38`, the guide | the gate of what changed |

## Not done

The weekly figure (`Wk`) of agy: the program was not seen to report it over the protocol. How full the context is (`used` of `size`), which the program also reports: the strip has no place for it.

## Personal data & security

Counts only; nothing of what was said is read for them.

## Manual inspection

After a turn in an agy session the strip shows `Tok: in:... out:...` with figures, after Lico is restarted.

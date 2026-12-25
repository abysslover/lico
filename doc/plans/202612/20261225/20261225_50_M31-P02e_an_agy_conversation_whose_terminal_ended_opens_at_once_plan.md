# M31-P02e Plan: An Agy Conversation Whose Terminal Ended Opens At Once

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P02e-an-agy-conversation-whose-terminal-ended-opens-at-once`
- Approved: the owner's word of 2026-12-25 (the limits found in the take-over are repaired in this milestone); found in his own use of that evening and traced by the helper session
- Updated: 2026-12-25

## Why

The owner ended a terminal of agy in another program and opened its conversation in Lico. For three minutes Lico answered that the chat was running in another terminal, although no process of agy ran in its folder or named it. M31-P02d had said that such a conversation opens at once. It did not: a chat written a moment ago is free only when it is known to be kept on a disk of this machine, that is asked of its transcript, and a conversation of agy has none in the list. The last line of a terminal that ends (`/exit`) is itself a write, so every take-over met the three minutes.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A conversation of agy is kept here when the file of the person's home that lists it is kept on a disk of this machine | the suite's test of the agy list, with a real host in a private home |
| S02 | `lico-chats 0.0.8`, `lico 0.10.39`, the guide | the gate of what changed |

## Not done

The host itself does not ask this rule when a session of agy is created with a conversation named (by `lico session new` or by the start command): only the window refuses, from the mark on the card. That is the next phase.

## Personal data & security

Nothing new is read: the path of a file the list already reads, and the table of mounts the rule already reads.

## Manual inspection

End a terminal of agy (`/exit`) and click its conversation in `[ Chats ]` at once: it opens.

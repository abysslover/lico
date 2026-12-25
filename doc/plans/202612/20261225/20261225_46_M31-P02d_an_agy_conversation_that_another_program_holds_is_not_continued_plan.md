# M31-P02d Plan: An Agy Conversation That Another Program Holds Is Not Continued

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P02d-an-agy-conversation-another-program-holds`
- Approved: the owner's word of 2026-12-25 (the limits found in the take-over are repaired in this milestone); found in his own use of that evening
- Updated: 2026-12-25

## Why

On 2026-12-25 the owner opened in Lico a conversation of agy that a terminal of another program still held, and a turn ran in it. Lico did not refuse it: the rule that tells whether another program writes a chat looked at the processes of Claude Code and Codex only, and a chat of agy was refused only for 180 seconds after its last write. The terminal had been quiet for longer. Two programs then held one conversation, which SES-07 forbids.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The process list also holds the `agy` processes of the same user that this host did not start, without the shared server of the program (`agy ... serve`) | one unit test of the rule |
| S02 | An agy process holds the conversation its command line names (`--conversation`, `--resume`, `-r`); one that names none may hold any conversation of its folder written since it started | the same test |
| S03 | `lico-chats 0.0.7`, `lico 0.10.37`, the guide | the gate of what changed |

## Not done

No process is asked anything and nothing of its surroundings is read: the name, the folder, the start and the command line are what was already read of the other two programs. A terminal of agy that was started on one conversation and moved to another inside the program is told by the one it was started on.

## Personal data & security

Nothing new is read of a process beyond what the rule already read of Claude Code and Codex processes; nothing is written.

## Manual inspection

With a terminal of agy open on a conversation, that conversation in `[ Chats ]` of Lico is marked `[elsewhere]` and is not continued; after `/exit` in the terminal it opens at once.

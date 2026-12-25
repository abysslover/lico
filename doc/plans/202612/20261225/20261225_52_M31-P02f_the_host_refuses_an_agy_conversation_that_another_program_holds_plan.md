# M31-P02f Plan: The Host Refuses An Agy Conversation That Another Program Holds

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P02f-the-host-refuses-an-agy-conversation-held-elsewhere`
- Approved: the owner's word of 2026-12-25 (the limits found in the take-over are repaired in this milestone); left open by M31-P02e
- Updated: 2026-12-25

## Why

M31-P02d said that a conversation of agy another program holds is not continued. Only the window kept that: it reads the mark on the card and does not ask. The host itself asked the rule for Claude and Codex and skipped it for agy, so `lico session create --kind agy --resume ID`, the start command and any other caller of the host could continue a conversation that a terminal of agy still held: two programs on one conversation, which SES-07 forbids.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | A creation that names a conversation of agy which no session of this host holds asks the rule, and is refused with `chat_running_elsewhere` when another program holds it | one case in the suite's test of the agy resume, with a real host and a made-up terminal |
| S02 | `lico-chats 0.0.9` (`chats::agy_live_reason_of`), `lico 0.10.40`, the guide | the gate of what changed |

## Not done

A conversation of agy that the list of the home does not hold is judged by the processes alone, in the folder the creation names.

## Personal data & security

Nothing new is read: the list of the home and the processes the rule already reads.

## Manual inspection

With a terminal of agy open on a conversation, `lico session create --kind agy --cwd FOLDER --resume ID` answers that the chat is written by a program running elsewhere and starts nothing.

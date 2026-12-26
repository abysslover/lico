# M31-P07i Plan: A Named Session Is In The List At Once

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07i-a-named-session-is-in-the-list-at-once`
- Approved: the owner's request of 2026-12-25, brought by another session of his in Lico
- Updated: 2026-12-25

## Why

A session made on the command line with a name, to go on with a conversation of agy, was in the Chats list under the first words of the conversation, and only after the person went to Directories and back.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The card of an agy conversation has the name the person gave its session, as a Claude and a Codex card do | `tests/test_agy_chats.py` |
| S02 | An open Chats list is read again when a session is made, named, opened, closed or deleted by anybody | the same |
| S03 | `lico-chats 0.0.11`, `lico 0.10.46` | the gate of what changed |

## Not done

The window learns of a session with the host's list, once a second: the card follows within about a second. The name `LICO_SOCKET` is not given to an agy session: which sessions reach the host is the owner's decision of M31-P01.

## Personal data & security

Nothing new is read or kept.

## Manual inspection

With Chats open: `lico session create --kind agy --cwd FOLDER --name NAME --resume ID` in a terminal.

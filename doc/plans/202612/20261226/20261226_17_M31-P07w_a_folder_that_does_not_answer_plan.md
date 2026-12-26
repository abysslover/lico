# M31-P07w Plan: A Folder That Does Not Answer

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07w-a-folder-that-does-not-answer`
- Approved: the owner's words of 2026-12-26: a mounted folder that cannot be read must not stop Lico; an archived conversation keeps its time; an answer in the middle of the work must be seen
- Updated: 2026-12-26

## Why

1. A session had its folder on an `sshfs` mount that had stopped. After a restart the host looked at the folder with a lock in its hand (`workspace.rs`), and all 105 other threads waited for the lock. The window was empty and said nothing.
2. Claude's answers in the middle of its work did not appear.
3. The time of an archived conversation moved.

## Found

| What | Measured |
|---|---|
| A real mount that stops answering (made for the test) | after a restart no operation answered; a terminal in that folder also stopped terminals in every other folder |
| What Claude says before a tool | comes in a block of the kind `thinking` whose message says `updates`. In records of 2.1.330 to 2.1.358, 3,157 such blocks have text and 24,199 blocks of real thinking have none. Lico dropped both |
| The time of an archived conversation | was the time of its file, into which the program writes its costs when it starts and ends |

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | `lico-reach 0.0.1`: a network mount is asked by a program of its own, one for a mount, for a limited time | its tests |
| S02 | Every look at a session's folder goes through it, and none is made with a lock held | `tests/test_folders.py`, with a mount that stops |
| S03 | The window says that the host does not answer, and for how long | `src/host/gui/src/gui/statusline_tests.rs` |
| S04 | What Claude says before a tool is shown, also in conversations opened from their record; agents are told to answer the person first | `tests/test_claude_adapter.py`, `components/sayings/tests/contract.rs` |
| S05 | An archived conversation keeps the time it was last spoken in, and its card says the day | `components/chats/src/chats/archived.rs`, `tests/test_chat_card_state.py` |

## Personal data & security

Nothing is sent. The program that looks gets the path as an argument and holds no file of the host.

## Manual inspection

Restart Lico. Write to a Claude session at work: its answer to you appears. Archive a chat: its card says the day and keeps it.

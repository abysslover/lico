# M31-P07p Plan: The Memory Question over the Conversation

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07p-the-memory-question`
- Approved: the owner's words of 2026-12-25: the question on a red session is his to answer and must not hide the conversation; compacting goes on with the background jobs and sub-agents, exiting starts a new program of the same name and model on the same conversation
- Updated: 2026-12-26

## Why

A click on a red session opened a page in place of the conversation, with `End and resume` or cancel. It did not say what is lost, and compacting was not offered.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The host says how much the program itself holds (`main_rss_kb`) beside the largest process | `memory.rs` tests, `tests/test_memory_guard_window.py` |
| S02 | The question stands over the conversation with `Compact and go on`, `Exit and go on`, `Not now`, one of them recommended | `memask_tests.rs`, the window test |
| S03 | Compacting sends `/compact` and ends nothing; exiting closes, resumes, and has a cut turn taken up again | the window test |
| S04 | A session that was fine and is red again is asked about again | `memask_tests.rs`, the window test |
| S05 | `lico-calls 0.0.10`, `lico 0.10.53` | the gate of what changed |

## Not done

Compacting is offered for Claude Code only: Codex takes `/compact` as a sentence of the chat.

## Personal data & security

Only sizes in memory are shown. No new operation; nothing is sent before the person chooses.

## Manual inspection

Click a session whose mark is red: the box stands over the conversation, which can still be read. Choose a line; the conversation goes on.

# M31-P07z Plan: The Helpers of an agy Conversation

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07z-agy-helpers`
- Approved: the owner's words of 2026-12-26: the strip says `idle | BG: n`, and the work that remains goes on
- Updated: 2026-12-26

## Why

agy gives work to sub-agents and to a swarm. The window said only `working` or `idle`, so nobody could see that helpers were still at work, or which one.

## Found (agy 1.6.4, a stand-in for the model, an empty home)

| What | Measured |
|---|---|
| Over the connection | the program tells nothing of its helpers |
| `brain/<conversation>/.system_generated/swarm/members.json` | each member with its conversation; `wake_mode` is `working` while it works, else it waits. This agrees with what the program itself says of its swarm |
| `.../swarm/board.jsonl` | the work each member was given |
| `.../subagents/*.json` | the role of each sub-agent. Its `state` stays `ALIVE` after the work has ended |
| The store of a sub-agent | it rests exactly when its newest step is a finished saying of the program |

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The reader of the store says whether a conversation rests, and its last words | `components/agy-store/tests/contract.rs` |
| S02 | The host reads these files every two seconds for the agy sessions that run; the status has `helpers` and `background`. Only helpers that wrote since this start of the program count | `helpers_tests.rs` of `lico-chats`, the window test |
| S03 | A line under the conversation with a button; the list opens on demand; Esc hides it and stops nothing | `helpers_tests.rs` of the window, `tests/test_agy_scroll_rows_window.py` |

## Personal data & security

Files of the program are only read. Names and words are cut to a size and cleaned before they are shown. Nothing is sent.

## Manual inspection

Ask an agy session to give two tasks to sub-agents. The line under the conversation says `2 helpers at work`; `Show helpers` lists them.

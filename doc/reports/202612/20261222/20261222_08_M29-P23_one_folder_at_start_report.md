# M29-P23 Report: The window opens in one folder

- Status: done
- Version: 1.0.0
- Plan: [20261222_08_M29-P23_one_folder_at_start_plan.md](../../../plans/202612/20261222/20261222_08_M29-P23_one_folder_at_start_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P23-one-folder-at-start`
- Base: `main` (`4876fe8`, `lico 0.9.98`)
- Program version: `0.9.99`

The owner's report of 2026-12-22, with two pictures: his window opened with a conversation of a project of this machine in front while the left side listed a folder of another computer; a press on the other tab took the first tab away; and after closing and opening, the first picture came back. His words: only one folder can be chosen from the start, and this is not understood.

## Two causes

| What he saw | Cause |
|---|---|
| The window opens with a tab of another folder in front | The window put the left side back at its last place and the last conversation back in front, each by itself. Since M29-P19 the strip is of the folder on the left, so the two no longer fit when they are of different folders. |
| After a press on the tab of the chat over ssh and a new start, the older conversation is in front again | The window sent the conversation and its folder to the host in one request. The host takes only a folder of this machine, refused the request whole, and so never remembered a conversation of another computer as the one in front. |

Both were read from his running host without changing it (the conversation it remembered was the one of this machine; the place of the left side was the other computer), and the first was made again in a private host and window before any change (`repro_1.log`).

## What the person sees now

| When the window opens | Before (`0.9.98`) | Now |
|---|---|---|
| The conversation that was in front is of the folder on the left | that conversation, the tabs of the folder | the same |
| It is of another folder | that conversation in front, as a tab among the tabs of the folder on the left; the first press on another tab takes it away | the conversation of the folder on the left that spoke last; the other one is no tab here (the box at the right end of the strip still says when it waits) |
| The folder on the left has no conversation | the conversation of the other folder in front | none in front: the start screen, with the folder on the left |
| The last press was on a chat over ssh | an older conversation of this machine in front, the other computer on the left | that chat in front, its computer on the left, its tabs |
| The left side cannot say its folder (an older host, a computer that does not answer) | the remembered conversation | the same |

The left side keeps its place, its page and its way back and forward in every case.

## How

`maybe_restore_workspace` no longer puts the remembered conversation in front at once when the left side comes back at a place of its own: it keeps the name (`FolderTabs::front_wanted`). Before a frame is drawn, once the listing of the left side has come back, `front_follows_the_side` asks `front_at_start` which conversation is of that folder and goes to it without moving the left side. A person who pressed something meanwhile is left where they went. `remember_session_view` sends the conversation and the view first and the folder in a second request, and sends no folder for a conversation of another computer.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| The pair of the owner's host made in a private host and window, on the code before (`repro_1.log`) | 1 window, opened twice | the conversation of the other folder in front and both as tabs; one tab after the press | under 1 s |
| The two new tests on the start of before (`red_without_the_change.log`) | 9 tests, 2 files | **2 failed** (the two new ones), 7 passed | 13.6 s, 425.2 MiB |
| The start test on the remembering of before, one request (`red_remember_in_one_request.log`) | 4 tests, 1 file | **1 failed**: the conversation whose folder the host refuses is not remembered | 16.9 s, 264.6 MiB |
| `cargo test -p lico-gui --lib` | 735 tests | all passed | 8.74 s |
| `tests/test_workspace_restore.py`, `tests/test_local_ssh_window.py` with a real host and a real window on a private display, three runs in a row, pictures kept (`fixed_4_1.log` to `fixed_4_3.log`) | 9 tests, 3 times | **9 passed, 3 times** | 11.9 s to 12.1 s, 468.2 MiB |
| `cargo xtask stale`, `cargo xtask verify`, `cargo check --workspace --all-targets` | every receipt, every target | **no component stale; every receipt matches its inputs; no warning** | under 1 min |
| `20261222-230225` (`suite run --changed --receipts`), the tree of the commit | 113 tests, 28 files, none left out by receipt | **113 passed, no guard raised** | 37.4 s, 1,154.8 MiB of 1,536 MiB |

The pictures of the real window are in `screens/` of the scratch folder: `start_1_the_conversation_of_the_folder_on_the_left.png` (the left side lists the second project, the strip has its two tabs and no tab of the first project, the later one in front), `start_2_the_chat_of_another_computer_again.png` (the other computer on the left, its one conversation as the one tab, in front), `start_3_a_folder_with_no_conversation.png`.

## Tests added, and what each pins

| Test | The relationship it pins |
|---|---|
| `folder_tabs_tests.rs`: `the_window_opens_with_the_conversation_that_was_in_front_when_it_is_of_the_folder_and_else_with_the_one_of_the_folder_that_spoke_last` | the folder of the left side and the conversation in front at the start: the remembered one when of the folder or of none, else the latest of the folder, none for a folder without one, and the old behaviour for a host that names no folders |
| `folder_tabs_tests.rs`: `the_conversation_waits_for_the_answer_of_the_left_side_and_a_person_who_went_somewhere_meanwhile_is_left_there` | the listing of the left side and the moment a conversation comes to the front; a press of the person meanwhile wins |
| `tests/test_workspace_restore.py`: `test_the_window_opens_in_the_folder_the_left_side_listed_last_with_a_conversation_of_that_folder_in_front` | the host's remembered place and conversation and what a real window shows when it opens, three times; and the host's refusal of a folder with the remembering of the conversation |
| `tests/test_local_ssh_window.py`: `test_a_conversation_of_another_computer_is_remembered_as_the_one_in_front_and_the_window_opens_with_it_again` | a conversation over ssh, what the host remembers of it (the conversation, not its folder), and the window that opens after |

## Limits

- Not tried on the owner's desktop nor with his other computer: a private display, and a stand-in for `ssh` that runs in a folder of this machine. In that stand-in the folder of the other computer exists on this machine, so the refusal of the host was shown with a folder that was removed, not with a folder of another computer.
- While the left side has not answered (a listing over ssh can take a second or more) the window shows the start screen, then the conversation.
- The conversation that spoke last is told by the host's time of the last activity, in whole seconds; of two of the same second the later tab of the strip is taken.
- A folder with no conversation of its own opens with none in front, also when a tab of no folder (a Bot of the Bots place) is in the strip.
- A person who goes to another folder on the left while a conversation is in front still sees that conversation keep its tab until another tab is taken (M29-P19). Only the start was changed.
- For a conversation over ssh the remembered folder of this machine stays the one before it, as it did when the host refused the request.
- The owner's host and window that are running are older: the change shows after he restarts them himself. His host remembers the pair of his first picture; the new window opens there with the chat of the other computer in front and its one tab.

## Open

- Nothing waits on the owner.

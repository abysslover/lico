# M29-P17 Report: A tab keeps its place

- Status: done (published 2026-12-22 as pull request #35; `main` at `93f1973`)
- Version: 1.0.1
- Plan: [20261222_02_M29-P17_tabs_keep_their_place_plan.md](../../../plans/202612/20261222/20261222_02_M29-P17_tabs_keep_their_place_plan.md) (1.0.1)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P17-tabs-keep-their-place`
- Base: `main` (`a59c5ad`, `lico 0.9.92`)
- Program version: `0.9.93`

The owner's answer of 2026-12-12 to the card OD-227: the place of a tab is fixed in the order of opening, only the pin of a Bot goes to the front, and nothing changes by itself. Dragging a tab, the other half of that answer, is the next phase.

## What the person gets

| What happens | 0.9.92 | 0.9.93 |
|---|---|---|
| A session answers | its tab goes to the front, every tab before it moves one place | no tab moves |
| A session ends (its tab stays open) | its tab goes behind the running ones | no tab moves |
| A new session is opened | its tab is the first | its tab is the last |
| A tab is closed and opened again | the first tab | its own place, where it stood |
| A Bot is pinned | the first tab, the newest pin first | the same |
| A Bot is let go | where its last activity puts it | its own place in the order of opening |
| `Alt+3` | whichever session spoke third to last | the same tab until a tab before it is opened, closed or pinned |
| The host is restarted | the order by activity again | the same order as before the restart |

The list of the sessions, which is shown when the tab strip is not, keeps the same order: its lines and its headings no longer move either.

## How

The host already keeps its sessions in one list in the order in which they were made: `status` answers in that order and `sessions.json` is written and read back in it. The window sorted that order away (`row_sort_key`: running first, then the latest activity). The sort is removed; `refresh_list` takes the pinned Bots first and then the rows as the host gave them. No operation of the host changed and nothing new is stored.

A tab that is opened again takes its own place because nothing tells the host where else it should go: a tab is opened again in five places of the host and three of the window, and two of the window's ways say nothing to the host until the person types. Whether such a tab should take the last place instead is asked of the owner on the card OD-235; it needs the operation that dragging a tab needs.

## Found by running the gate, and mended

Two tests failed in the first gate run. Neither is touched by the change of the order: the first fails the same way on the unchanged sources of `0.9.92` (2 of 2 runs).

| Test | What was seen | Cause, measured | Mended |
|---|---|---|---|
| `tests/test_times_follow_the_screen.py` | the screen stopped at line -1920, the test wants it above -3000; 7 of 7 runs with the gate build, 2 of them on the unchanged sources | how far one fling of the wheel goes is how many pages above arrive while the wheel turns: 17 pages in the product build (line -3648 after 0.33 s), 5 in the gate build, and above 1,200 lines held the window asks for no page by itself. The host answers a page in 0.4 to 0.7 ms; the time is the window's own code built without optimization | the wheel is flung until the screen is far enough; the limit of 0.8 s for the times after the screen has stopped is unchanged |
| `tests/test_ssh_sessions_and_files.py` | the header read `not listed` instead of the ssh folder; 2 of 8 runs | the test read the header as soon as the new session was chosen, before the window had taken the list that names it | the test waits for the list |

After the change: both files, 6 runs, 4 passed each time.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `cargo test -p lico-gui --lib` | 722 tests | 722 passed | 5.4 s |
| The window tests of the order, by hand: `tests/test_tab_place.py`, `test_tab_press_rule.py`, `test_toolbar_and_nav.py` | 5 tests | 5 passed | 12.0 s |
| `tests/test_tab_place.py` with the pictures kept, `tests/test_recovery.py` | 7 tests | 7 passed | 6.6 s |
| The window tests that press a tab by its number or read the first tab (8 files) | 38 tests | 38 passed | 57.2 s |
| `20261222-140240` (`suite run --changed --receipts`), first gate run | 449 tests, 132 files | 447 passed, 2 failed (the two above) | 153.6 s, 1,268.5 MiB |
| `20261222-141415` (`suite run --changed --receipts`), after the two tests were mended | 449 tests, 132 files | **449 passed, no limit broken** | 150.0 s, 1,257.0 MiB of 1,536 MiB |
| `cargo xtask verify`, `cargo check --workspace --all-targets` | every receipt, every target | every receipt matches its inputs; no warning | - |

Pictures of a real window on a private display, before and after the last of two sessions answered (the tab `two` is still the second), are kept beside the logs in the scratch folder of this phase (`tabs_before_the_last_one_speaks.png`, `tabs_after_the_last_one_spoke.png`).

## Tests added or changed, and what each pins

| Test | The relationship it pins |
|---|---|
| `attn.rs`: `the_tabs_stand_in_the_order_of_the_hosts_list_whatever_a_session_says_or_does` | the window's order is the host's order; an activity, an end, a close and a reopening leave it |
| `attn.rs`: the two strip tests | the strip follows the active tab when a pin moves it (the only thing that still moves a tab) |
| `tests/test_tab_place.py` | with a real host and window, the session that spoke last is still the last tab |
| `tests/test_toolbar_and_nav.py` | a first prompt, a later prompt and an ended session move no tab; `Ctrl+Tab` after the last tab opens the first |
| `tests/test_recovery.py` | the host says and writes its sessions in the order of opening, and says the same order after a restart (the window relies on it) |

## Limits

- The limit of 180 s is for a cold run of the whole suite. These runs were of the changed files, so that limit was not judged; the acceptance run on clean clones is made before the merge.
- Not tried on the owner's desktop. The window was tried on a private display only.
- The order of the cards in `Chats`, of the names after `@` and of the Bots on the left still follows the activity: they are lists to choose from, not tabs.
- The title of a tab still carries a middle dot between the letter of its kind and its name (`tabs.rs`, older than this phase, not changed here). The owner's rule forbids that character in new or changed code. Corrected in 1.0.1: it does not go in the next phase. The character stands in 63 places of older code (the titles of tabs and cards, the lines of the lists, the Call Rooms, their tests); taking it out changes what every tab and card shows and is proposed as a phase of its own.

## Open

- OD-235: where a tab that is opened again stands (its own place, as built, or the last place).
- M29-P18: moving a tab by dragging it.

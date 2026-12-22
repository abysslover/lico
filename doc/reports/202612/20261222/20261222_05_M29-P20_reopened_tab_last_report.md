# M29-P20 Report: A tab that is opened again stands last

- Status: done
- Version: 1.0.0
- Plan: [20261222_05_M29-P20_reopened_tab_last_plan.md](../../../plans/202612/20261222/20261222_05_M29-P20_reopened_tab_last_plan.md) (1.0.0)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P20-reopened-tab-last`
- Base: `main` (`555d17a`, `lico 0.9.95`)
- Program version: `0.9.96` (`lico-core 0.0.9`, `lico-calls 0.0.5`)

The owner's answer of 2026-12-22 to the card OD-235, option B: a tab that was closed and is opened again is the last tab, as a new tab is. No other tab moves when a tab is opened; only closing a tab moves the ones after it.

## What the person gets

| What the person does | Before (`0.9.93` to `0.9.95`) | Now |
|---|---|---|
| Closes a tab with its cross | the tabs after it come one place nearer | the same |
| Opens that conversation again from its card in Chats | the tab came back to its old place and every tab after it moved one place to the right | the tab is the last one; no other tab moves |
| Presses `Alt+3` after that | another tab than before, when the tab came back before the third | the same tab as before |
| Writes into a dismissed conversation, resumes it, or changes its account | old place | the last place |
| Restarts the host | - | the same order |
| Opens the tab of a pinned Bot again | the first tabs | the first tabs: the pin decides |

## How

The order of the tabs is the order of the host's list of sessions (M29-P17). The host cleared the mark of a dismissed tab in five places and none of them moved the session. They now go through one function of `lico-core`, `core::open_tab`: under the lock of the list it clears the mark and puts the session last, and the registry, which is written in the order of the list, is marked to be written. A session whose tab is open is not touched, so a resume of an ordinary disconnected tab moves nothing.

The window had its own first moment: it showed the tab before the host answered, at the old place. `tab_opened_again` now puts the row last in that moment, which is where the host's next list has it. One case tells the host nothing at all: a dismissed conversation that is only looked at (a conversation of `agy` opened from its card starts no program until the first input). The strip draws such a tab after the open ones, so it stands where it will stand when the host hears of it, and nothing moves then. With no tabs shown (the list alone) the lines keep the order of the host.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `cargo test -p lico-host --lib -- place::` and `cargo test -p lico-gui --lib -- attn tab_drag` | 6 + 13 tests | all passed | under 1 s each |
| `tests/test_tab_place.py` and `tests/test_recovery.py` with a real host and a real window on a private display, pictures kept (`20261222-165124`) | 10 tests | **10 passed** | 8.0 s, 359.5 MiB |
| The same two files without the change of the host and the window (`20261222-165151`) | 10 tests | 2 failed, as they must: the new window test and the new lines of the recovery test | 17.4 s |
| `cargo xtask test NAME --record` for the 12 components whose inputs changed, `cargo xtask verify`, `cargo check --workspace --all-targets` | 12 components, every receipt, every target | **12 ok; every receipt matches its inputs; no warning** | - |
| `20261222-165627` (`suite run --changed --receipts`), the tree of the commit | 822 tests, 187 files, 11 files left out by receipt | **822 passed, no guard raised** | 182.3 s, 1,087.6 MiB of 1,536 MiB; its build 51.6 s and 31.9 s |

The gate run took 182.3 s because a change of `lico-core` selects 187 of the test files. The limit of 180 s is for a cold run of the whole suite on a quiet machine and was not judged by this run; the limit of the commit hook is 300 s.

Three pictures of the real window are kept beside the logs in the scratch folder of this phase (`screens/reopened_1..3_*.png`): the three tabs `one`, `two`, `three`; the strip after the cross of `one` (`two`, `three`); and the strip after the card of `one` was pressed in Chats (`two`, `three`, `one`, with `one` in front).

## Tests added or changed, and what each pins

| Test | The relationship it pins |
|---|---|
| `place.rs`: `a_tab_that_is_opened_again_stands_last_and_an_open_tab_stays_where_it_is` | `open_tab` clears the mark and moves one entry of the host's list to its end, the registry is written in that order, and an open tab is not moved |
| `attn.rs`: `the_tabs_stand_in_the_order_of_the_hosts_list_whatever_a_session_says_or_does` (the last lines changed with the rule) | a dismissed tab in front is drawn last and stands there when the host says it is open; the person's opening puts it last at once; an open tab and a line of the list do not move |
| `tests/test_recovery.py` (lines added) | in a real host a dismissed tab keeps its place in the list and a resume puts it last, in `status` and in `sessions.json` |
| `tests/test_tab_place.py`: `test_a_tab_that_is_closed_and_opened_again_is_the_last_tab_and_no_other_tab_moves` | with a real window: the cross, the card in Chats, the place of the tab that came back, the unchanged places of the two others, the host's list in the order of the tabs |

## Limits

- Not tried on the owner's desktop. The window was tried on a private display only.
- Of the five places of the host, the resume is tried with a real host; the function they all call is tried by its unit test. The other four (a chat opened while a tab holds it, a change of account, an input and a mention of the person in a dismissed tab) call the same function and have no test of their own for the order.
- A dismissed tab that is only looked at can still be dragged. It stays the last tab until the host hears of it, and the host puts it last then, whatever the drag asked for.
- A second window learns of the new order with its next list from the host, not in the same moment.
- The owner's host that is running is older: the rule holds after he restarts his host himself.

## Open

- OD-236 (answered A on 2026-12-22): the middle dot of older code is replaced by a slash in the next phase, M29-P21, with a rule test.
- Nothing else: OD-237 (the tabs of conversations in no folder) was closed with nothing changed. The owner said that the place of a Bot was decided earlier and that what is built is that decision; the agent's follow-up card OD-238 was withdrawn.

# M29-P18 Report: A tab is moved by dragging it

- Status: done
- Version: 1.0.0
- Plan: [20261222_03_M29-P18_drag_a_tab_plan.md](../../../plans/202612/20261222/20261222_03_M29-P18_drag_a_tab_plan.md) (1.0.1)
- Milestone: [M29](../../../milestones/202612/20261214/20261214_01_M29_remote_local_llm_and_sandbox_runner_milestone.md)
- Branch: `phase/M29-P18-drag-a-tab`
- Base: `main` (`93f1973`, `lico 0.9.93`)
- Program version: `0.9.94` (`lico-core 0.0.8`, `lico-cli 0.0.3`)

The second half of the owner's answer of 2026-12-12 to the card OD-227: the place of a tab is fixed (M29-P17), and the person may move a tab by drag and drop.

## What the person gets

| What the person does | What happens |
|---|---|
| Presses a tab and lets go | the tab is selected, as before |
| Presses a tab and pulls it more than 6 points | the tab is dragged: a bright bar stands in the gap where it would land |
| Lets go while the bar is shown | the tab stands in that gap at once; the host keeps the order |
| Lets go in one of the tab's own two gaps | nothing changes; no bar was shown there |
| Lets go over a pinned Bot | the tab becomes the first after the pinned ones |
| Pulls at a pinned Bot's tab | nothing; the pin decides its place |
| Presses `Esc`, lets go far above or below the strip, or the window loses the focus | every tab stays where it was |
| Holds the tab over one of the two arrows of a long strip | the strip moves one tab at a time (at most one in 0.35 s) |
| Opens a second window, or restarts the host | the same order |
| Types `lico session place ID [BEFORE]` | the same move from the command line; without `BEFORE` the last place |

## How

The order of the tabs is the order of the host's list of sessions (M29-P17), so a move has to happen in the host. The new operation `session.place` takes the session out of the list and puts it before another session or at the end, under the lock of the list, then writes `sessions.json`, which is written in the order of the list and read back in it after a restart. It answers the new place. A session that is unknown or deleted is refused with `unknown_session` and nothing moves. The operation goes through the same door as `session.rename`: the socket, `POST /v1` and the command line. It is not one of the agents' tools.

In the window a new module, `tab_drag.rs`, holds the whole gesture. A press on a tab arms a drag unless the tab is a pinned Bot's or the only tab. The gap is found from the places at which the strip last drew its tabs: the tab lands before the first tab whose middle the pointer has not passed, never before a pinned Bot, and after the last tab that is shown when the pointer is past it. On the release the window asks the host, moves the row in its own list so that the tab stands there in the same frame, and asks the host for its list, which says the same.

## Verification

| Run | Executed | Result | Time, highest memory |
|---|---|---|---|
| `cargo test --lib` of `lico-gui`, `lico-host`, `lico-cli`, `lico-core` | 727 + 402 + 39 + 73 tests | all passed (12 of the host's are marked to be left out, as before) | 6.2 s, 19.4 s, 0.1 s, 1.5 s |
| `tests/test_tab_place.py` and `tests/test_tab_press_rule.py` with a real host, a real window on a private display and a real pointer, pictures kept | 5 tests | 5 passed | 4.0 s |
| `tests/test_recovery.py`, `test_folders.py`, `test_control_parity.py`, `test_protocol_conformance.py` and the rule tests, by hand | 82 tests | 80 passed, 2 failed: the two new Rust modules were not yet in `tests/testmap.toml` | 30.3 s |
| `tests/test_selection.py` after the two lines were added to the map | 55 tests | 55 passed | 19.5 s |
| `cargo xtask test NAME --record` for the 12 components whose inputs changed, `cargo xtask verify`, `cargo check --workspace --all-targets` | 12 components, every receipt, every target | 12 ok; every receipt matches its inputs; no warning | - |
| `20261222-143827` (`suite run --changed --receipts`) | 898 tests, 194 files, 11 files left out by receipt | **898 passed, no guard raised** | 190.6 s, 1,073.6 MiB of 1,536 MiB; its build 73.7 s, 1,259.7 MiB |

Two pictures of the real window are kept beside the logs in the scratch folder of this phase: `tab_drag_1_the_bar_in_the_gap.png` (the tab `three` is held, the bar stands between `one` and `two`) and `tab_drag_2_the_tab_at_its_new_place.png` (after the release: `Bot`, `one`, `three`, `two`).

The gate run took 190.6 s because a change of `lico-core` and of the host's request rules selects 194 of the test files. The limit of 180 s is for a cold run of the whole suite on a quiet machine and was not judged by this run (the load of the machine went from 5.2 to 14.8 during it); the limit of the commit hook is 300 s.

## Tests added or changed, and what each pins

| Test | The relationship it pins |
|---|---|
| `place.rs`: two unit tests | `session.place` moves one entry of the host's list and the registry file is written in the new order; a move that changes nothing is answered; an unknown or deleted session moves nothing |
| `ipc.rs`: the list of valid requests | `session.place` takes `session` and, at most, `before` |
| `tab_drag.rs`: five unit tests | the gap for a pointer; the tab's own two gaps; the pinned Bots; a strip that shows a part; click against drag; the request sent on the release; `Esc`, a far release, the focus; the arrows |
| `tests/test_tab_place.py`: the drag with a real pointer | what the window draws while a tab is held and where the tab stands after the release are the same place, and the host's list says that order |
| `tests/test_recovery.py` | the order a person left is the order after a hard stop and a restart |
| `tests/test_folders.py`, `tests/test_control_parity.py` | the command line and HTTP reach the same operation and give the same answer as the socket |

## Limits

- Not tried on the owner's desktop. The window was tried on a private display with a real pointer only.
- No picture of the tab follows the pointer. The bar says where the tab lands.
- Only the tabs of sessions are dragged, not those of the browser, a terminal or a Call Room, and not out of the window.
- The strip moves under a held tab only while the pointer moves over an arrow.
- A second window learns of the new order with its next list from the host, not in the same moment.
- The middle dot in the titles of the tabs (`tabs.rs` and 62 other places of older code) is still there; the report of M29-P17 is corrected on this point (1.0.1). Nothing written in this phase contains it.

## Open

- OD-235: where a tab that is opened again stands (its own place, as built, or the last place). `session.place` is what the second answer needs.
- Proposed as a phase of its own: taking the middle dot out of the 63 places of older code.

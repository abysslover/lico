# M25-P41 Plan: The Tab Of The Active Session Is Always In View, Also When The Order Of The Tabs Changes

- Status: built, local, waiting for the owner's look (2026-12-08; approved by the owner's chat order below)
- Version: 1.1.0 (this document's own version; the product rises by one patch in the last step: P41 is 0.9.35)
- Branch: `phase/M25-P41-active-tab-in-view` from `main` (`9dec49b`); the prefix `phase/M25-P41-` was added to the local guard on the owner's order below
- Approved: the chat order of 2026-12-08 (below)
- Follows: [M25-P37b](20261201_04_M25-P37_pin_is_a_switch_that_moves_a_session_into_the_work_directory_plan.md) (the order of the tabs); found by the friction log of [M27](../../../milestones/202612/20261208/20261208_01_M27_agentic_project_workspace_milestone.md) (FR3)

## The owner's words

- (2026-12-08, with a screenshot) the owner made a Lico session and renamed it `lico-claude`, and did not see it in the tab strip; then: "아 완전 왼쪽 끝에 있음. 그럼 이 혼동은 작업 디렉토리에서 lico 세션을 시작했음에도 기존 bot 경로 세션들이 보여서였군.."
- (2026-12-08, the order for this phase) "작은 단계는 계획서 작성후 빠르게 처리하고 그 다음 decision을 내부에 있는 lico-claude와 협업해서 진행해줘."

## What was found

The strip keeps a scroll offset `tab_scroll`, an **index** into `ui.numbered`. The order of `numbered` is rebuilt by `refresh_list` from the pinned Bots first and then from the list, where the most recent activity comes first, so **the index of a session changes whenever another session says something**. The strip is scrolled to the active tab only when the person switches session (`sync_active_tab_scroll` from `switch_to`); the draw then moves the offset only forward. When the order changes, the offset stays: a session that moves to the front while the offset is 1 or more is the active one and is out of view at the left end, which is what the owner saw (the tab was at the far left, the strip scrolled past it). This reading is what the code shows; step S1 makes it a failing test before anything is changed.

## Decisions (the lead's reading; the owner may change any)

- **D1** The offset is kept by the **position of the active tab**, not only at a switch: when `refresh_list` rebuilds the order and the active session is now before the offset, the offset becomes its index; when its index changed in any other way, the next draw brings it into view (`tab_ensure_visible`), as at a switch.
- **D2** A person who scrolls the strip by hand with `<` and `>` is not fought: the offset moves back to the active tab only when the **order changes** or the person switches session, never on a timer and never when nothing changed.
- **D3** (dropped in S2) The draw's own ensure moving **left** is not needed: D1 already puts the offset at or before the active tab when the order changes, so the draw only has to move forward as before. A draw change nothing can test is left out (quality gate).
- **D4** Not in this phase: showing only the sessions of the open folder in the strip, folding old disconnected sessions (M27 P04, FR1 and FR2); no change of the order itself.

## Steps

- **S0** this plan.
- **S1 - the failing test.** In `attn.rs` (tests): a window with four sessions, the active one third in the order, `tab_scroll` 2; another session becomes the most recently active and the active one moves to the front; `refresh_list`; **red**: the offset is still 2.
- **S2 - the fix** in `attn.rs` (`refresh_list`) only (D3 dropped). The test of S1 turns green; a second test: a person's manual scroll with the order unchanged stays; a third: the active tab moves later in the order and the ensure flag is armed.
- **S3 - checks.** A hand mutation of the new rule (remove the left move, remove the flag, move on every refresh) and each mutant caught; the whole selection of tests in the receipted chunks if the hook's wall needs it; no limit raised; the binary rebuilt (`~/bin/lico` is a link to the release build) and the window (not the host) to be restarted by the owner.
- **S4 - the patch.** `lico 0.9.35`, CHANGELOG, README line, the report of this plan, PLAN.

## Acceptance

| Acceptance | Checked by |
|---|---|
| the active session moved to the front of the order while the offset is past it: the offset becomes 0 | unit test (S1, red before the fix) |
| the active session moved later: the next draw brings it into view | unit test of the flag (the draw's forward move is unchanged) |
| a hand scroll with an unchanged order stays | unit test |
| nothing else of the list or the numbers (`Alt+1..9`) changes | the existing tests of the order stay green and unweakened |
| the owner sees it | the owner's window after the rebuild and a restart of the window: a new session, and another session speaking, keep the active tab in view |

## Personal data and security

None: a window-only change of a scroll offset; no endpoint, no stored data.

## Manual inspection

The owner starts a new session while the strip is scrolled, lets another session speak, and sees that the tab of the one in the pane is in the strip. Generating command: none (the owner's own window); the evidence of the run is the unit tests and the rebuilt binary's version.

## Report

**Where it stands.** Built and tested; LOCAL on `phase/M25-P41-active-tab-in-view` (off `main` `9dec49b`), product 0.9.35. Nothing is pushed or merged: that is the owner's word. The binary `~/bin/lico` is rebuilt after the commit; the owner restarts only the window (`lico gui`), not the host.

**What was built.** `gui/attn.rs`: `keep_the_active_tab_in_view(place_before)`, called by `refresh_list` after the order is rebuilt (D1, D2). D3 (draw moving left) was dropped: the offset is at or before the active tab after D1, and a draw change that no test renders is not kept.

| Acceptance | Result | Checked by |
|---|---|---|
| active session moved to the front: offset becomes 0 | met | unit test, red before the fix (`left: 2 right: 0`), green after |
| active session moved later: the next draw brings it into view | met | unit test of the flag (draw's forward move unchanged) |
| a hand scroll with an unchanged order stays | met | unit test |
| nothing else of the order or the numbers changes | met | the existing `attn` tests stay green, none weakened |
| the owner sees it | open | the owner's window after a restart of the window |

**Tests added.** 3 in `gui/attn.rs` (the relationship each pins is in its name). Hand mutation, 3 changes (remove the move back, remove the flag, remove the unchanged-place return), each turned one test red (`private/scratch/202612/20261208/00008_p41_tab_in_view/`).

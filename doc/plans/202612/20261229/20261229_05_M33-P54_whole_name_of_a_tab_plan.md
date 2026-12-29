# M33-P54 — a tab shows its whole name under the pointer (2026-12-29)

> Status: in_progress
> Approved: the owner's request of 2026-12-29. Not approved with it: a move to `main`, a push to GitHub, a release.
> Branch: `phase/M33-P54-tab-names`
> Motivation: the strip cuts a name to its first 18 columns. The list at the left shows more of it, and the box of a tab came only over the small picture at its front and did not say the name.

## What it does

| ID | Does | Boundary test |
|---|---|---|
| S01 | The pointer anywhere on a tab brings the box under the tab: the whole name in up to three lines, as it was given and in no other language, then the program, its memory and its context. The cross, the switch of a Bot and the mark of a call keep their own words | `hovertip_tests.rs`, at the scales 1, 1.5 and 2; `window/sessions/tab_names.rs` with the whole program |
| S02 | The tab of a page says its title, else its address; the tab of a terminal its title and its folder | `the_tab_of_a_page_and_of_a_terminal_…` |
| S03 | The box at the right end for conversations of other folders names the one that a press opens | the same function as S01 |
| S04 | A press takes the box away until the pointer has left the tab, and a tab that is dragged has none: it would lie over the conversation or a menu | `a_pressed_tab_says_nothing_until_…` |

## Manual inspection

Put the pointer on the name of a tab that ends with an ellipsis: the box says all of it. Click the tab: the box goes.

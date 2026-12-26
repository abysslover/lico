# M33-P02 Report: Names In A Decision Card

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #102, main at bafa2e18
- Version: 1.0.1
- Plan: [M33-P02 plan](../../../plans/202612/20261226/20261226_53_M33-P02_names_in_a_decision_card_plan.md) (1.0.0)
- Branch: `phase/M33-P02-names-in-a-card`
- Release: `lico 0.10.77`

## Why it did not work

Names were looked for only in the lines of a conversation. A card is drawn by other code, which looked for none. Its long paths also take two rows, so half a path stood on each.

## What there is now

- With the pointer on the name of a picture in a card, on any row of it, the picture is shown beside it: in the question that comes up by itself and in the Dashboard.
- A click on a name opens the menu of a conversation: `Open file`, `Open folder`, `Copy path`; for a web address its own. After `Open folder` the question comes back when the files window is closed.
- In the box of a choice a click chooses, as before; the right button opens the menu there.
- A relative name is looked for in the folder of the project.
- While a question is over the conversation, the names behind it are no links.

## Limits

- PNG and baseline JPEG are shown, as in a conversation; of another picture it is said.
- A choice or a note that was not sent yet is not kept when `Open folder` takes the place of the question.

# M33-P05 Report: A Choice Made While The Agent Works

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #105, main at bedfaba7
- Version: 1.0.1
- Plan: [M33-P05 plan](../../../plans/202612/20261226/20261226_59_M33-P05_choice_after_the_turn_plan.md) (1.0.0)
- Branch: `phase/M33-P05-choice-after-the-turn`
- Release: `lico 0.10.80`

## What there is now

- A model, an effort, Ultracode or a role of agy's Orchestrator can be chosen while the agent works. It was refused before.
- The window marks it (`next`, a yellow frame) and says `Effort xhigh is used as soon as this turn ends.` With the window closed the line under the conversation says `effort xhigh after this turn`.
- When the turn ends it is used at once, and an open window says `The turn has ended. In use now: effort xhigh.`
- A later choice takes the place of the earlier one. Choosing what runs now takes the wait away.
- The host keeps it, so it holds with the window closed and when the host becomes a new version. `lico session choose` does the same, and its answer has `chosen_next`.

## Limits

- A choice the program refuses at the end of the turn is said in the conversation and is not tried again.
- agy goes on by itself with a message that waited: then the choice waits for the end of that turn too. Claude may begin a message that waited on the earlier model.
- A host that is killed during the turn forgets a choice that waits; what is in use stays.
- Tried with the doubles of the programs, not with a real turn.

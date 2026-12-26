# M31-P07f Report: How full the conversation is

- Status: done (2026-12-25)
- Version: 1.0.0
- Plan: [M31-P07f plan](../../../plans/202612/20261225/20261225_58_M31-P07f_how_full_the_conversation_is_plan.md) (1.0.0)
- Branch: `phase/M31-P07f-how-full-the-conversation-is`
- Verdict: pending (the owner's try)

## What a person sees

Between the model and `Tok:` the strip shows `Ctx:62% (124k/200k)`, yellow from 70 % and red from 90 %. `Ctx:234k` when the size is not known yet, `Ctx:--` when nothing is. In a narrow window the two sizes are left out before the account and the state give up their columns. A conversation closed with `/exit` stays in the open Chats list, as a disconnected one.

## The change

- `components/host-guard/src/tokens.rs`: the figure of a session. Claude Code: input and cache of the last answer of the conversation itself, not of a sub-agent; the size from the result of the turn; a compaction. Codex: `last.totalTokens` and `modelContextWindow`. agy: `used` and `size` of its usage update.
- `components/chats`: at a resume the figure is read from the end of the record; the size comes with the first turn that ends.
- `src/host/gui/src/gui/telemetry.rs`, `row.rs`: the strip. `confirm.rs`: the list is fetched after a close; it was not, so it showed what was true before the conversation was opened.

## Test

The two window tests above, the second one failing with the program of before the change; unit tests of the three components.

The gate of this change: 996 tests in 201 files, 994 passed and 2 failed (the new words took the columns of the account's name in a window of 1,200 pixels); after the repair the gate again: 137 tests in 35 files passed, 181 files kept their receipts, 29.3 s, peak 943.7 MiB.

## Left

- Not tried with the real programs: the owner's Lico has to be started again.

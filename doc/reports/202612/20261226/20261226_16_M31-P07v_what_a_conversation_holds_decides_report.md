# M31-P07v Report: What a conversation holds decides

- Status: done (2026-12-26); delivered together with M31-P07w in `lico 0.10.60`
- Version: 1.0.0
- Plan: [M31-P07v plan](../../../plans/202612/20261226/20261226_15_M31-P07v_what_a_conversation_holds_decides_plan.md) (1.0.0)
- Branch: `phase/M31-P07v-what-a-conversation-holds-decides`
- Verdict: pending (the owner's try)

## What a person sees

A square left of the memory disc says how much the conversation holds. From 200k tokens it is red, `Ctx:` under the conversation is red too, and Lico asks once: Compact, Exit and Continue, Exit, or Not now. Memory is shown as before and asks nothing. The [runbook](../../../runbooks/session_exit_and_restart.md) says when to take which.

## Measured

With the real programs and a stand-in model: agy 1.6.4 shortens by `/compact` and its background work lives on; in the middle of a turn the same command ends the work, so Lico waits for the end of the turn. Codex 0.179.0 does the same with `thread/compact/start`.

## Not proven

No turn of a real model was used. How good a hand-over is shows only in daily use.

## Test

The gate of the two phases together: 953 tests in 197 files passed, 32 were skipped by their receipts; every receipt matches. The first run had four failures: tests that still expected an echo of `/compact` and the memory as the last column of a row. They were corrected to the new behaviour, and nothing in them was made weaker.

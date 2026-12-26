# M31-P07s Report: What was allowed is not chat

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P07s plan](../../../plans/202612/20261226/20261226_09_M31-P07s_what_was_allowed_is_not_chat_plan.md) (1.0.0)
- Branch: `phase/M31-P07s-what-was-allowed-is-not-chat`
- Verdict: pending (the owner's try)

## What a person sees

The chat view of an agy session has the person's words and the agent's answers. The lines `[auto-allowed] ...` are in the detail view, each a card. This holds for conversations of before, too: the lines are in the record as they were.

## The change

- `components/gui-transcript/src/transcript.rs`: `[auto-allowed]` is a tool line.
- `components/text/src/leads.rs`: it is a note of the host, so an agent cannot hide its own words behind it.
- `components/calls/src/continuation/mod.rs`, `components/cli/src/session_cli.rs`: the same line in the two other places that tell lines apart.

## Test

The gate of what changed: 963 tests in 199 files passed, 26 files skipped by receipts; every receipt matches its inputs.

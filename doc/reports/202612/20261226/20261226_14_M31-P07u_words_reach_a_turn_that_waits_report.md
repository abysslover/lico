# M31-P07u Report: Words reach a turn that waits

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P07u plan](../../../plans/202612/20261226/20261226_13_M31-P07u_words_reach_a_turn_that_waits_plan.md) (1.0.0)
- Branch: `phase/M31-P07u-words-reach-a-turn-that-waits`
- Verdict: pending (the owner's try)

## What a person sees

What you write reaches the agent while it waits for its swarm, a background job or a long command. The work goes on, and the agent hears of its end as before. While a permission card is open, your words go right after your answer to it.

## The change

- `components/agy/src/conn.rs`: a second prompt goes into the turn that runs. The old rule was one prompt at a time.
- `src/host/hostd/src/claude.rs`: the control request `background_tasks` follows words that were written while a turn runs.
- `components/calls/src/input.rs`: which inputs join.

## Not proven

The real programs were measured with a stand-in model, and the host was tried with their doubles. No turn of a real model was used.

## Test

Gate 1: 939 tests in 195 files, 939 passed, 30 skipped by their receipts, 216.7 s; every receipt matches its inputs; `xtask verify` clean.

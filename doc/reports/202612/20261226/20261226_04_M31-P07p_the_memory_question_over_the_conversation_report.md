# M31-P07p Report: The memory question over the conversation

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P07p plan](../../../plans/202612/20261226/20261226_03_M31-P07p_the_memory_question_over_the_conversation_plan.md) (1.0.0)
- Branch: `phase/M31-P07p-the-memory-question`
- Verdict: pending (the owner's try)

## What a person sees

The first click on a red session puts a box over the conversation. It says how much is used and by what: the program itself, or a job it started. Three lines follow, and each says what it does:

- `Compact and go on`: the conversation is shortened to its gist; background jobs and sub-agents keep running.
- `Exit and go on`: a fresh program takes over with the same name, model and conversation. The line counts the processes that end with it.
- `Not now`.

One is recommended, in green: compacting while the session works or has processes beside it, exiting when it is idle and alone, `Not now` when a job is what is large. The keys are C, X and N.

## The change

- `src/host/gui/src/gui/memask.rs`: the choices and what they do; `memrow.rs`: the red episodes; `overchat.rs` draws the question where permissions are asked.
- `src/host/hostd/src/memory.rs`: `main_rss_kb`, what the program itself holds.
- `components/calls/src/input.rs`: the words a cut turn is taken up again with.

## Found on the way

A session that got well and red again was not asked about when nobody had clicked it in between. The window now ends an episode with every status it reads.

## Test

The gate of what changed: 935 passed, 19 skipped with their receipts, 204.6 s, peak 1,336.9 MiB; every receipt matches its inputs. The four window tests of the question are `tests/test_memory_guard_window.py`. This version was not installed by itself: the next one, 0.10.54, has it.

## Left

- Red is the memory of the largest process, not how full the context is. That compacting lowers this memory is not measured. If it does not, the question comes again at the next click after the compaction, and `Exit and go on` frees it.
- The test used the double of Claude Code, not a real turn.

# M31-P07q Report: What was written is shown whole

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P07q plan](../../../plans/202612/20261226/20261226_05_M31-P07q_what_was_written_is_shown_whole_plan.md) (1.0.0)
- Branch: `phase/M31-P07q-what-was-written-is-shown-whole`
- Verdict: pending (the owner's try)

## What a person sees

A text of any length that can be sent (64 KiB) is in the conversation from its first word to its last, and so is a long paragraph of the agent. The wheel moves by rows also inside such a paragraph.

## The change

- `src/host/gui/src/gui/long_line.rs`: a line of more than four rows as one entry for each row. The text that is held, copied and searched is the one line.
- `src/host/gui/src/gui/scroll_rows.rs`: the bottom of the screen can lie inside a line (`scroll_cut`); a step of the wheel is counted in rows, not in lines.
- `src/host/gui/src/gui/mod.rs`: the lines of a conversation are cleaned and not cut.
- `components/core/src/echo.rs`: what a person typed is recorded whole.
- `src/host/hostd/src/claude.rs`, `codex.rs`, `local/mod.rs`, `components/agy/src/map.rs`: the bound of an agent's line.
- `components/chats/src/chats/seed.rs`: whole sayings in a conversation that is brought back.

## Found on the way

At the top of a conversation the first line could be left out when the lines did not fill the screen exactly. The top is now the place where the first line has its room.

A question of the project whose Dashboard was open came up over the conversation right after the Dashboard was closed (seen once in 15 runs of a window test, when the list of the host arrived in between; a person would have met it more often). The questions that are in sight there now count as seen; the number on the icon stays.

## Test

The gate of what changed: 904 tests in 198 files, 903 passed in 212.1 s at a peak of 1,356.1 MiB; the one that failed held the bound of 4,096 bytes for a line of agy that never ends, which this phase raised. With the new bound in that test the gate was run again: 31 passed, 216 skipped by their receipts, and every receipt matches its inputs.

## Left

- What was cut before this version is not in Lico's log. The program's own record has it, and a new session made from that conversation shows its last sayings whole.

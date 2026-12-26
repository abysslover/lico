# M31-P07t Report: A session renames itself at once

- Status: done (2026-12-26)
- Version: 1.0.0
- Plan: [M31-P07t plan](../../../plans/202612/20261226/20261226_11_M31-P07t_a_session_renames_itself_at_once_plan.md) (1.0.0)
- Branch: `phase/M31-P07t-a-session-renames-itself-at-once`
- Verdict: pending (the owner's try)

## What a person sees

Asked for a new name of the conversation, an agy session has the tool for it in plain sight. Claude and Codex sessions had the tool and the words before.

## The change

- `src/host/hostd/src/mcp.rs`: `rename` is one of the tools a limited key reaches, and the text of the start names it. The text stays under its bound of 500 bytes.
- `components/agy/src/conn.rs`: the opening call asks agy to show the tools of Lico to its model at once. Before, the model saw only `call_mcp_tool` and had to look for them; this holds for `sessions`, `send`, `history`, `bot` and `decision` as well.
- `components/cli/skill/lico/SKILL.md`: a table of what a person asks and the one thing to do. An agent that is refused says so and stops.

## Not proven

That the real program shows the tool was measured with a stand-in model; the call through the host was tried with the double of agy. How the real model chooses is the owner's try.

## Test

The gate of what changed: 938 tests in 195 files passed, 30 files skipped by receipts; every receipt matches its inputs.

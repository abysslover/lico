# M31-P07s Plan: What Was Allowed Is Not Chat

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07s-what-was-allowed-is-not-chat`
- Approved: the owner's words of 2026-12-26, with a picture of an agy session: the chat view is the default, and a command that was allowed by itself need not be seen there
- Updated: 2026-12-26

## Why

In the permission mode `auto` the host writes `[auto-allowed] <command>` for each thing an agy session asks for. The window took these lines for words of the agent, so they filled the chat view, which leaves out every other step of the work.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The line is a tool line: a card of its own in the detail view, absent in the chat view | `components/gui-transcript/src/transcript_tests.rs` |
| S02 | The line is a note of the host: an agent's own line that begins like it is tagged `[agent]`, so that it cannot hide its words | `tests/fixtures/provider_text.json` (`lead_table_tests.rs`, `tests/test_forged_leads.py`) |
| S03 | It is a tool line also in a conversation that is continued in another program, and no part of an answer of `lico session ask` | the tests of `lico-calls`; the code of `lico-cli` |
| S04 | `lico-text 0.0.3`, `lico-gui-transcript 0.0.6`, `lico-calls 0.0.12`, `lico-cli 0.0.11`, `lico 0.10.56` | the gate of what changed |

## Not done

The host still records every line: what was allowed can be read in the detail view.

## Personal data & security

Nothing is recorded that was not before, and nothing is left out of the record.

## Manual inspection

Open an agy session that ran commands. The chat view has your words and its answers only; `Chat view: detail` shows the commands.

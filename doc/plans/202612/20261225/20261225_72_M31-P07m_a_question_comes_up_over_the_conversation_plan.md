# M31-P07m Plan: A Question Comes Up Over The Conversation

- Status: done
- Version: 1.0.0
- Milestone: [M31](../../../milestones/202612/20261225/20261225_01_M31_lico_takes_the_daily_work_over_from_orca_milestone.md)
- Branch: `phase/M31-P07m-a-question-comes-up-over-the-conversation`
- Approved: the owner's words of 2026-12-25: a decision comes up as a window with its background, its options with what speaks for and against each, and the recommendation; he answers it while he works, may put it off, sees the number of open ones in orange on the icon, and after an answer sees it arrive in the conversation that asked
- Updated: 2026-12-25

## Why

The questions of an agent waited in the Dashboard, which nobody opens while working. An agent asked in the text of its conversation instead, and the question scrolled away.

## Steps

| Step | What | Checked by |
|---|---|---|
| S01 | The host's status names the open decisions; the window brings one up by itself, over the conversation, when nobody types and nothing else is open | `tests/test_dashboard_window.py`, `question_tests.rs` |
| S02 | `Later` (or Esc) puts it off; the Dashboard icon has the number of open ones in an orange pill and brings the first back | the same |
| S03 | After an answer the window goes to the conversation that asked, with its folder; from the board only when no open card is left | the same, `dashboard_host_tests.rs` |
| S04 | The sessions are told to ask with `decision` what needs the person's choice | the unit tests of `mcp.rs` |
| S05 | The line of a finished restart goes away after 20 seconds, after 60 when something was lost; a line that asks the person for something stays | `statusline_tests.rs` |
| S06 | `lico-gui-primitives 0.0.5`, `lico 0.10.50` | the gate of what changed |

## Not done

A session that already runs has the older instructions until it is started again. A question that was asked as text is not made into a card.

## Personal data & security

The status carries the title of an open decision and the session that asked, to the windows of the same person over the host's own socket. Nothing is stored that was not stored before.

## Manual inspection

Ask an agent for something it has to have decided: the window comes up. Press `Later`: the icon keeps the number.

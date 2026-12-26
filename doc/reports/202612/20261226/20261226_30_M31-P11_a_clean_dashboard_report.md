# M31-P11 Report: A clean Dashboard

- Status: done (2026-12-26)
- Published: 2026-12-26, pull request #91, main at d98cf088
- Version: 1.0.1
- Plan: [M31-P11 plan](../../../plans/202612/20261226/20261226_29_M31-P11_a_clean_dashboard_plan.md) (1.0.0)
- Branch: `phase/M31-P11-clean-dashboard`
- Verdict: pending (the owner's try)

## What a person sees

- **The list.** One line for each card: a coloured dot (yellow waits for you, green is decided, blue is not delivered yet, grey was withdrawn), the title, your answer, who asked and when. The tabs show only what holds something. The cross at the right closes the screen.
- **A card.** A press shows it alone: the question, the background, the options with `+` and `−`, a box for a note, `Send`. `< Back` or Esc goes back to the list. A question that comes up by itself over a conversation looks the same.
- **A card you answered** shows your answer and your note alone. `Change answer` brings the options back.

## What is gone

The line of counts, the heading of the columns, the states in words, the path of the folder (its name stays), the instructions, the line about Esc and the input line at the bottom.

## Found on the way

- In the light look an empty round choice was a black disc.
- A paragraph of the background or of an option was cut without a word after a fixed number of characters. It is shown whole now, in parts where the window is low.
- Enter in the note without a chosen option lost what was typed.

## Limits

- In a low window each text of an option is cut to one row, with three points, so that `Send` stays in sight.
- The drawn texts of the options cannot be selected with the mouse.

## Test

- The tests that this change touches, as the gate chose them: 482 tests in 126 files, all passed, in 131 seconds. Every receipt matches its inputs. The unit tests of the window (814), of the host (447) and of the board (113) passed.
- Pictures of the list, an open card, an answered card and a change were looked at in the dark and the light look, with long Korean and English texts.
